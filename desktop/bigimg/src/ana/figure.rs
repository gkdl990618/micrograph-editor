//! 그림 내보내기: 보이는 색·밝기 범위 그대로 채널을 합친 8-bit RGB 그림을 원본 크기로 만들어
//! TIFF·PNG·JPEG 파일(또는 ZIP 하나)로 저장. 그림 편집으로 보낼 때는 임시 폴더의 TIFF로 만듦

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rayon::prelude::*;
use serde_json::{json, Value};

use super::meta::P;
use super::ops::{pf, ps, pu};
use super::view::ChDisp;
use super::{marks, otif, view, Ana, Ctx, Item};
use crate::Error;

/// 채널 합성 (원본 크기, 화면의 합성과 같은 식). 가로·세로 크기 제한 없음
pub fn compose(ana: &Ana, it: &Item, base: P, disp: &[ChDisp], ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let d = it.meta.dims;
    // 파일에서 줄 단위로 바로 읽을 수 없는 형식이거나 면이 작으면 면을 한 번에 읽어 둠
    let whole = d.plane() <= 64 << 20 || !it.src.fast_rect();
    let mut chs: Vec<(ChDisp, P, Option<Arc<Vec<f32>>>)> = Vec::new();
    for (c, cd) in disp.iter().enumerate().take(d.c) {
        if cd.on {
            let p = P { c, ..base };
            chs.push((cd.clone(), p, if whole { Some(ana.plane(it, p)?) } else { None }));
        }
        ctx.check()?;
    }
    let mut rgb = vec![0u8; d.plane() * 3];
    let rows = ((8usize << 20) / (d.x * 12).max(1)).clamp(1, 256);
    let done = std::sync::atomic::AtomicUsize::new(0);
    rgb.par_chunks_mut(rows * d.x * 3).enumerate().try_for_each(|(b, out)| -> Result<(), Error> {
        ctx.check()?;
        let y0 = b * rows;
        let h = out.len() / (d.x * 3);
        let mut acc = vec![0f32; d.x * h * 3];
        let mut buf = Vec::new();
        for (cd, p, full) in &chs {
            let v: &[f32] = match full {
                Some(f) => &f[y0 * d.x..(y0 + h) * d.x],
                None => {
                    buf.resize(d.x * h, 0f32);
                    it.src.read_rect(*p, 0, y0, d.x, h, &mut buf)?;
                    &buf
                }
            };
            let inv = 1.0 / (cd.hi - cd.lo);
            let lin = (cd.g - 1.0).abs() < 1e-4;
            for (a, &x) in acc.chunks_exact_mut(3).zip(v) {
                let mut n = ((x - cd.lo) * inv).clamp(0.0, 1.0);
                if !lin {
                    n = n.powf(cd.g);
                }
                a[0] += n * cd.c[0];
                a[1] += n * cd.c[1];
                a[2] += n * cd.c[2];
            }
        }
        for (o, &a) in out.iter_mut().zip(&acc) {
            *o = (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        let n = done.fetch_add(h, std::sync::atomic::Ordering::Relaxed) + h;
        (ctx.progress)(n as f64 / d.y as f64);
        Ok(())
    })?;
    Ok(rgb)
}

/// 파일 이름에 못 쓰는 글자를 바꿈
fn clean(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let t = t.trim().trim_end_matches('.').trim().chars().take(150).collect::<String>();
    if t.is_empty() {
        "image".into()
    } else {
        t
    }
}

fn png_err(e: png::EncodingError) -> Error {
    Error::msg(format!("PNG를 쓸 수 없음: {}", e))
}

fn write_img(path: &Path, fmt: &str, w: usize, h: usize, rgb: &[u8], sx: f64, q: f64) -> Result<(), Error> {
    match fmt {
        "png" => {
            let mut enc = png::Encoder::new(BufWriter::with_capacity(4 << 20, File::create(path)?), w as u32, h as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::Fast);
            let mut wr = enc.write_header().map_err(png_err)?;
            let mut s = wr.stream_writer().map_err(png_err)?;
            for c in rgb.chunks(1 << 20) {
                s.write_all(c)?;
            }
            s.finish().map_err(png_err)?;
        }
        "jpeg" => {
            if w > 65_500 || h > 65_500 {
                return Err(Error::msg("JPEG는 가로·세로 65,500 px까지만 저장할 수 있음 (PNG나 TIFF로 저장해 주세요)"));
            }
            let enc = jpeg_encoder::Encoder::new_file(path, q.round().clamp(1.0, 100.0) as u8).map_err(|e| Error::msg(e.to_string()))?;
            enc.encode(rgb, w as u16, h as u16, jpeg_encoder::ColorType::Rgb).map_err(|e| Error::msg(e.to_string()))?;
        }
        _ => {
            let nm = sx * 1000.0;
            let desc = if nm > 0.0 { format!("Micrograph Editor\nPixelSize = {:.6} nm\nMPP = {:.8}", nm, nm / 1000.0) } else { String::new() };
            otif::write_rgb(path, w, h, rgb, &desc)?;
        }
    }
    Ok(())
}

/// 여러 그림을 한 번에: a.jobs = [{id, z, t, m, ch, name, rois?, seg?}], a.fmt = tiff|png|jpeg,
/// a.dest = temp(그림 편집으로 보낼 임시 파일) | dir(폴더 path에 저장) | file(그림 하나를 path에) | zip(ZIP path 하나로)
pub fn images(ana: &Ana, a: &Value, tmp: &Path, ctx: &Ctx) -> Result<Value, Error> {
    let jobs: Vec<Value> = a.get("jobs").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if jobs.is_empty() {
        return Err(Error::msg("내보낼 그림이 없음"));
    }
    let dest = ps(a, "dest", "temp");
    let fmt = if dest == "temp" { "tiff" } else { ps(a, "fmt", "tiff") };
    let ext = match fmt {
        "png" => "png",
        "jpeg" => "jpg",
        "tiff" => "tif",
        _ => return Err(Error::msg("알 수 없는 저장 형식")),
    };
    let out = PathBuf::from(ps(a, "path", ""));
    let q = pf(a, "q", 95.0);
    if dest != "temp" && out.as_os_str().is_empty() {
        return Err(Error::msg("저장할 위치가 없음"));
    }
    let dir = match dest {
        "dir" => out.clone(),
        _ => tmp.to_path_buf(),
    };
    std::fs::create_dir_all(&dir)?;
    let part = out.with_extension("zip.part");
    let mut zip = if dest == "zip" { Some(zip::ZipWriter::new(BufWriter::with_capacity(4 << 20, File::create(&part)?))) } else { None };
    let n = jobs.len();
    let mut used: HashSet<String> = HashSet::new();
    let mut files = Vec::new();
    let mut run = || -> Result<(), Error> {
        for (k, j) in jobs.iter().enumerate() {
            ctx.check()?;
            let it = ana.get(pu(j, "id", 0) as u32)?;
            let d = it.meta.dims;
            let bp = P { m: pu(j, "m", 0).min(d.m - 1), t: pu(j, "t", 0).min(d.t - 1), z: pu(j, "z", 0).min(d.z - 1), c: 0 };
            let disp = view::parse_disp(j.get("ch").unwrap_or(&json!([])), d.c);
            let prog = |p: f64| (ctx.progress)((k as f64 + p) / n as f64);
            let c2 = Ctx { cancel: ctx.cancel, progress: &prog };
            let mut rgb = compose(ana, &it, bp, &disp, &c2)?;
            marks::draw(ana, &it, j, bp.z, &mut rgb, d.x, d.y, 1.0, &c2)?;
            let path = if dest == "file" {
                out.clone()
            } else {
                // 같은 이름은 _2, _3 …. 폴더에 저장할 때는 이미 있는 파일도 덮어쓰지 않음
                let b = clean(ps(j, "name", "image"));
                let mut f = format!("{}.{}", b, ext);
                let mut i = 2;
                while used.contains(&f.to_lowercase()) || (dest == "dir" && dir.join(&f).exists()) {
                    f = format!("{}_{}.{}", b, i, ext);
                    i += 1;
                }
                used.insert(f.to_lowercase());
                dir.join(f)
            };
            write_img(&path, fmt, d.x, d.y, &rgb, it.meta.sx, q)?;
            drop(rgb);
            let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if let Some(z) = zip.as_mut() {
                let m = if fmt == "tiff" { zip::CompressionMethod::Deflated } else { zip::CompressionMethod::Stored };
                let o = zip::write::SimpleFileOptions::default().compression_method(m).large_file(std::fs::metadata(&path)?.len() > 3_900_000_000);
                z.start_file(name.clone(), o).map_err(|e| Error::msg(format!("ZIP을 쓸 수 없음: {}", e)))?;
                std::io::copy(&mut BufReader::with_capacity(4 << 20, File::open(&path)?), z)?;
                let _ = std::fs::remove_file(&path);
            }
            files.push(json!({"path": path.to_string_lossy(), "name": name, "w": d.x, "h": d.y}));
        }
        Ok(())
    };
    let r = run();
    if let Some(z) = zip {
        if let Err(e) = r {
            drop(z);
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        let mut w = z.finish().map_err(|e| Error::msg(format!("ZIP을 쓸 수 없음: {}", e)))?;
        w.flush()?;
        drop(w);
        std::fs::rename(&part, &out)?;
    } else {
        r?;
    }
    let size = if dest == "zip" { std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0) } else { 0 };
    Ok(json!({"files": files, "path": out.to_string_lossy(), "size": size}))
}
