//! 저장: 출력 영상을 위에서부터 줄 묶음으로 계산해 바로 파일에 씀 (아주 큰 출력도 메모리에 다 올리지 않음)
//! - 사진 화소는 원본에서 바로 계산 (16-bit 사진은 TIFF로 저장할 때 16-bit 그대로)
//! - 스케일바·글씨·도형·테두리는 프로그램(화면 쪽)이 그린 조각(RGBA)을 받아 그대로 합성
//!   → 일반 사진과 대용량 사진의 스케일바·글씨가 같은 코드로 그려짐

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;

use crate::px::{Adj, Block, Depth, Disp, Px};
use crate::render::{render, Geom};
use crate::source::Source;
use crate::Error;

#[derive(Deserialize, Debug, Clone)]
pub struct PatchMeta {
    pub x: i64,
    pub y: i64,
    pub w: usize,
    pub h: usize,
    /// 함께 보낸 바이트 묶음에서 이 조각이 시작하는 위치
    pub off: usize,
}

#[derive(Deserialize, Debug, Clone)]
pub struct ExportOpts {
    pub path: String,
    /// "tiff" | "png" | "jpeg"
    pub fmt: String,
    pub dpi: f64,
    #[serde(default = "q95")]
    pub jpg_q: f64,
    /// 출력 1 px의 실제 크기 (nm). TIFF 설명에 기록 (다시 열면 자동 보정)
    #[serde(default)]
    pub q_out: Option<f64>,
    #[serde(default)]
    pub b: f32,
    #[serde(default)]
    pub c: f32,
    pub geom: Geom,
    #[serde(default)]
    pub patches: Vec<PatchMeta>,
}

fn q95() -> f64 {
    0.95
}

pub struct Patch<'a> {
    pub m: PatchMeta,
    pub rgba: &'a [u8],
}

fn colored(p: &[Patch]) -> bool {
    p.iter().any(|p| p.rgba.chunks_exact(4).any(|c| c[3] > 0 && (c[0] != c[1] || c[1] != c[2])))
}

/// 조각을 줄 묶음(출력 y0부터 rows줄)에 합성. base: 원래 깊이, bands 1 또는 3
fn composite<T: Px>(base: &mut Block<T>, y0: usize, patches: &[Patch]) {
    let bands = base.bands;
    let k = T::MAX / 255.0;
    for p in patches {
        let (px, py) = (p.m.x, p.m.y);
        let ys = (py.max(y0 as i64)) as usize;
        let ye = ((py + p.m.h as i64).min((y0 + base.h) as i64)).max(0) as usize;
        if ye <= ys {
            continue;
        }
        let xs = px.max(0) as usize;
        let xe = ((px + p.m.w as i64).min(base.w as i64)).max(0) as usize;
        if xe <= xs {
            continue;
        }
        for y in ys..ye {
            let prow = (y as i64 - py) as usize;
            let brow = y - y0;
            for x in xs..xe {
                let pc = (prow * p.m.w + (x as i64 - px) as usize) * 4;
                let a = p.rgba[pc + 3] as f32;
                if a == 0.0 {
                    continue;
                }
                let al = a / 255.0;
                let bi = (brow * base.w + x) * bands;
                for b in 0..bands {
                    let c = p.rgba[pc + b.min(2)] as f32 * k;
                    let v = base.data[bi + b].f();
                    base.data[bi + b] = T::from_f(c * al + v * (1.0 - al));
                }
            }
        }
    }
}

fn gray_to_rgb<T: Px>(b: &Block<T>) -> Block<T> {
    let mut o = Block::<T>::new(b.w, b.h, 3);
    for (i, v) in b.data.iter().enumerate() {
        o.data[i * 3] = *v;
        o.data[i * 3 + 1] = *v;
        o.data[i * 3 + 2] = *v;
    }
    o
}

// ---------------------------------------------------------------- TIFF (직접 씀: 줄 묶음 = strip)
struct TiffOut {
    f: BufWriter<File>,
    w: usize,
    h: usize,
    bands: usize,
    bits: u16,
    rps: usize,
    offsets: Vec<u64>,
    counts: Vec<u64>,
    pos: u64,
    big: bool,
    desc: String,
    dpi: f64,
}

impl TiffOut {
    fn new(path: &Path, w: usize, h: usize, bands: usize, bits: u16, rps: usize, desc: String, dpi: f64) -> Result<Self, Error> {
        let total = w as u64 * h as u64 * bands as u64 * (bits as u64 / 8);
        let big = total > 3_900_000_000;
        let mut f = BufWriter::with_capacity(8 << 20, File::create(path)?);
        if big {
            f.write_all(&[b'I', b'I', 43, 0, 8, 0, 0, 0])?;
            f.write_all(&0u64.to_le_bytes())?;
        } else {
            f.write_all(&[b'I', b'I', 42, 0])?;
            f.write_all(&0u32.to_le_bytes())?;
        }
        let pos = if big { 16 } else { 8 };
        Ok(TiffOut { f, w, h, bands, bits, rps, offsets: Vec::new(), counts: Vec::new(), pos, big, desc, dpi })
    }
    fn strip(&mut self, data: &[u8]) -> Result<(), Error> {
        self.f.write_all(data)?;
        self.offsets.push(self.pos);
        self.counts.push(data.len() as u64);
        self.pos += data.len() as u64;
        Ok(())
    }
    fn finish(mut self) -> Result<(), Error> {
        // 값이 길어 따로 저장하는 태그 자료를 먼저 씀
        if self.pos % 2 == 1 {
            self.f.write_all(&[0])?;
            self.pos += 1;
        }
        let mut extra: Vec<u8> = Vec::new();
        let base = self.pos;
        let put = |bytes: &[u8], extra: &mut Vec<u8>| -> u64 {
            let o = base + extra.len() as u64;
            extra.extend_from_slice(bytes);
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
            o
        };
        let n = self.offsets.len();
        let (offs_bytes, cnt_bytes): (Vec<u8>, Vec<u8>) = if self.big {
            (self.offsets.iter().flat_map(|v| v.to_le_bytes()).collect(), self.counts.iter().flat_map(|v| v.to_le_bytes()).collect())
        } else {
            (self.offsets.iter().flat_map(|v| (*v as u32).to_le_bytes()).collect(), self.counts.iter().flat_map(|v| (*v as u32).to_le_bytes()).collect())
        };
        let inl = if self.big { 8 } else { 4 };
        let offs_at = if offs_bytes.len() > inl { Some(put(&offs_bytes, &mut extra)) } else { None };
        let cnt_at = if cnt_bytes.len() > inl { Some(put(&cnt_bytes, &mut extra)) } else { None };
        let bps: Vec<u8> = (0..self.bands).flat_map(|_| self.bits.to_le_bytes()).collect();
        let bps_at = if bps.len() > inl { Some(put(&bps, &mut extra)) } else { None };
        let dpi = (self.dpi.max(1.0) * 10000.0).round() as u32;
        let mut rat = Vec::new();
        rat.extend_from_slice(&dpi.to_le_bytes());
        rat.extend_from_slice(&10000u32.to_le_bytes());
        let xres_at = put(&rat, &mut extra);
        let yres_at = put(&rat, &mut extra);
        let mut desc = self.desc.clone().into_bytes();
        desc.push(0);
        let desc_at = if desc.len() > inl { Some(put(&desc, &mut extra)) } else { None };
        let mut sw = b"Micrograph Editor".to_vec();
        sw.push(0);
        let sw_at = put(&sw, &mut extra);
        self.f.write_all(&extra)?;
        let ifd_at = self.pos + extra.len() as u64;
        // (태그, 형식, 개수, 값 또는 위치)
        enum V {
            Inline(Vec<u8>),
            At(u64),
        }
        let le16 = |v: u16| V::Inline(v.to_le_bytes().to_vec());
        let le32 = |v: u32| V::Inline(v.to_le_bytes().to_vec());
        let strip_type: u16 = if self.big { 16 } else { 4 };
        let mut tags: Vec<(u16, u16, u64, V)> = vec![
            (256, 4, 1, le32(self.w as u32)),
            (257, 4, 1, le32(self.h as u32)),
            (258, 3, self.bands as u64, match bps_at { Some(o) => V::At(o), None => V::Inline(bps.clone()) }),
            (259, 3, 1, le16(1)),
            (262, 3, 1, le16(if self.bands == 3 { 2 } else { 1 })),
        ];
        if !self.desc.is_empty() {
            tags.push((270, 2, desc.len() as u64, match desc_at { Some(o) => V::At(o), None => V::Inline(desc.clone()) }));
        }
        tags.push((273, strip_type, n as u64, match offs_at { Some(o) => V::At(o), None => V::Inline(offs_bytes.clone()) }));
        tags.push((277, 3, 1, le16(self.bands as u16)));
        tags.push((278, 4, 1, le32(self.rps as u32)));
        tags.push((279, strip_type, n as u64, match cnt_at { Some(o) => V::At(o), None => V::Inline(cnt_bytes.clone()) }));
        tags.push((282, 5, 1, V::At(xres_at)));
        tags.push((283, 5, 1, V::At(yres_at)));
        tags.push((284, 3, 1, le16(1)));
        tags.push((296, 3, 1, le16(2)));
        tags.push((305, 2, sw.len() as u64, V::At(sw_at)));
        let mut ifd: Vec<u8> = Vec::new();
        if self.big {
            ifd.extend_from_slice(&(tags.len() as u64).to_le_bytes());
        } else {
            ifd.extend_from_slice(&(tags.len() as u16).to_le_bytes());
        }
        for (tag, typ, cnt, v) in tags {
            ifd.extend_from_slice(&tag.to_le_bytes());
            ifd.extend_from_slice(&typ.to_le_bytes());
            let mut val = match v {
                V::Inline(b) => b,
                V::At(o) => {
                    if self.big {
                        o.to_le_bytes().to_vec()
                    } else {
                        (o as u32).to_le_bytes().to_vec()
                    }
                }
            };
            val.resize(inl, 0);
            if self.big {
                ifd.extend_from_slice(&cnt.to_le_bytes());
            } else {
                ifd.extend_from_slice(&(cnt as u32).to_le_bytes());
            }
            ifd.extend_from_slice(&val);
        }
        if self.big {
            ifd.extend_from_slice(&0u64.to_le_bytes());
        } else {
            ifd.extend_from_slice(&0u32.to_le_bytes());
        }
        self.f.write_all(&ifd)?;
        self.f.flush()?;
        let mut f = self.f.into_inner().map_err(|e| Error::msg(e.to_string()))?;
        if self.big {
            f.seek(SeekFrom::Start(8))?;
            f.write_all(&ifd_at.to_le_bytes())?;
        } else {
            f.seek(SeekFrom::Start(4))?;
            f.write_all(&(ifd_at as u32).to_le_bytes())?;
        }
        f.flush()?;
        Ok(())
    }
}

enum Out {
    Tiff(TiffOut),
    Png(png::StreamWriter<'static, BufWriter<File>>),
    Jpeg { buf: Vec<u8> },
}

/// 저장 실행. progress(0~1). 반환: 저장한 (가로, 세로, 띠, 비트)
pub fn export(src: &Source, o: &ExportOpts, patches: &[Patch], progress: &(dyn Fn(f64) + Sync), cancel: &AtomicBool) -> Result<(usize, usize, usize, u32), Error> {
    match src.depth {
        Depth::U8 => export_t::<u8>(src, o, patches, progress, cancel),
        Depth::U16 => export_t::<u16>(src, o, patches, progress, cancel),
    }
}

fn export_t<T: Px>(src: &Source, o: &ExportOpts, patches: &[Patch], progress: &(dyn Fn(f64) + Sync), cancel: &AtomicBool) -> Result<(usize, usize, usize, u32), Error> {
    let g = &o.geom;
    let (w, h) = (g.ow.round() as usize, g.oh.round() as usize);
    if w == 0 || h == 0 {
        return Err(Error::msg("출력 크기가 0"));
    }
    let fmt = o.fmt.as_str();
    if fmt == "jpeg" && (w > 65_500 || h > 65_500) {
        return Err(Error::msg("JPEG는 가로·세로 65,500 px까지만 저장할 수 있음 (PNG나 TIFF로 저장해 주세요)"));
    }
    if fmt == "jpeg" && (w as u64 * h as u64 * 3) > (2u64 << 30) {
        return Err(Error::msg("JPEG로 저장하기에 너무 큼 (2 GB 넘음): PNG나 TIFF로 저장해 주세요"));
    }
    let (lo, hi) = *src.lohi.read().unwrap();
    // 16-bit는 TIFF일 때만 16-bit 그대로, 나머지는 화면과 같은 8-bit
    let keep16 = src.depth == Depth::U16 && fmt == "tiff";
    let out_bands = if src.bands == 1 && colored(patches) { 3 } else { src.bands };
    let bits: u32 = if keep16 { 16 } else { 8 };
    let disp = Disp::new(src.depth, lo, hi);
    let adj_native = Adj::new(o.b, o.c, src.depth, lo, hi);
    let adj8 = Adj::new(o.b, o.c, Depth::U8, 0.0, 255.0);
    let row_bytes = w * out_bands * (bits as usize / 8);
    let rps = ((64usize << 20) / row_bytes.max(1)).clamp(8, 1024);
    let path = Path::new(&o.path);
    let mut out = match fmt {
        "tiff" => {
            let desc = match o.q_out {
                Some(q) if q > 0.0 => format!("Micrograph Editor\nPixelSize = {:.6} nm\nMPP = {:.8}", q, q / 1000.0),
                _ => String::new(),
            };
            Out::Tiff(TiffOut::new(path, w, h, out_bands, bits as u16, rps, desc, o.dpi)?)
        }
        "png" => {
            let file = BufWriter::with_capacity(8 << 20, File::create(path)?);
            let mut enc = png::Encoder::new(file, w as u32, h as u32);
            enc.set_color(if out_bands == 3 { png::ColorType::Rgb } else { png::ColorType::Grayscale });
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let ppm = (o.dpi.max(1.0) / 0.0254).round() as u32;
            enc.set_pixel_dims(Some(png::PixelDimensions { xppu: ppm, yppu: ppm, unit: png::Unit::Meter }));
            let wr = enc.write_header().map_err(|e| Error::msg(e.to_string()))?;
            Out::Png(wr.into_stream_writer().map_err(|e| Error::msg(e.to_string()))?)
        }
        "jpeg" => Out::Jpeg { buf: Vec::with_capacity(w * h * out_bands) },
        _ => return Err(Error::msg("알 수 없는 저장 형식")),
    };
    let mut y = 0;
    while y < h {
        if cancel.load(Ordering::Relaxed) {
            drop(out);
            let _ = std::fs::remove_file(path);
            return Err(Error::msg("취소됨"));
        }
        let n = rps.min(h - y);
        let mut blk = render::<T>(src, g, 1.0, 0, y, w, n)?;
        let mut bytes: Vec<u8> = Vec::with_capacity(row_bytes * n);
        if keep16 {
            if adj_native.on {
                for v in blk.data.iter_mut() {
                    *v = adj_native.apply(*v);
                }
            }
            let mut b3 = if out_bands == 3 && blk.bands == 1 { gray_to_rgb(&blk) } else { blk };
            composite(&mut b3, y, patches);
            for v in &b3.data {
                v.write_le(&mut bytes);
            }
        } else {
            // 8-bit: 화면 표시와 같게 바꾼 뒤 밝기·대비
            let mut b8 = Block::<u8>::new(blk.w, blk.h, blk.bands);
            for (d, s) in b8.data.iter_mut().zip(blk.data.iter()) {
                *d = adj8.apply(disp.map(s.f()));
            }
            drop(blk);
            let mut b3 = if out_bands == 3 && b8.bands == 1 { gray_to_rgb(&b8) } else { b8 };
            composite(&mut b3, y, patches);
            bytes = b3.data;
        }
        match &mut out {
            Out::Tiff(t) => t.strip(&bytes)?,
            Out::Png(p) => p.write_all(&bytes)?,
            Out::Jpeg { buf } => buf.extend_from_slice(&bytes),
        }
        y += n;
        progress(y as f64 / h as f64);
    }
    match out {
        Out::Tiff(t) => t.finish()?,
        Out::Png(p) => p.finish().map_err(|e| Error::msg(e.to_string()))?,
        Out::Jpeg { buf } => {
            let q = (o.jpg_q * 100.0).round().clamp(1.0, 100.0) as u8;
            let mut enc = jpeg_encoder::Encoder::new_file(path, q).map_err(|e| Error::msg(e.to_string()))?;
            let dpi = o.dpi.round().clamp(1.0, 65535.0) as u16;
            enc.set_density(jpeg_encoder::Density::Inch { x: dpi, y: dpi });
            enc.encode(&buf, w as u16, h as u16, if out_bands == 3 { jpeg_encoder::ColorType::Rgb } else { jpeg_encoder::ColorType::Luma })
                .map_err(|e| Error::msg(e.to_string()))?;
        }
    }
    Ok((w, h, out_bands, bits))
}
