//! 현미경 사진 편집기: 대용량 사진 처리 (데스크톱 앱 전용)
//!
//! 화면·편집 코드는 프로그램(HTML/JS) 하나로 두고, 큰 사진의 화소만 여기서 다룸
//! - 열기: 머리글만 읽어 크기·형식 확인 → 처음 한 번 빠른 읽기 캐시(축소 단계)를 만듦
//! - 화면: 축소본 + 확대한 부분만 원본에서 다시 계산
//! - 저장: 원본 화소에서 바로 계산해 파일에 씀 (16-bit 유지, 스케일바 등은 프로그램이 그린 조각을 합성)

pub mod ana;
pub mod build;
pub mod export;
pub mod io;
pub mod other;
pub mod px;
pub mod render;
pub mod source;
pub mod store;
pub mod tif;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use fast_image_resize as fr;
use serde_json::{json, Value};

use px::{AnyBlock, Depth, Disp};
use render::Geom;
use source::Source;

#[cfg(target_endian = "big")]
compile_error!("bigimg은 little-endian 시스템만 지원함");

#[derive(Debug)]
pub struct Error(pub String);

impl Error {
    pub fn msg(s: impl Into<String>) -> Self {
        Error(s.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(format!("파일 읽기/쓰기 오류: {}", e))
    }
}

impl std::error::Error for Error {}

/// 화소 묶음을 돌려줄 때 앞에 붙이는 머리 (16바이트): "MGB1", 가로, 세로, 띠 수
pub fn with_head(w: usize, h: usize, ch: usize, mut data: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(16 + data.len());
    out.extend_from_slice(b"MGB1");
    out.extend_from_slice(&(w as u32).to_le_bytes());
    out.extend_from_slice(&(h as u32).to_le_bytes());
    out.extend_from_slice(&(ch as u32).to_le_bytes());
    out.append(&mut data);
    out
}

pub struct Engine {
    pub cache_root: PathBuf,
    srcs: Mutex<HashMap<u32, Arc<Source>>>,
    jobs: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    next: AtomicU32,
}

fn kind_name(k: source::Kind) -> &'static str {
    match k {
        source::Kind::Raw => "raw",
        source::Kind::Tiled => "tiled",
        source::Kind::Strips => "strips",
        source::Kind::Other => "other",
    }
}

impl Engine {
    pub fn new(cache_root: PathBuf) -> Self {
        Engine { cache_root, srcs: Mutex::new(HashMap::new()), jobs: Mutex::new(HashMap::new()), next: AtomicU32::new(1) }
    }

    fn get(&self, id: u32) -> Result<Arc<Source>, Error> {
        self.srcs.lock().unwrap().get(&id).cloned().ok_or_else(|| Error::msg("열린 사진이 아님 (다시 열어 주세요)"))
    }

    fn info_of(&self, s: &Source) -> Value {
        json!({
            "w": s.w, "h": s.h, "bands": s.bands, "bits": s.depth.bits(), "kind": kind_name(s.kind),
            "fileSize": s.file_size, "cacheBytes": build::cache_bytes(s),
            "invert": s.invert,
            "meta": {"desc": s.meta.desc, "software": s.meta.software, "xres": s.meta.xres, "yres": s.meta.yres, "unit": s.meta.unit},
        })
    }

    /// 머리글만 보고 크기·형식 확인 (등록하지 않음): 자동 전환 판단용
    pub fn inspect(&self, path: &Path) -> Result<Value, Error> {
        let s = Source::open(path)?;
        Ok(self.info_of(&s))
    }

    /// 사진 열기 (머리글만 읽음). 반환: id와 정보
    pub fn open(&self, path: &Path) -> Result<Value, Error> {
        let s = Source::open(path)?;
        let mut v = self.info_of(&s);
        let ready = build::attach_existing(&s, &self.cache_root);
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        v["id"] = json!(id);
        v["ready"] = json!(ready);
        self.srcs.lock().unwrap().insert(id, Arc::new(s));
        Ok(v)
    }

    pub fn close(&self, id: u32) {
        self.srcs.lock().unwrap().remove(&id);
    }

    pub fn cancel(&self, job: u32) {
        if let Some(c) = self.jobs.lock().unwrap().get(&job) {
            c.store(true, Ordering::SeqCst);
        }
    }

    fn job(&self, job: u32) -> Arc<AtomicBool> {
        let c = Arc::new(AtomicBool::new(false));
        self.jobs.lock().unwrap().insert(job, c.clone());
        c
    }

    /// 빠른 읽기 캐시 만들기 (이미 있으면 바로 끝남)
    pub fn prepare(&self, id: u32, job: u32, progress: &(dyn Fn(f64) + Sync)) -> Result<Value, Error> {
        let s = self.get(id)?;
        let cancel = self.job(job);
        let built = build::prepare(&s, &self.cache_root, progress, &cancel);
        self.jobs.lock().unwrap().remove(&job);
        let built = built?;
        let (lo, hi) = *s.lohi.read().unwrap();
        let levels: Vec<(usize, usize)> = (0..s.n_levels()).map(|l| s.level_dims(l)).collect();
        Ok(json!({"built": built, "lo": lo, "hi": hi, "levels": levels}))
    }

    /// 화면용 축소본 (긴 변 max) RGBA 8-bit
    pub fn overview(&self, id: u32, max: usize, gray: bool) -> Result<Vec<u8>, Error> {
        let s = self.get(id)?;
        let k = (max as f64 / s.w.max(s.h) as f64).min(1.0);
        let (ow, oh) = (((s.w as f64 * k).round() as usize).max(1), ((s.h as f64 * k).round() as usize).max(1));
        // 축소본보다 크거나 같은 가장 작은 단계를 통째로 읽어 Lanczos로 줄임
        let mut l = 0;
        for i in 0..s.n_levels() {
            let (lw, lh) = s.level_dims(i);
            if lw >= ow && lh >= oh {
                l = i;
            }
        }
        let (lw, lh) = s.level_dims(l);
        let (lo, hi) = *s.lohi.read().unwrap();
        let d = Disp::new(s.depth, lo, hi);
        let rgba = match s.depth {
            Depth::U8 => px::to_rgba(&s.read::<u8>(l, 0, 0, lw, lh)?, &d),
            Depth::U16 => px::to_rgba(&s.read::<u16>(l, 0, 0, lw, lh)?, &d),
        };
        let img = if (lw, lh) == (ow, oh) {
            rgba
        } else {
            let src = fr::images::Image::from_vec_u8(lw as u32, lh as u32, rgba, fr::PixelType::U8x4).map_err(|e| Error::msg(e.to_string()))?;
            let mut dst = fr::images::Image::new(ow as u32, oh as u32, fr::PixelType::U8x4);
            fr::Resizer::new()
                .resize(&src, &mut dst, &fr::ResizeOptions::new().resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3)).use_alpha(false))
                .map_err(|e| Error::msg(e.to_string()))?;
            dst.into_vec()
        };
        if gray {
            let g: Vec<u8> = img.chunks_exact(4).map(|c| ((c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114) / 1000) as u8).collect();
            return Ok(with_head(ow, oh, 1, g));
        }
        Ok(with_head(ow, oh, 4, img))
    }

    /// 사진 영역 (x, y, w, h) → ow×oh (화면 확대 부분·자동 감지 다듬기·숫자 인식용). gray면 회색값 1바이트
    #[allow(clippy::too_many_arguments)]
    pub fn region(&self, id: u32, x: f64, y: f64, w: f64, h: f64, ow: usize, oh: usize, gray: bool) -> Result<Vec<u8>, Error> {
        let s = self.get(id)?;
        let g = Geom::view(x, y, w, h, ow, oh);
        let (lo, hi) = *s.lohi.read().unwrap();
        let d = Disp::new(s.depth, lo, hi);
        let blk = match s.depth {
            Depth::U8 => AnyBlock::U8(render::render::<u8>(&s, &g, 1.0, 0, 0, ow, oh)?),
            Depth::U16 => AnyBlock::U16(render::render::<u16>(&s, &g, 1.0, 0, 0, ow, oh)?),
        };
        Ok(match (blk, gray) {
            (AnyBlock::U8(b), false) => with_head(ow, oh, 4, px::to_rgba(&b, &d)),
            (AnyBlock::U16(b), false) => with_head(ow, oh, 4, px::to_rgba(&b, &d)),
            (AnyBlock::U8(b), true) => with_head(ow, oh, 1, px::to_gray(&b, &d)),
            (AnyBlock::U16(b), true) => with_head(ow, oh, 1, px::to_gray(&b, &d)),
        })
    }

    /// 출력(자르기·회전·크기 변경)을 배율 rs로 계산한 RGBA 8-bit (밝기·대비·스케일바 제외: 프로그램이 그림)
    /// rect: 배율 rs 출력 화소 기준 일부만 (i0, j0, 가로, 세로). 없으면 전체
    pub fn render_out(&self, id: u32, g: &Geom, rs: f64, rect: Option<[usize; 4]>) -> Result<Vec<u8>, Error> {
        let s = self.get(id)?;
        let [i0, j0, ow, oh] = rect.unwrap_or([0, 0, ((g.ow * rs).round() as usize).max(1), ((g.oh * rs).round() as usize).max(1)]);
        if ow == 0 || oh == 0 || ow as u64 * oh as u64 > 120_000_000 {
            return Err(Error::msg("미리보기 크기가 잘못됨"));
        }
        let (lo, hi) = *s.lohi.read().unwrap();
        let d = Disp::new(s.depth, lo, hi);
        let rgba = match s.depth {
            Depth::U8 => px::to_rgba(&render::render::<u8>(&s, g, rs, i0, j0, ow, oh)?, &d),
            Depth::U16 => px::to_rgba(&render::render::<u16>(&s, g, rs, i0, j0, ow, oh)?, &d),
        };
        Ok(with_head(ow, oh, 4, rgba))
    }

    /// 저장. body = [JSON 길이(u32)] + JSON(ExportOpts) + 조각 RGBA 바이트들
    pub fn export(&self, id: u32, job: u32, body: &[u8], progress: &(dyn Fn(f64) + Sync)) -> Result<Value, Error> {
        let s = self.get(id)?;
        if body.len() < 4 {
            return Err(Error::msg("저장 요청이 잘못됨"));
        }
        let n = u32::from_le_bytes([body[0], body[1], body[2], body[3]]) as usize;
        let opts: export::ExportOpts = serde_json::from_slice(&body[4..4 + n]).map_err(|e| Error::msg(format!("저장 설정을 읽을 수 없음: {}", e)))?;
        let rest = &body[4 + n..];
        let mut patches = Vec::new();
        for m in &opts.patches {
            let len = m.w * m.h * 4;
            if m.off + len > rest.len() {
                return Err(Error::msg("스케일바·글씨 조각이 잘못됨"));
            }
            patches.push(export::Patch { m: m.clone(), rgba: &rest[m.off..m.off + len] });
        }
        let cancel = self.job(job);
        let r = export::export(&s, &opts, &patches, progress, &cancel);
        self.jobs.lock().unwrap().remove(&job);
        let (w, h, b, bits) = r?;
        let size = std::fs::metadata(&opts.path).map(|m| m.len()).unwrap_or(0);
        Ok(json!({"path": opts.path, "w": w, "h": h, "bands": b, "bits": bits, "bytes": size}))
    }

    pub fn cache_info(&self) -> Value {
        json!({"dir": self.cache_root.to_string_lossy(), "bytes": build::cache_total(&self.cache_root), "limit": build::CACHE_LIMIT})
    }

    /// 지금 열려 있지 않은 사진의 캐시를 모두 지움
    pub fn cache_clear(&self) -> Value {
        let open: Vec<String> = self.srcs.lock().unwrap().values().map(|s| build::cache_key(s)).collect();
        let mut n = 0;
        if let Ok(it) = std::fs::read_dir(&self.cache_root) {
            for e in it.filter_map(|e| e.ok()) {
                let name = e.file_name().to_string_lossy().to_string();
                if e.path().is_dir() && !open.contains(&name) && std::fs::remove_dir_all(e.path()).is_ok() {
                    n += 1;
                }
            }
        }
        json!({"removed": n, "bytes": build::cache_total(&self.cache_root)})
    }
}
