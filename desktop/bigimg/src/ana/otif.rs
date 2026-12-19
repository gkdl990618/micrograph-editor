//! TIFF 여러 장 읽기(OME-TIFF·ImageJ·일반 여러 장)와 OME-TIFF 쓰기
//! - 읽기: IFD를 직접 따라가며 면마다 위치를 기억. 비압축은 파일에서 바로, 압축은 tiff 크레이트로 풂
//! - 쓰기: 비압축 OME-TIFF (4 GB 가까우면 BigTIFF). 채널·배율·대물렌즈·처리 이력을 OME-XML에 기록

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use roxmltree::Document;
use tiff::decoder::{Decoder, DecodingResult, Limits};

use super::meta::{DType, Dims, Meta, P};
use super::src::{PlaneSrc, Raw};
use crate::io::{pread_exact, pwrite_all};
use crate::Error;

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub chain: usize,
    pub w: usize,
    pub h: usize,
    pub bits: u16,
    pub sf: u16,
    pub spp: u16,
    pub planar: u16,
    pub comp: u16,
    pub photo: u16,
    pub subfile: u32,
    pub tiled: bool,
    pub cw: usize,
    pub ch: usize,
    pub offsets: Vec<u64>,
    pub counts: Vec<u64>,
    pub desc: String,
    pub xres: f64,
    pub unit: u16,
}

impl Page {
    fn raw(&self) -> Option<Raw> {
        Some(match (self.bits, self.sf) {
            (8, 1) | (8, 0) => Raw::U8,
            (16, 1) | (16, 0) => Raw::U16,
            (16, 2) => Raw::I16,
            (32, 1) | (32, 0) => Raw::U32,
            (32, 3) => Raw::F32,
            _ => return None,
        })
    }
}

struct Rd<'a> {
    f: &'a File,
    be: bool,
}

impl Rd<'_> {
    fn bytes(&self, off: u64, n: usize) -> Result<Vec<u8>, Error> {
        let mut b = vec![0u8; n];
        pread_exact(self.f, &mut b, off)?;
        Ok(b)
    }
    fn u16(&self, b: &[u8]) -> u16 {
        let a = [b[0], b[1]];
        if self.be {
            u16::from_be_bytes(a)
        } else {
            u16::from_le_bytes(a)
        }
    }
    fn u32(&self, b: &[u8]) -> u32 {
        let a = [b[0], b[1], b[2], b[3]];
        if self.be {
            u32::from_be_bytes(a)
        } else {
            u32::from_le_bytes(a)
        }
    }
    fn u64(&self, b: &[u8]) -> u64 {
        let a: [u8; 8] = b[..8].try_into().unwrap();
        if self.be {
            u64::from_be_bytes(a)
        } else {
            u64::from_le_bytes(a)
        }
    }
}

fn tsize(t: u16) -> usize {
    match t {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 | 16 | 17 | 18 => 8,
        _ => 1,
    }
}

/// TIFF의 모든 IFD(면) 정보
pub fn walk(path: &Path) -> Result<(bool, Vec<Page>), Error> {
    let f = File::open(path)?;
    let flen = f.metadata()?.len();
    let mut h = [0u8; 16];
    pread_exact(&f, &mut h[..8], 0).map_err(|_| Error::msg("TIFF 파일이 아님"))?;
    let be = match &h[..2] {
        b"II" => false,
        b"MM" => true,
        _ => return Err(Error::msg("TIFF 파일이 아님")),
    };
    let r = Rd { f: &f, be };
    let magic = r.u16(&h[2..4]);
    let big = match magic {
        42 => false,
        43 => true,
        _ => return Err(Error::msg("TIFF 파일이 아님")),
    };
    let mut off = if big {
        pread_exact(&f, &mut h[..16], 0)?;
        r.u64(&h[8..16])
    } else {
        r.u32(&h[4..8]) as u64
    };
    let mut pages = Vec::new();
    let mut seen = HashSet::new();
    let (cnt_sz, ent_sz, ptr_sz) = if big { (8usize, 20usize, 8usize) } else { (2, 12, 4) };
    while off != 0 && off < flen && seen.insert(off) && pages.len() < 200_000 {
        let cb = r.bytes(off, cnt_sz)?;
        let n = if big { r.u64(&cb) as usize } else { r.u16(&cb) as usize };
        if n == 0 || n > 4096 {
            break;
        }
        let eb = r.bytes(off + cnt_sz as u64, n * ent_sz + ptr_sz)?;
        let mut pg = Page { chain: pages.len(), spp: 1, planar: 1, comp: 1, photo: 1, sf: 1, bits: 1, ..Default::default() };
        let mut rps = 0usize;
        for i in 0..n {
            let e = &eb[i * ent_sz..(i + 1) * ent_sz];
            let tag = r.u16(&e[0..2]);
            let typ = r.u16(&e[2..4]);
            let count = if big { r.u64(&e[4..12]) } else { r.u32(&e[4..8]) as u64 } as usize;
            let sz = tsize(typ) * count;
            let inline = if big { sz <= 8 } else { sz <= 4 };
            let vb: Vec<u8> = if inline {
                e[if big { 12 } else { 8 }..].to_vec()
            } else {
                let p = if big { r.u64(&e[12..20]) } else { r.u32(&e[8..12]) as u64 };
                if p + sz as u64 > flen {
                    continue;
                }
                if tag == 270 && pages.len() > 0 && sz > 4096 {
                    continue; // 뒤쪽 면의 긴 설명은 건너뜀
                }
                r.bytes(p, sz)?
            };
            let ints = || -> Vec<u64> {
                (0..count)
                    .map(|k| match typ {
                        1 | 7 => vb[k] as u64,
                        3 => r.u16(&vb[k * 2..]) as u64,
                        4 | 9 => r.u32(&vb[k * 4..]) as u64,
                        16 | 17 | 18 => r.u64(&vb[k * 8..]),
                        _ => 0,
                    })
                    .collect()
            };
            match tag {
                254 => pg.subfile = ints().first().copied().unwrap_or(0) as u32,
                256 => pg.w = ints().first().copied().unwrap_or(0) as usize,
                257 => pg.h = ints().first().copied().unwrap_or(0) as usize,
                258 => pg.bits = ints().first().copied().unwrap_or(1) as u16,
                259 => pg.comp = ints().first().copied().unwrap_or(1) as u16,
                262 => pg.photo = ints().first().copied().unwrap_or(1) as u16,
                270 => pg.desc = String::from_utf8_lossy(&vb[..count.min(vb.len())]).trim_end_matches('\0').to_string(),
                273 | 324 => pg.offsets = ints(),
                277 => pg.spp = ints().first().copied().unwrap_or(1) as u16,
                278 => rps = ints().first().copied().unwrap_or(0) as usize,
                279 | 325 => pg.counts = ints(),
                282 => {
                    if typ == 5 && vb.len() >= 8 {
                        let (a, b) = (r.u32(&vb[0..4]) as f64, r.u32(&vb[4..8]) as f64);
                        pg.xres = if b > 0.0 { a / b } else { 0.0 };
                    }
                }
                284 => pg.planar = ints().first().copied().unwrap_or(1) as u16,
                296 => pg.unit = ints().first().copied().unwrap_or(2) as u16,
                322 => {
                    pg.tiled = true;
                    pg.cw = ints().first().copied().unwrap_or(0) as usize
                }
                323 => pg.ch = ints().first().copied().unwrap_or(0) as usize,
                339 => pg.sf = ints().first().copied().unwrap_or(1) as u16,
                _ => {}
            }
        }
        if !pg.tiled {
            pg.cw = pg.w;
            pg.ch = if rps == 0 { pg.h } else { rps.min(pg.h).max(1) };
        }
        let next = &eb[n * ent_sz..];
        off = if big { r.u64(next) } else { r.u32(next) as u64 };
        pages.push(pg);
    }
    if pages.is_empty() {
        return Err(Error::msg("TIFF 안에 사진이 없음"));
    }
    Ok((be, pages))
}

/// TIFF 면 읽기
pub struct TifPlanes {
    pub path: PathBuf,
    file: File,
    be: bool,
    pub dims: Dims,
    pages: Vec<Page>,
    /// 면 번호 → (IFD 번호, 샘플 번호)
    pub map: Vec<(usize, usize)>,
    last: Mutex<Option<(usize, Arc<Vec<f32>>)>>,
}

impl TifPlanes {
    /// 한 IFD 전체(모든 샘플, 섞인 순서)를 f32로
    fn decode_page(&self, pi: usize) -> Result<Arc<Vec<f32>>, Error> {
        if let Some((k, v)) = self.last.lock().unwrap().as_ref() {
            if *k == pi {
                return Ok(v.clone());
            }
        }
        let pg = &self.pages[pi];
        let spp = pg.spp as usize;
        let n = pg.w * pg.h * spp;
        let mut out = vec![0f32; n];
        let raw = pg.raw().ok_or_else(|| Error::msg(format!("지원하지 않는 화소 형식 ({}-bit)", pg.bits)))?;
        if pg.comp == 1 && pg.planar == 1 {
            let k = raw.bytes();
            if pg.tiled {
                let ta = pg.w.div_ceil(pg.cw);
                for (ti, &o) in pg.offsets.iter().enumerate() {
                    let (tx, ty) = (ti % ta, ti / ta);
                    if ty * pg.ch >= pg.h {
                        break;
                    }
                    let mut b = vec![0u8; pg.cw * pg.ch * spp * k];
                    pread_exact(&self.file, &mut b, o)?;
                    let vw = (pg.w - tx * pg.cw).min(pg.cw);
                    let vh = (pg.h - ty * pg.ch).min(pg.ch);
                    for y in 0..vh {
                        let dst = ((ty * pg.ch + y) * pg.w + tx * pg.cw) * spp;
                        raw.convert(&b[y * pg.cw * spp * k..], k, vw * spp, self.be, &mut out[dst..dst + vw * spp]);
                    }
                }
            } else {
                let row = pg.w * spp * k;
                for (si, &o) in pg.offsets.iter().enumerate() {
                    let y0 = si * pg.ch;
                    if y0 >= pg.h {
                        break;
                    }
                    let rows = (pg.h - y0).min(pg.ch);
                    let mut b = vec![0u8; rows * row];
                    pread_exact(&self.file, &mut b, o)?;
                    raw.convert(&b, k, rows * pg.w * spp, self.be, &mut out[y0 * pg.w * spp..(y0 + rows) * pg.w * spp]);
                }
            }
        } else {
            let f = File::open(&self.path)?;
            let mut dec = Decoder::new(BufReader::new(f)).map_err(|e| Error::msg(e.to_string()))?.with_limits(Limits::unlimited());
            if pg.chain > 0 {
                dec.seek_to_image(pg.chain).map_err(|e| Error::msg(e.to_string()))?;
            }
            let res = dec.read_image().map_err(|e| Error::msg(format!("TIFF 면을 풀 수 없음: {}", e)))?;
            let m = n.min(match &res {
                DecodingResult::U8(v) => v.len(),
                DecodingResult::U16(v) => v.len(),
                DecodingResult::U32(v) => v.len(),
                DecodingResult::I16(v) => v.len(),
                DecodingResult::F32(v) => v.len(),
                DecodingResult::F64(v) => v.len(),
                _ => 0,
            });
            for i in 0..m {
                out[i] = match &res {
                    DecodingResult::U8(v) => v[i] as f32,
                    DecodingResult::U16(v) => v[i] as f32,
                    DecodingResult::U32(v) => v[i] as f32,
                    DecodingResult::I16(v) => v[i] as f32,
                    DecodingResult::F32(v) => v[i],
                    DecodingResult::F64(v) => v[i] as f32,
                    _ => 0.0,
                };
            }
        }
        let a = Arc::new(out);
        *self.last.lock().unwrap() = Some((pi, a.clone()));
        Ok(a)
    }
}

impl PlaneSrc for TifPlanes {
    fn dims(&self) -> Dims {
        self.dims
    }
    fn read(&self, p: P, out: &mut [f32]) -> Result<(), Error> {
        let (pi, s) = self.map[self.dims.idx(p)];
        let pg = &self.pages[pi];
        // 비압축·한 샘플이면 바로 읽음
        if pg.comp == 1 && pg.spp == 1 && !pg.tiled {
            if let Some(raw) = pg.raw() {
                let k = raw.bytes();
                let row = pg.w * k;
                for (si, &o) in pg.offsets.iter().enumerate() {
                    let y0 = si * pg.ch;
                    if y0 >= pg.h {
                        break;
                    }
                    let rows = (pg.h - y0).min(pg.ch);
                    let mut b = vec![0u8; rows * row];
                    pread_exact(&self.file, &mut b, o)?;
                    raw.convert(&b, k, rows * pg.w, self.be, &mut out[y0 * pg.w..(y0 + rows) * pg.w]);
                }
                return Ok(());
            }
        }
        let all = self.decode_page(pi)?;
        let spp = pg.spp as usize;
        for (i, o) in out.iter_mut().enumerate().take(pg.w * pg.h) {
            *o = all[i * spp + s];
        }
        Ok(())
    }
    fn file_path(&self) -> Option<PathBuf> {
        Some(self.path.clone())
    }
}

pub struct TifSeries {
    pub meta: Meta,
    pub planes: TifPlanes,
}

fn attr_f(n: roxmltree::Node, a: &str) -> f64 {
    n.attribute(a).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0)
}

fn len_um(v: f64, unit: Option<&str>) -> f64 {
    v * match unit.unwrap_or("µm") {
        "nm" => 1e-3,
        "mm" => 1e3,
        "m" => 1e6,
        "cm" => 1e4,
        "Å" => 1e-4,
        _ => 1.0,
    }
}

/// TIFF 열기: OME-XML → ImageJ → 일반 여러 장 순서로 해석
pub fn open(path: &Path) -> Result<Vec<TifSeries>, Error> {
    let (be, pages) = walk(path)?;
    let desc = pages[0].desc.clone();
    let name0 = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mk = |dims: Dims, map: Vec<(usize, usize)>| -> Result<TifPlanes, Error> {
        Ok(TifPlanes { path: path.to_path_buf(), file: File::open(path)?, be, dims, pages: pages.clone(), map, last: Mutex::new(None) })
    };
    let dtype_of = |pg: &Page| -> DType {
        match (pg.bits, pg.sf) {
            (8, _) => DType::U8,
            (16, 1) | (16, 0) => DType::U16,
            _ => DType::F32,
        }
    };

    // 1) OME-TIFF
    if desc.contains("<OME") {
        if let Ok(doc) = Document::parse_with_options(&desc, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }) {
            let mut out = Vec::new();
            let mut ifd_base = 0usize;
            let ours: Option<serde_json::Value> = doc
                .descendants()
                .find(|n| n.has_tag_name("CommentAnnotation") && n.attribute("Namespace") == Some("micrograph-editor/meta"))
                .and_then(|n| n.children().find(|c| c.has_tag_name("Value")))
                .and_then(|v| v.text())
                .and_then(|t| serde_json::from_str(t).ok());
            for (ii, img) in doc.descendants().filter(|n| n.has_tag_name("Image")).enumerate() {
                let Some(px) = img.children().find(|n| n.has_tag_name("Pixels")) else { continue };
                let g = |a: &str| px.attribute(a).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).max(1);
                let (sx, sy, sz, sc, st) = (g("SizeX"), g("SizeY"), g("SizeZ"), g("SizeC"), g("SizeT"));
                let order = px.attribute("DimensionOrder").unwrap_or("XYCZT").to_string();
                let chans: Vec<roxmltree::Node> = px.children().filter(|n| n.has_tag_name("Channel")).collect();
                let spp_ch = chans.first().and_then(|c| c.attribute("SamplesPerPixel")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
                let ncs = sc / spp_ch.min(sc).max(1); // IFD 기준 채널 수
                let nplanes = sz * ncs * st;
                // 선형 번호 → (z, c, t)
                let dec = |k: usize| -> (usize, usize, usize) {
                    let mut r = k;
                    let (mut z, mut c, mut t) = (0, 0, 0);
                    for ch in order.chars().skip(2) {
                        match ch {
                            'Z' => {
                                z = r % sz;
                                r /= sz;
                            }
                            'C' => {
                                c = r % ncs;
                                r /= ncs;
                            }
                            'T' => {
                                t = r % st;
                                r /= st;
                            }
                            _ => {}
                        }
                    }
                    (z, c, t)
                };
                let enc = |z: usize, c: usize, t: usize| -> usize {
                    let mut k = 0;
                    let mut mul = 1;
                    for ch in order.chars().skip(2) {
                        let (v, n) = match ch {
                            'Z' => (z, sz),
                            'C' => (c, ncs),
                            _ => (t, st),
                        };
                        k += v * mul;
                        mul *= n;
                    }
                    k
                };
                let mut lin2ifd: Vec<Option<usize>> = vec![None; nplanes];
                let tds: Vec<roxmltree::Node> = px.children().filter(|n| n.has_tag_name("TiffData")).collect();
                if tds.is_empty() {
                    for (k, v) in lin2ifd.iter_mut().enumerate() {
                        *v = Some(ifd_base + k);
                    }
                } else {
                    for td in &tds {
                        let gi = |a: &str| td.attribute(a).and_then(|v| v.trim().parse::<usize>().ok());
                        let ifd = gi("IFD").unwrap_or(0);
                        let pc = gi("PlaneCount").unwrap_or(if tds.len() == 1 && td.attribute("IFD").is_none() { nplanes } else { 1 });
                        let start = enc(gi("FirstZ").unwrap_or(0), gi("FirstC").unwrap_or(0), gi("FirstT").unwrap_or(0));
                        for k in 0..pc {
                            if start + k < nplanes {
                                lin2ifd[start + k] = Some(ifd + k);
                            }
                        }
                    }
                }
                ifd_base += nplanes;
                let dims = Dims::new(sx, sy, sz, sc, st, 1);
                let mut map = vec![(0usize, 0usize); dims.planes()];
                let mut ok = true;
                for (k, v) in lin2ifd.iter().enumerate() {
                    let (z, c, t) = dec(k);
                    let Some(ifd) = *v else {
                        ok = false;
                        break;
                    };
                    if ifd >= pages.len() {
                        ok = false;
                        break;
                    }
                    for s in 0..spp_ch {
                        let cc = c * spp_ch + s;
                        if cc < sc {
                            map[dims.idx(P::new(0, t, z, cc))] = (ifd, if pages[ifd].spp as usize > 1 { s } else { 0 });
                        }
                    }
                }
                if !ok {
                    continue;
                }
                let pg0 = &pages[map[0].0];
                let mut meta = Meta::new(img.attribute("Name").unwrap_or(&name0), dims, dtype_of(pg0));
                if let Some(b) = px.attribute("SignificantBits").and_then(|v| v.parse::<u32>().ok()) {
                    meta.bits = b.clamp(1, 32);
                }
                meta.sx = len_um(attr_f(px, "PhysicalSizeX"), px.attribute("PhysicalSizeXUnit"));
                meta.sy = len_um(attr_f(px, "PhysicalSizeY"), px.attribute("PhysicalSizeYUnit"));
                meta.sz = len_um(attr_f(px, "PhysicalSizeZ"), px.attribute("PhysicalSizeZUnit"));
                meta.dt = attr_f(px, "TimeIncrement");
                for (i, c) in chans.iter().enumerate().take(sc) {
                    if let Some(n) = c.attribute("Name") {
                        meta.chans[i].name = n.to_string();
                    }
                    if let Some(v) = c.attribute("Color").and_then(|v| v.trim().parse::<i64>().ok()) {
                        let u = v as u32;
                        meta.chans[i].color = [(u >> 24) as u8, (u >> 16) as u8, (u >> 8) as u8];
                    }
                    meta.chans[i].ex = attr_f(*c, "ExcitationWavelength");
                    meta.chans[i].em = attr_f(*c, "EmissionWavelength");
                }
                // 이 프로그램이 저장한 파일이면 원래 정보(이력 등)를 그대로 되살림
                if let Some(arr) = ours.as_ref().and_then(|o| o.get(ii)) {
                    if let Ok(mut m2) = serde_json::from_value::<Meta>(arr.clone()) {
                        m2.dims = dims;
                        m2.dtype = meta.dtype;
                        if m2.chans.len() != sc {
                            m2.chans = meta.chans.clone();
                        }
                        meta = m2;
                    }
                }
                out.push(TifSeries { meta, planes: mk(dims, map)? });
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }
    }

    // 2) ImageJ
    let main: Vec<usize> = (0..pages.len()).filter(|&i| pages[i].subfile & 1 == 0 && pages[i].w == pages[0].w && pages[i].h == pages[0].h).collect();
    let pg0 = &pages[0];
    let rgb = pg0.spp >= 3 && pg0.photo == 2;
    if desc.starts_with("ImageJ=") {
        let kv = |k: &str| desc.lines().find_map(|l| l.strip_prefix(&format!("{}=", k))).map(|s| s.trim().to_string());
        let n = |k: &str| kv(k).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
        let (c, z, t) = (n("channels"), n("slices"), n("frames"));
        let total = n("images");
        if c * z * t == total && total <= main.len() && !rgb {
            let dims = Dims::new(pg0.w, pg0.h, z, c, t, 1);
            let mut map = vec![(0, 0); dims.planes()];
            for k in 0..total {
                let (cc, zz, tt) = (k % c, (k / c) % z, k / (c * z));
                map[dims.idx(P::new(0, tt, zz, cc))] = (main[k], 0);
            }
            let mut meta = Meta::new(&name0, dims, dtype_of(pg0));
            let unit = kv("unit").unwrap_or_default();
            let us = match unit.as_str() {
                "nm" => 1e-3,
                "mm" => 1e3,
                "micron" | "um" | "µm" | "\\u00B5m" => 1.0,
                _ => 0.0,
            };
            if pg0.xres > 0.0 && us > 0.0 {
                meta.sx = us / pg0.xres;
                meta.sy = meta.sx;
            }
            if let Some(s) = kv("spacing").and_then(|v| v.parse::<f64>().ok()) {
                meta.sz = s * if us > 0.0 { us } else { 1.0 };
            }
            if let Some(s) = kv("finterval").and_then(|v| v.parse::<f64>().ok()) {
                meta.dt = s;
            }
            return Ok(vec![TifSeries { meta, planes: mk(dims, map)? }]);
        }
    }

    // 3) 일반: 같은 크기의 면들을 Z로, RGB는 채널 3개
    let nc = if rgb { 3 } else { 1 };
    let dims = Dims::new(pg0.w, pg0.h, main.len(), nc, 1, 1);
    let mut map = vec![(0, 0); dims.planes()];
    for (z, &pi) in main.iter().enumerate() {
        for c in 0..nc {
            map[dims.idx(P::new(0, 0, z, c))] = (pi, c);
        }
    }
    let mut meta = Meta::new(&name0, dims, dtype_of(pg0));
    if rgb {
        meta.chans[0].name = "Red".into();
        meta.chans[1].name = "Green".into();
        meta.chans[2].name = "Blue".into();
    }
    // 이 프로그램(편집기)이 저장한 TIFF의 배율
    if let Some(q) = desc.lines().find_map(|l| l.trim().strip_prefix("PixelSize = ")).and_then(|s| s.trim_end_matches("nm").trim().parse::<f64>().ok()) {
        meta.sx = q / 1000.0;
        meta.sy = meta.sx;
    } else if pg0.xres > 0.0 && (pg0.unit == 3 || pg0.unit == 2) && pg0.xres > 1000.0 {
        // 해상도 태그가 µm 단위로 의미 있게 적힌 경우만 (cm: 10000 µm, inch: 25400 µm)
        meta.sx = if pg0.unit == 3 { 1e4 } else { 25400.0 } / pg0.xres;
        meta.sy = meta.sx;
    }
    Ok(vec![TifSeries { meta, planes: mk(dims, map)? }])
}

/* ---------- 쓰기 ---------- */

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// OME-XML (이 프로그램의 정보도 CommentAnnotation에 JSON으로 넣어 다시 열 때 그대로 되살림)
pub fn ome_xml(metas: &[Meta], names: &[String], colors: &[[u8; 3]]) -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<OME xmlns=\"http://www.openmicroscopy.org/Schemas/OME/2016-06\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:schemaLocation=\"http://www.openmicroscopy.org/Schemas/OME/2016-06 http://www.openmicroscopy.org/Schemas/OME/2016-06/ome.xsd\" Creator=\"Micrograph Editor\">");
    let m0 = &metas[0];
    let has_obj = m0.na > 0.0 || m0.mag > 0.0 || !m0.objective.is_empty();
    if has_obj || !m0.system.is_empty() {
        s += "<Instrument ID=\"Instrument:0\">";
        if !m0.system.is_empty() {
            s += &format!("<Microscope Model=\"{}\"/>", xml_esc(&m0.system));
        }
        if has_obj {
            s += "<Objective ID=\"Objective:0:0\"";
            if !m0.objective.is_empty() {
                s += &format!(" Model=\"{}\"", xml_esc(&m0.objective));
            }
            if m0.na > 0.0 {
                s += &format!(" LensNA=\"{}\"", m0.na);
            }
            if m0.mag > 0.0 {
                s += &format!(" NominalMagnification=\"{}\"", m0.mag);
            }
            s += "/>";
        }
        s += "</Instrument>";
    }
    let mut ifd = 0usize;
    for (ii, m) in metas.iter().enumerate() {
        let d = m.dims;
        let ty = match m.dtype {
            DType::U8 => "uint8",
            DType::U16 => "uint16",
            DType::F32 => "float",
        };
        s += &format!("<Image ID=\"Image:{}\" Name=\"{}\">", ii, xml_esc(&m.name));
        if has_obj || !m0.system.is_empty() {
            s += "<InstrumentRef ID=\"Instrument:0\"/>";
        }
        if has_obj {
            s += "<ObjectiveSettings ID=\"Objective:0:0\"";
            if m.ri > 0.0 {
                s += &format!(" RefractiveIndex=\"{}\"", m.ri);
            }
            s += "/>";
        }
        s += &format!("<Pixels ID=\"Pixels:{}\" DimensionOrder=\"XYCZT\" Type=\"{}\" SizeX=\"{}\" SizeY=\"{}\" SizeZ=\"{}\" SizeC=\"{}\" SizeT=\"{}\" BigEndian=\"false\" Interleaved=\"false\"", ii, ty, d.x, d.y, d.z, d.c, d.t);
        if m.dtype != DType::F32 {
            s += &format!(" SignificantBits=\"{}\"", m.bits.min(m.dtype.bytes() as u32 * 8));
        }
        if m.sx > 0.0 {
            s += &format!(" PhysicalSizeX=\"{}\" PhysicalSizeXUnit=\"µm\"", m.sx);
        }
        if m.sy > 0.0 {
            s += &format!(" PhysicalSizeY=\"{}\" PhysicalSizeYUnit=\"µm\"", m.sy);
        }
        if m.sz > 0.0 {
            s += &format!(" PhysicalSizeZ=\"{}\" PhysicalSizeZUnit=\"µm\"", m.sz);
        }
        if m.dt > 0.0 {
            s += &format!(" TimeIncrement=\"{}\" TimeIncrementUnit=\"s\"", m.dt);
        }
        s += ">";
        for c in 0..d.c {
            let nm = names.get(c).cloned().unwrap_or_else(|| m.chans.get(c).map(|x| x.name.clone()).unwrap_or_default());
            let col = colors.get(c).copied().unwrap_or_else(|| m.chans.get(c).map(|x| x.color).unwrap_or([255, 255, 255]));
            let rgba = ((col[0] as u32) << 24 | (col[1] as u32) << 16 | (col[2] as u32) << 8 | 255) as i32;
            s += &format!("<Channel ID=\"Channel:{}:{}\" Name=\"{}\" SamplesPerPixel=\"1\" Color=\"{}\"", ii, c, xml_esc(&nm), rgba);
            if m.scope == "widefield" {
                s += " AcquisitionMode=\"WideField\"";
            } else if m.scope == "confocal" {
                s += " AcquisitionMode=\"LaserScanningConfocalMicroscopy\"";
            }
            if let Some(ch) = m.chans.get(c) {
                if ch.ex > 0.0 {
                    s += &format!(" ExcitationWavelength=\"{}\" ExcitationWavelengthUnit=\"nm\"", ch.ex);
                }
                if ch.em > 0.0 {
                    s += &format!(" EmissionWavelength=\"{}\" EmissionWavelengthUnit=\"nm\"", ch.em);
                }
            }
            s += "/>";
        }
        let n = d.z * d.c * d.t;
        s += &format!("<TiffData IFD=\"{}\" PlaneCount=\"{}\"/>", ifd, n);
        ifd += n;
        s += "</Pixels>";
        s += &format!("<AnnotationRef ID=\"Annotation:{}\"/>", 0);
        s += "</Image>";
    }
    let js: Vec<serde_json::Value> = metas.iter().map(|m| m.to_json()).collect();
    s += &format!(
        "<StructuredAnnotations><CommentAnnotation ID=\"Annotation:0\" Namespace=\"micrograph-editor/meta\"><Value>{}</Value></CommentAnnotation></StructuredAnnotations>",
        xml_esc(&serde_json::to_string(&js).unwrap_or_default())
    );
    s += "</OME>";
    s
}

struct TW {
    f: File,
    big: bool,
    pos: u64,
}

impl TW {
    fn put(&mut self, b: &[u8]) -> Result<u64, Error> {
        let at = self.pos;
        pwrite_all(&self.f, b, at)?;
        self.pos += b.len() as u64;
        // 2바이트 경계 맞춤
        if self.pos % 2 == 1 {
            pwrite_all(&self.f, &[0], self.pos)?;
            self.pos += 1;
        }
        Ok(at)
    }
}

/// IFD 항목 (태그, 형식, 값들)
enum V {
    Short(Vec<u16>),
    Long(Vec<u32>),
    Long8(Vec<u64>),
    Ascii(Vec<u8>),
    Rational(u32, u32),
}

fn ifd_bytes(w: &mut TW, entries: &mut [(u16, V)]) -> Result<(u64, u64), Error> {
    entries.sort_by_key(|e| e.0);
    let big = w.big;
    let mut tab: Vec<u8> = Vec::new();
    let n = entries.len();
    if big {
        tab.extend_from_slice(&(n as u64).to_le_bytes());
    } else {
        tab.extend_from_slice(&(n as u16).to_le_bytes());
    }
    // 바깥에 둘 값들을 먼저 씀
    let mut fixed: Vec<(u16, u16, u64, Vec<u8>)> = Vec::new();
    for (tag, v) in entries.iter() {
        let (typ, cnt, data): (u16, u64, Vec<u8>) = match v {
            V::Short(a) => (3, a.len() as u64, a.iter().flat_map(|x| x.to_le_bytes()).collect()),
            V::Long(a) => (4, a.len() as u64, a.iter().flat_map(|x| x.to_le_bytes()).collect()),
            V::Long8(a) => (16, a.len() as u64, a.iter().flat_map(|x| x.to_le_bytes()).collect()),
            V::Ascii(a) => {
                let mut b = a.clone();
                b.push(0);
                (2, b.len() as u64, b)
            }
            V::Rational(a, b) => (5, 1, [a.to_le_bytes(), b.to_le_bytes()].concat()),
        };
        let lim = if big { 8 } else { 4 };
        let val = if data.len() <= lim {
            let mut d = data.clone();
            d.resize(lim, 0);
            d
        } else {
            let at = w.put(&data)?;
            if big {
                at.to_le_bytes().to_vec()
            } else {
                (at as u32).to_le_bytes().to_vec()
            }
        };
        fixed.push((*tag, typ, cnt, val));
    }
    for (tag, typ, cnt, val) in fixed {
        tab.extend_from_slice(&tag.to_le_bytes());
        tab.extend_from_slice(&typ.to_le_bytes());
        if big {
            tab.extend_from_slice(&cnt.to_le_bytes());
        } else {
            tab.extend_from_slice(&(cnt as u32).to_le_bytes());
        }
        tab.extend_from_slice(&val);
    }
    let next_at = tab.len() as u64;
    tab.extend_from_slice(&if big { vec![0u8; 8] } else { vec![0u8; 4] });
    let at = w.put(&tab)?;
    Ok((at, at + next_at))
}

/// 면 읽기 함수: (이미지 번호, 면) → f32 화소
pub type ReadFn<'a> = dyn Fn(usize, P) -> Result<Arc<Vec<f32>>, Error> + Sync + 'a;

/// OME-TIFF 저장 (여러 이미지 = 타일 등)
pub fn write_ome(path: &Path, metas: &[Meta], names: &[String], colors: &[[u8; 3]], read: &ReadFn, progress: &(dyn Fn(f64) + Sync), cancel: &AtomicBool) -> Result<u64, Error> {
    let total: u64 = metas.iter().map(|m| (m.dims.plane() * m.dtype.bytes() * m.dims.z * m.dims.c * m.dims.t) as u64).sum();
    let big = total > 3_900_000_000;
    let tmp = path.with_extension("tmp-writing");
    let f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&tmp)?;
    let mut w = TW { f, big, pos: 0 };
    if big {
        w.put(&[b'I', b'I', 43, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])?;
    } else {
        w.put(&[b'I', b'I', 42, 0, 0, 0, 0, 0])?;
    }
    let first_ptr: u64 = if big { 8 } else { 4 };
    let mut prev_next = first_ptr;
    let xml = ome_xml(metas, names, colors);
    let nall: usize = metas.iter().map(|m| m.dims.z * m.dims.c * m.dims.t).sum();
    let mut done = 0usize;
    for (ii, m) in metas.iter().enumerate() {
        let d = m.dims;
        let k = m.dtype.bytes();
        let row = d.x * k;
        let rps = ((1usize << 20) / row.max(1)).clamp(1, d.y);
        let ns = d.y.div_ceil(rps);
        for t in 0..d.t {
            for z in 0..d.z {
                for c in 0..d.c {
                    if cancel.load(Ordering::Relaxed) {
                        drop(w);
                        let _ = std::fs::remove_file(&tmp);
                        return Err(Error::msg("취소됨"));
                    }
                    let pl = read(ii, P::new(0, t, z, c))?;
                    let bytes = super::src::encode(&pl, m.dtype);
                    let data_at = w.put(&bytes)?;
                    let offs: Vec<u64> = (0..ns).map(|s| data_at + (s * rps * row) as u64).collect();
                    let cnts: Vec<u64> = (0..ns).map(|s| (((s + 1) * rps).min(d.y) - s * rps) as u64 * row as u64).collect();
                    let res = if m.sx > 0.0 { ((1e4 / m.sx) * 1000.0).round() as u32 } else { 72000 };
                    let mut e: Vec<(u16, V)> = vec![
                        (254, V::Long(vec![0])),
                        (256, V::Long(vec![d.x as u32])),
                        (257, V::Long(vec![d.y as u32])),
                        (258, V::Short(vec![(k * 8) as u16])),
                        (259, V::Short(vec![1])),
                        (262, V::Short(vec![1])),
                        (277, V::Short(vec![1])),
                        (278, V::Long(vec![rps as u32])),
                        (282, V::Rational(res, 1000)),
                        (283, V::Rational(res, 1000)),
                        (284, V::Short(vec![1])),
                        (296, V::Short(vec![if m.sx > 0.0 { 3 } else { 2 }])),
                        (305, V::Ascii(b"Micrograph Editor".to_vec())),
                        (339, V::Short(vec![if m.dtype == DType::F32 { 3 } else { 1 }])),
                    ];
                    if big {
                        e.push((273, V::Long8(offs)));
                        e.push((279, V::Long8(cnts)));
                    } else {
                        e.push((273, V::Long(offs.iter().map(|&x| x as u32).collect())));
                        e.push((279, V::Long(cnts.iter().map(|&x| x as u32).collect())));
                    }
                    if done == 0 {
                        e.push((270, V::Ascii(xml.as_bytes().to_vec())));
                    }
                    let (at, next) = ifd_bytes(&mut w, &mut e)?;
                    if big {
                        pwrite_all(&w.f, &at.to_le_bytes(), prev_next)?;
                    } else {
                        pwrite_all(&w.f, &(at as u32).to_le_bytes(), prev_next)?;
                    }
                    prev_next = next;
                    done += 1;
                    progress(done as f64 / nall as f64);
                }
            }
        }
    }
    w.f.sync_all().ok();
    let size = w.pos;
    drop(w);
    std::fs::rename(&tmp, path)?;
    Ok(size)
}

/// 8-bit RGB TIFF (편집기로 보낼 합성 사진). desc에 배율 기록
pub fn write_rgb(path: &Path, w: usize, h: usize, rgb: &[u8], desc: &str) -> Result<(), Error> {
    let f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?;
    let big = (w * h * 3) as u64 > 3_900_000_000;
    let mut tw = TW { f, big, pos: 0 };
    if big {
        tw.put(&[b'I', b'I', 43, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])?;
    } else {
        tw.put(&[b'I', b'I', 42, 0, 0, 0, 0, 0])?;
    }
    let row = w * 3;
    let rps = ((1usize << 20) / row.max(1)).clamp(1, h);
    let ns = h.div_ceil(rps);
    let at = tw.put(rgb)?;
    let offs: Vec<u64> = (0..ns).map(|s| at + (s * rps * row) as u64).collect();
    let cnts: Vec<u64> = (0..ns).map(|s| (((s + 1) * rps).min(h) - s * rps) as u64 * row as u64).collect();
    let mut e: Vec<(u16, V)> = vec![
        (256, V::Long(vec![w as u32])),
        (257, V::Long(vec![h as u32])),
        (258, V::Short(vec![8, 8, 8])),
        (259, V::Short(vec![1])),
        (262, V::Short(vec![2])),
        (277, V::Short(vec![3])),
        (278, V::Long(vec![rps as u32])),
        (284, V::Short(vec![1])),
        (305, V::Ascii(b"Micrograph Editor".to_vec())),
    ];
    if !desc.is_empty() {
        e.push((270, V::Ascii(desc.as_bytes().to_vec())));
    }
    if big {
        e.push((273, V::Long8(offs)));
        e.push((279, V::Long8(cnts)));
    } else {
        e.push((273, V::Long(offs.iter().map(|&x| x as u32).collect())));
        e.push((279, V::Long(cnts.iter().map(|&x| x as u32).collect())));
    }
    let (ifd, _) = ifd_bytes(&mut tw, &mut e)?;
    let ptr: u64 = if big { 8 } else { 4 };
    if big {
        pwrite_all(&tw.f, &ifd.to_le_bytes(), ptr)?;
    } else {
        pwrite_all(&tw.f, &(ifd as u32).to_le_bytes(), ptr)?;
    }
    Ok(())
}
