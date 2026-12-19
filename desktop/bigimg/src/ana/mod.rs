//! 분석(LAS X 대체) 기능: 다차원 사진(.lif·OME-TIFF 등) 읽기 · 보기 · 처리 · 저장
//! 원본은 바꾸지 않고, 처리할 때마다 새 사본(캐시 파일)을 만듦. 처리 이력은 사본마다 기록

pub mod lif;
pub mod marks;
pub mod meta;
pub mod ops;
pub mod otif;
pub mod quant;
pub mod salg;
pub mod seg;
pub mod src;
pub mod stat;
pub mod view;

use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use meta::{DType, Dims, Meta, P};
use src::{Key, MemPlanes, PlaneCache, PlaneSrc, Writer};

use crate::Error;

pub struct Item {
    pub id: u32,
    pub meta: Meta,
    pub src: Arc<dyn PlaneSrc>,
    /// 닫을 때 지울 캐시 파일 (정보만 바꾼 사본과 함께 씀)
    pub tmp: Option<Arc<Tmp>>,
    pub file: String,
    pub series: String,
}

/// 마지막으로 쓰는 쪽이 없어지면 지워지는 캐시 파일
pub struct Tmp(pub PathBuf);

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub enum Out {
    Json(Value),
    Bin(Vec<u8>),
}

/// 처리 중 상태 (취소·진행률)
pub struct Ctx<'a> {
    pub cancel: &'a AtomicBool,
    pub progress: &'a (dyn Fn(f64) + Sync),
}

impl Ctx<'_> {
    pub fn check(&self) -> Result<(), Error> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(Error::msg("취소됨"))
        } else {
            Ok(())
        }
    }
}

pub struct Ana {
    root: PathBuf,
    _lock: Option<File>,
    next: AtomicU32,
    items: Mutex<HashMap<u32, Arc<Item>>>,
    pub cache: PlaneCache,
    jobs: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    /// 분석(Analysis) 중간 결과
    pub seg: seg::Store,
}

impl Ana {
    /// cache_root 아래에 이 실행만의 폴더를 만들고, 끝난 실행이 남긴 폴더는 지움
    pub fn new(cache_root: PathBuf) -> Ana {
        let base = cache_root.join("analysis");
        let _ = std::fs::create_dir_all(&base);
        if let Ok(rd) = std::fs::read_dir(&base) {
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_dir() {
                    continue;
                }
                let lk = p.join("lock");
                let stale = match File::options().read(true).write(true).open(&lk) {
                    Ok(f) => f.try_lock().is_ok(),
                    Err(_) => true,
                };
                if stale {
                    let _ = std::fs::remove_dir_all(&p);
                }
            }
        }
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let root = base.join(format!("s{}-{}", std::process::id(), t));
        let _ = std::fs::create_dir_all(&root);
        let lock = File::options().create(true).truncate(false).read(true).write(true).open(root.join("lock")).ok();
        if let Some(f) = &lock {
            let _ = f.try_lock();
        }
        let budget = (sys_mem() / 6).clamp(512 << 20, 4 << 30) as usize;
        Ana { root, _lock: lock, next: AtomicU32::new(1), items: Mutex::new(HashMap::new()), cache: PlaneCache::new(budget), jobs: Mutex::new(HashMap::new()), seg: seg::Store::new((sys_mem() / 5).clamp(768 << 20, 6 << 30) as usize) }
    }

    pub fn get(&self, id: u32) -> Result<Arc<Item>, Error> {
        self.items.lock().unwrap().get(&id).cloned().ok_or_else(|| Error::msg("사진이 닫혔거나 없음"))
    }

    pub fn add(&self, meta: Meta, src: Box<dyn PlaneSrc>, tmp: Option<PathBuf>, file: &str, series: &str) -> Arc<Item> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let it = Arc::new(Item { id, meta, src: Arc::from(src), tmp: tmp.map(|p| Arc::new(Tmp(p))), file: file.to_string(), series: series.to_string() });
        self.items.lock().unwrap().insert(id, it.clone());
        it
    }

    pub fn close(&self, id: u32) {
        self.items.lock().unwrap().remove(&id);
        self.cache.drop_id(id);
        self.seg.drop_id(id);
    }

    /// 면 하나 (기억해 둔 것이 있으면 그것)
    pub fn plane(&self, it: &Item, p: P) -> Result<Arc<Vec<f32>>, Error> {
        let d = it.meta.dims;
        if p.m >= d.m || p.t >= d.t || p.z >= d.z || p.c >= d.c {
            return Err(Error::msg("면 위치가 범위를 벗어남"));
        }
        let k = Key { id: it.id, plane: d.idx(p), level: 0 };
        if let Some(v) = self.cache.get(&k) {
            return Ok(v);
        }
        let mut v = vec![0f32; d.plane()];
        it.src.read(p, &mut v)?;
        let a = Arc::new(v);
        self.cache.put(k, a.clone());
        Ok(a)
    }

    /// 사각 영역 (큰 면은 원본에서 그 부분만 읽음)
    pub fn region(&self, it: &Item, p: P, x0: usize, y0: usize, w: usize, h: usize) -> Result<Vec<f32>, Error> {
        let d = it.meta.dims;
        let k = Key { id: it.id, plane: d.idx(p), level: 0 };
        if let Some(full) = self.cache.get(&k).or_else(|| if d.plane() <= 64 << 20 { self.plane(it, p).ok() } else { None }) {
            let mut out = vec![0f32; w * h];
            for y in 0..h {
                let s = (y0 + y) * d.x + x0;
                out[y * w..(y + 1) * w].copy_from_slice(&full[s..s + w]);
            }
            return Ok(out);
        }
        let mut out = vec![0f32; w * h];
        it.src.read_rect(p, x0, y0, w, h, &mut out)?;
        Ok(out)
    }

    /// 축소 단계 lv (1/2^lv): (평균, 최댓값, 가로, 세로)
    #[allow(clippy::type_complexity)]
    pub fn level(&self, it: &Item, p: P, lv: u32) -> Result<(Arc<Vec<f32>>, Arc<Vec<f32>>, usize, usize), Error> {
        let d = it.meta.dims;
        if lv == 0 {
            let a = self.plane(it, p)?;
            return Ok((a.clone(), a, d.x, d.y));
        }
        let (mut w, mut h) = (d.x, d.y);
        for _ in 0..lv {
            w = w.div_ceil(2);
            h = h.div_ceil(2);
        }
        let km = Key { id: it.id, plane: d.idx(p), level: lv as u8 };
        let kx = Key { id: it.id, plane: d.idx(p), level: 0x40 | lv as u8 };
        if let (Some(a), Some(b)) = (self.cache.get(&km), self.cache.get(&kx)) {
            return Ok((a, b, w, h));
        }
        let (pm, px, pw, ph) = self.level(it, p, lv - 1)?;
        let (a, b, w2, h2) = view::halve(&pm, &px, pw, ph);
        let (a, b) = (Arc::new(a), Arc::new(b));
        self.cache.put(km, a.clone());
        self.cache.put(kx, b.clone());
        Ok((a, b, w2, h2))
    }

    /// 처리 결과를 쓸 새 캐시 파일
    pub fn writer(&self, dims: Dims, dtype: DType) -> Result<Writer, Error> {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let need = (dims.planes() * dims.plane() * dtype.bytes()) as u64;
        let free = fs4::available_space(&self.root).unwrap_or(u64::MAX);
        if need + (256 << 20) > free {
            return Err(Error::msg(format!("저장 공간이 부족함 (필요 {:.1} GB, 남은 공간 {:.1} GB)", need as f64 / 1e9, free as f64 / 1e9)));
        }
        Writer::create(&self.root.join(format!("r{}.raw", n)), dims, dtype)
    }

    /// 다 쓴 결과를 사진으로 등록
    pub fn finish(&self, w: Writer, meta: Meta, file: &str) -> Result<Arc<Item>, Error> {
        let path = w.path.clone();
        let rp = w.finish()?;
        Ok(self.add(meta, Box::new(rp), Some(path), file, ""))
    }

    pub fn open_path(&self, path: &Path) -> Result<Value, Error> {
        let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let fname = path.to_string_lossy().to_string();
        let mut out = Vec::new();
        if ext == "lif" || lif::is_lif(path) {
            for im in lif::open(path)? {
                let it = self.add(im.meta, Box::new(im.planes), None, &fname, &im.path);
                out.push(json!({"id": it.id, "series": it.series, "meta": it.meta.to_json()}));
            }
            return Ok(json!({"file": fname, "kind": "lif", "items": out}));
        }
        if matches!(ext.as_str(), "tif" | "tiff" | "btf" | "tf8") {
            let ss = otif::open(path)?;
            let multi = ss.len() > 1;
            for (i, s) in ss.into_iter().enumerate() {
                let mut meta = s.meta;
                if meta.hist.is_empty() {
                    meta.hist.push(json!({"op": "open", "p": {"file": fname, "series": i}}));
                }
                let it = self.add(meta, Box::new(s.planes), None, &fname, &if multi { format!("{}", i) } else { String::new() });
                out.push(json!({"id": it.id, "series": it.series, "meta": it.meta.to_json()}));
            }
            return Ok(json!({"file": fname, "kind": "tiff", "items": out}));
        }
        if matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
            let (meta, planes) = decode_small(path)?;
            let it = self.add(meta, Box::new(planes), None, &fname, "");
            out.push(json!({"id": it.id, "series": "", "meta": it.meta.to_json()}));
            return Ok(json!({"file": fname, "kind": ext, "items": out}));
        }
        Err(Error::msg("분석 기능에서 열 수 없는 형식 (.lif · TIFF · PNG · JPEG)"))
    }

    pub fn cancel(&self, job: u32) {
        if let Some(f) = self.jobs.lock().unwrap().get(&job) {
            f.store(true, Ordering::Relaxed);
        }
    }

    fn job(&self, job: u32) -> Arc<AtomicBool> {
        let f = Arc::new(AtomicBool::new(false));
        self.jobs.lock().unwrap().insert(job, f.clone());
        f
    }

    /// 화면(앱)에서 부르는 기능 하나로 모음
    pub fn call(&self, cmd: &str, a: &Value, progress: &(dyn Fn(f64) + Sync)) -> Result<Out, Error> {
        let n = |k: &str| a.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let u = |k: &str| n(k).max(0.0) as usize;
        let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let pp = || P { m: u("m"), t: u("t"), z: u("z"), c: u("c") };
        match cmd {
            "open" => Ok(Out::Json(self.open_path(Path::new(&s("path")))?)),
            "close" => {
                self.close(u("id") as u32);
                Ok(Out::Json(json!({})))
            }
            "meta" => Ok(Out::Json(self.get(u("id") as u32)?.meta.to_json())),
            "setmeta" => {
                // 화소 크기·대물렌즈 등 정보만 바꿈 (화소는 그대로, 같은 번호 유지)
                let id = u("id") as u32;
                let it = self.get(id)?;
                let mut m = it.meta.clone();
                let f = |k: &str| a.get(k).and_then(|v| v.as_f64());
                if let Some(v) = f("sx") {
                    m.sx = v.max(0.0);
                    m.sy = f("sy").unwrap_or(v).max(0.0);
                }
                if let Some(v) = f("sz") {
                    m.sz = v.max(0.0);
                }
                if let Some(v) = f("dt") {
                    m.dt = v.max(0.0);
                }
                if let Some(v) = f("na") {
                    m.na = v.max(0.0);
                }
                if let Some(v) = f("ri") {
                    m.ri = v.max(0.0);
                }
                if let Some(v) = a.get("scope").and_then(|v| v.as_str()) {
                    m.scope = v.to_string();
                }
                if let Some(arr) = a.get("em").and_then(|v| v.as_array()) {
                    for (c, x) in arr.iter().enumerate() {
                        if let (Some(ch), Some(v)) = (m.chans.get_mut(c), x.as_f64()) {
                            ch.em = v;
                        }
                    }
                }
                if let Some(arr) = a.get("ex").and_then(|v| v.as_array()) {
                    for (c, x) in arr.iter().enumerate() {
                        if let (Some(ch), Some(v)) = (m.chans.get_mut(c), x.as_f64()) {
                            ch.ex = v;
                        }
                    }
                }
                let ni = Arc::new(Item { id, meta: m, src: it.src.clone(), tmp: it.tmp.clone(), file: it.file.clone(), series: it.series.clone() });
                self.items.lock().unwrap().insert(id, ni.clone());
                Ok(Out::Json(ni.meta.to_json()))
            }
            "render" => {
                let it = self.get(u("id") as u32)?;
                let disp = view::parse_disp(a.get("ch").unwrap_or(&json!([])), it.meta.dims.c);
                let r: Vec<f64> = a.get("rect").and_then(|v| v.as_array()).map(|v| v.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
                let rect = if r.len() == 4 { [r[0], r[1], r[2].max(1e-6), r[3].max(1e-6)] } else { [0.0, 0.0, it.meta.dims.x as f64, it.meta.dims.y as f64] };
                let satc = a.get("satc").and_then(|v| v.as_array()).map(|v| [0, 1, 2].map(|k| v.get(k).and_then(|x| x.as_u64()).unwrap_or(255) as u8)).unwrap_or([255, 0, 0]);
                let b = view::render(self, &it, pp(), &disp, rect, u("ow"), u("oh"), a.get("sat").and_then(|v| v.as_bool()).unwrap_or(false), satc)?;
                Ok(Out::Bin(b))
            }
            "plane" => {
                // 면 하나의 값 (f32, 작은 끝 순서)
                let it = self.get(u("id") as u32)?;
                let v = self.plane(&it, pp())?;
                let mut b = Vec::with_capacity(v.len() * 4);
                for x in v.iter() {
                    b.extend_from_slice(&x.to_le_bytes());
                }
                Ok(Out::Bin(b))
            }
            "stats" => {
                let it = self.get(u("id") as u32)?;
                Ok(Out::Json(view::stats(self, &it, pp(), a.get("stack").and_then(|v| v.as_bool()).unwrap_or(false), u("bins").max(16))?))
            }
            "values" => {
                let it = self.get(u("id") as u32)?;
                let d = it.meta.dims;
                let (x, y) = (n("x").floor(), n("y").floor());
                if x < 0.0 || y < 0.0 || x >= d.x as f64 || y >= d.y as f64 {
                    return Ok(Out::Json(json!(null)));
                }
                let mut v = Vec::new();
                for c in 0..d.c {
                    let r = self.region(&it, P { c, ..pp() }, x as usize, y as usize, 1, 1)?;
                    v.push(r[0]);
                }
                Ok(Out::Json(json!(v)))
            }
            "op" => {
                let ids: Vec<u32> = a.get("ids").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
                let job = u("job") as u32;
                let flag = self.job(job);
                let ctx = Ctx { cancel: &flag, progress };
                let r = ops::run(self, &ids, &s("op"), a.get("p").unwrap_or(&json!({})), &ctx);
                self.jobs.lock().unwrap().remove(&job);
                let items = r?;
                Ok(Out::Json(json!({"items": items.iter().map(|it| json!({"id": it.id, "meta": it.meta.to_json()})).collect::<Vec<_>>()})))
            }
            "info" => Ok(Out::Json(ops::info(self, a)?)),
            "save" => {
                // OME-TIFF 저장. ids 여러 개면 한 파일에 여러 이미지(시리즈)
                let ids: Vec<u32> = a.get("ids").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_else(|| vec![u("id") as u32]);
                let its: Vec<Arc<Item>> = ids.iter().map(|&i| self.get(i)).collect::<Result<_, _>>()?;
                let names: Vec<String> = a.get("names").and_then(|v| v.as_array()).map(|v| v.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
                let colors: Vec<[u8; 3]> = a
                    .get("colors")
                    .and_then(|v| v.as_array())
                    .map(|v| v.iter().map(|c| c.as_array().map(|c| [0, 1, 2].map(|k| c.get(k).and_then(|x| x.as_u64()).unwrap_or(255) as u8)).unwrap_or([255, 255, 255])).collect())
                    .unwrap_or_default();
                // 타일(M)이 여럿이면 타일마다 이미지 하나
                let mut metas = Vec::new();
                let mut srcs: Vec<(Arc<Item>, usize)> = Vec::new();
                for it in &its {
                    let d = it.meta.dims;
                    for m in 0..d.m {
                        let mut mm = it.meta.clone();
                        mm.dims.m = 1;
                        if d.m > 1 {
                            mm.name = format!("{} (tile {})", it.meta.name, m + 1);
                        }
                        if let Some(nm) = a.get("name").and_then(|v| v.as_str()) {
                            if its.len() == 1 && d.m == 1 {
                                mm.name = nm.to_string();
                            }
                        }
                        metas.push(mm);
                        srcs.push((it.clone(), m));
                    }
                }
                let job = u("job") as u32;
                let flag = self.job(job);
                let read = |ii: usize, p: P| -> Result<Arc<Vec<f32>>, Error> {
                    let (it, m) = &srcs[ii];
                    self.plane(it, P { m: *m, ..p })
                };
                let outp = PathBuf::from(s("path"));
                if let Some(dir) = outp.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let r = otif::write_ome(&outp, &metas, &names, &colors, &read, progress, &flag);
                self.jobs.lock().unwrap().remove(&job);
                let size = r?;
                Ok(Out::Json(json!({"path": s("path"), "size": size})))
            }
            "rgb" => {
                // 보이는 채널 합성을 원본 크기 8-bit RGB TIFF로 (편집기로 보내기)
                let it = self.get(u("id") as u32)?;
                let d = it.meta.dims;
                let disp = view::parse_disp(a.get("ch").unwrap_or(&json!([])), d.c);
                let mut rgb = vec![0u8; d.plane() * 3];
                let band = 1024usize;
                let mut y = 0;
                while y < d.y {
                    let h = band.min(d.y - y);
                    let px = view::render(self, &it, pp(), &disp, [0.0, y as f64, d.x as f64, h as f64], d.x, h, false, [0, 0, 0])?;
                    for i in 0..d.x * h {
                        rgb[(y * d.x + i) * 3..(y * d.x + i) * 3 + 3].copy_from_slice(&px[i * 4..i * 4 + 3]);
                    }
                    y += h;
                    progress(y as f64 / d.y as f64);
                }
                let q = it.meta.sx * 1000.0;
                let desc = if q > 0.0 { format!("Micrograph Editor\nPixelSize = {:.6} nm\nMPP = {:.8}", q, q / 1000.0) } else { String::new() };
                let path = if !s("path").is_empty() {
                    PathBuf::from(s("path"))
                } else {
                    // 편집기로 보낼 임시 파일: 이름은 사진 이름에서 (파일 이름에 못 쓰는 글자는 바꿈)
                    let nm: String = s("name").chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect();
                    let nm = if nm.trim().is_empty() { format!("send{}", self.next.fetch_add(1, Ordering::Relaxed)) } else { nm.trim().to_string() };
                    let dir = self.root.join(format!("send{}", self.next.fetch_add(1, Ordering::Relaxed)));
                    let _ = std::fs::create_dir_all(&dir);
                    dir.join(format!("{}.tif", nm))
                };
                let never = AtomicBool::new(false);
                let ctx = Ctx { cancel: &never, progress };
                marks::draw(self, &it, a, pp().z, &mut rgb, d.x, d.y, 1.0, &ctx)?;
                otif::write_rgb(&path, d.x, d.y, &rgb, &desc)?;
                Ok(Out::Json(json!({"path": path.to_string_lossy(), "w": d.x, "h": d.y})))
            }
            "montage" => {
                let it = self.get(u("id") as u32)?;
                let never = AtomicBool::new(false);
                let ctx = Ctx { cancel: &never, progress };
                let (path, w, h) = marks::montage(self, &it, a, pp(), &ctx, &|nm: &str| {
                    let nm: String = nm.chars().map(|c| if c.is_alphanumeric() || " ._-()".contains(c) { c } else { '_' }).collect();
                    let nm = if nm.trim().is_empty() { format!("montage{}", self.next.fetch_add(1, Ordering::Relaxed)) } else { nm.trim().to_string() };
                    let dir = self.root.join(format!("send{}", self.next.fetch_add(1, Ordering::Relaxed)));
                    let _ = std::fs::create_dir_all(&dir);
                    dir.join(format!("{}.tif", nm))
                })?;
                Ok(Out::Json(json!({"path": path.to_string_lossy(), "w": w, "h": h})))
            }
            "cancel" => {
                self.cancel(u("job") as u32);
                Ok(Out::Json(json!({})))
            }
            // 정량(Quantify)
            "measure" => Ok(Out::Json(quant::measure(self, &*self.get(u("id") as u32)?, a)?)),
            "profile" => Ok(Out::Json(quant::profile(self, &*self.get(u("id") as u32)?, a)?)),
            "zprofile" => Ok(Out::Json(quant::zprofile(self, &*self.get(u("id") as u32)?, a)?)),
            "hist" => Ok(Out::Json(quant::hist(self, &*self.get(u("id") as u32)?, a)?)),
            "coloc" => Ok(Out::Json(quant::coloc(self, &*self.get(u("id") as u32)?, a)?)),
            "groupstat" => Ok(Out::Json(stat::groupstat(a)?)),
            // 분석(Analysis)
            "seg_run" | "seg_render" | "seg_pick" | "seg_rois" | "autoroi" | "seg_mask" => {
                let it = self.get(u("id") as u32)?;
                let job = u("job") as u32;
                let flag = self.job(job);
                let ctx = Ctx { cancel: &flag, progress };
                let r = match cmd {
                    "seg_run" => seg::run(self, &it, a, &ctx).map(Out::Json),
                    "seg_render" => seg::render(self, &it, a, &ctx).map(Out::Bin),
                    "seg_pick" => seg::pick(self, &it, a, &ctx).map(Out::Json),
                    "seg_rois" => seg::rois(self, &it, a, &ctx).map(Out::Json),
                    "autoroi" => seg::autoroi(self, &it, a, &ctx).map(Out::Json),
                    _ => seg::to_item(self, &it, a, &ctx).map(|x| Out::Json(json!({"items": [{"id": x.id, "meta": x.meta.to_json()}]}))),
                };
                if job != 0 {
                    self.jobs.lock().unwrap().remove(&job);
                }
                r
            }
            "roi_union" => Ok(Out::Json(seg::roi_union(&*self.get(u("id") as u32)?, a)?)),
            "seg_clear" => {
                self.seg.drop_id(u("id") as u32);
                Ok(Out::Json(json!({})))
            }
            "statfn" => {
                // 검증용: 분포 함수 값
                let v = |k: &str| n(k);
                let lam: Vec<f64> = a.get("lam").and_then(|x| x.as_array()).map(|x| x.iter().filter_map(|y| y.as_f64()).collect()).unwrap_or_default();
                let r = match s("f").as_str() {
                    "t_p2" => stat::t_p2(v("t"), v("df")),
                    "f_sf" => stat::f_sf(v("x"), v("d1"), v("d2")),
                    "norm_cdf" => stat::norm_cdf(v("x")),
                    "betai" => stat::betai(v("a"), v("b"), v("x")),
                    "ln_gamma" => stat::ln_gamma(v("x")),
                    "dunnett_cdf" => stat::dunnett_cdf(v("c"), &lam, if a.get("nu").is_some_and(|x| x.is_null()) { f64::INFINITY } else { v("nu") }),
                    _ => return Err(Error::msg("알 수 없는 함수")),
                };
                Ok(Out::Json(json!(r)))
            }
            _ => Err(Error::msg(format!("알 수 없는 분석 명령: {}", cmd))),
        }
    }
}

/// PNG·JPEG: 한 번에 풀어 메모리에 (회색 1채널 / 컬러 3채널)
fn decode_small(path: &Path) -> Result<(Meta, MemPlanes), Error> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let (w, h, bands, planes, dt) = if ext == "png" {
        let (w, h, bands, depth) = crate::other::png_header(path)?;
        let mut dec = png::Decoder::new(std::io::BufReader::new(File::open(path)?));
        dec.set_transformations(png::Transformations::EXPAND);
        let mut r = dec.read_info().map_err(|e| Error::msg(format!("PNG를 읽을 수 없음: {}", e)))?;
        let mut buf = vec![0u8; r.output_buffer_size()];
        let fi = r.next_frame(&mut buf).map_err(|e| Error::msg(format!("PNG를 풀 수 없음: {}", e)))?;
        let (ct, bd) = r.output_color_type();
        let inch = ct.samples();
        let sixteen = bd == png::BitDepth::Sixteen;
        let mut pl = vec![vec![0f32; w * h]; bands];
        for y in 0..h {
            let row = &buf[y * fi.line_size..];
            for x in 0..w {
                for (b, plb) in pl.iter_mut().enumerate() {
                    let s = x * inch + b;
                    plb[y * w + x] = if sixteen { u16::from_be_bytes([row[s * 2], row[s * 2 + 1]]) as f32 } else { row[s] as f32 };
                }
            }
        }
        (w, h, bands, pl, if depth == crate::px::Depth::U16 { DType::U16 } else { DType::U8 })
    } else {
        use zune_jpeg::zune_core::colorspace::ColorSpace;
        use zune_jpeg::zune_core::options::DecoderOptions;
        use zune_jpeg::JpegDecoder;
        let (w, h, bands, _) = crate::other::jpeg_header(path)?;
        let data = std::fs::read(path)?;
        let opts = DecoderOptions::default().jpeg_set_out_colorspace(if bands == 1 { ColorSpace::Luma } else { ColorSpace::RGB }).set_max_width(1 << 16).set_max_height(1 << 16);
        let mut d = JpegDecoder::new_with_options(&data[..], opts);
        let px = d.decode().map_err(|e| Error::msg(format!("JPEG를 풀 수 없음: {:?}", e)))?;
        let mut pl = vec![vec![0f32; w * h]; bands];
        for i in 0..w * h {
            for (b, plb) in pl.iter_mut().enumerate() {
                plb[i] = px.get(i * bands + b).copied().unwrap_or(0) as f32;
            }
        }
        (w, h, bands, pl, DType::U8)
    };
    let dims = Dims::new(w, h, 1, bands, 1, 1);
    let mut meta = Meta::new(&name, dims, dt);
    if bands == 3 {
        meta.chans[0].name = "Red".into();
        meta.chans[1].name = "Green".into();
        meta.chans[2].name = "Blue".into();
    }
    meta.hist.push(json!({"op": "open", "p": {"file": path.to_string_lossy()}}));
    Ok((meta, MemPlanes { dims, planes }))
}

/// 컴퓨터 메모리 크기 (모르면 8 GB로 봄)
fn sys_mem() -> u64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = std::fs::read_to_string("/proc/meminfo") {
            if let Some(kb) = s.lines().find(|l| l.starts_with("MemTotal:")).and_then(|l| l.split_whitespace().nth(1)).and_then(|v| v.parse::<u64>().ok()) {
                return kb * 1024;
            }
        }
    }
    8 << 30
}
