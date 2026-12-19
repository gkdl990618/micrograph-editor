//! 내보내는 그림에 윤곽 넣기 (ROI 색 그대로 · 분석 객체) · 채널 나란히 붙인 그림(montage)

use std::path::PathBuf;

use serde_json::{json, Value};

use super::meta::P;
use super::ops::{pf, ps, pu};
use super::{otif, seg, view, Ana, Ctx, Item};
use crate::Error;

fn hexcol(s: &str) -> [u8; 3] {
    let s = s.trim_start_matches('#');
    u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6).map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8]).unwrap_or([255, 210, 0])
}

/// ROI 모양 → 윤곽 선들 (점, 닫힌 모양이면 true). 합친 ROI는 조각마다 하나
fn roi_paths(r: &Value) -> Vec<(Vec<(f64, f64)>, bool)> {
    let f = |k: &str| r.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let pts_of = |v: Option<&Value>| -> Vec<(f64, f64)> { v.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|p| { let p = p.as_array()?; Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?)) }).collect()).unwrap_or_default() };
    let pts = pts_of(r.get("pts"));
    match ps(r, "type", "") {
        "rect" => {
            let (x, y, w, h) = (f("x"), f("y"), f("w"), f("h"));
            vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)]
        }
        "ellipse" => {
            let (cx, cy, rx, ry) = (f("x") + f("w") / 2.0, f("y") + f("h") / 2.0, f("w") / 2.0, f("h") / 2.0);
            vec![((0..180).map(|k| { let t = k as f64 / 180.0 * std::f64::consts::TAU; (cx + rx * t.cos(), cy + ry * t.sin()) }).collect(), true)]
        }
        "line" => vec![(pts.into_iter().take(2).collect(), false)],
        "polyline" => vec![(pts, false)],
        "multi" => r.get("parts").and_then(|v| v.as_array()).map(|a| a.iter().map(|p| (pts_of(Some(p)), true)).collect()).unwrap_or_default(),
        _ => vec![(pts, true)],
    }
}

fn stamp(rgb: &mut [u8], w: usize, h: usize, x: f64, y: f64, r: f64, c: [u8; 3]) {
    let (x0, x1) = ((x - r).floor().max(0.0) as i64, (x + r).ceil().min(w as f64 - 1.0) as i64);
    let (y0, y1) = ((y - r).floor().max(0.0) as i64, (y + r).ceil().min(h as f64 - 1.0) as i64);
    for j in y0..=y1 {
        for i in x0..=x1 {
            if (i as f64 + 0.5 - x).powi(2) + (j as f64 + 0.5 - y).powi(2) <= r * r {
                let k = (j as usize * w + i as usize) * 3;
                rgb[k..k + 3].copy_from_slice(&c);
            }
        }
    }
}

/// a.rois(ROI 윤곽) · a.seg(분석 객체 윤곽)을 그림 rgb(w·h, 사진 화소 × s)에 그림
pub fn draw(ana: &Ana, it: &Item, a: &Value, z: usize, rgb: &mut [u8], w: usize, h: usize, s: f64, ctx: &Ctx) -> Result<(), Error> {
    let d = it.meta.dims;
    let lw = pf(a, "lw", ((w.max(h) as f64) / 700.0).clamp(1.0, 12.0));
    if let Some(sg) = a.get("seg").filter(|v| v.is_object()) {
        // 띠마다 겹쳐 그리기 그림을 받아 윤곽만 (위·아래 한 줄씩 겹쳐서 띠 경계도 맞게)
        let band = 1024usize;
        let mut y = 0usize;
        let thick = (lw / 2.0).round().max(0.0) as i64;
        while y < h {
            let bh = band.min(h - y);
            let (ry0, rh) = ((y as f64 - 1.0) / s, (bh as f64 + 2.0) / s);
            let args = json!({"p": sg.get("p").cloned().unwrap_or(json!({})), "what": "obj", "rect": [0.0, ry0, d.x as f64, rh], "ow": w, "oh": bh + 2, "fill": 0.0, "line": true, "by": ps(sg, "by", "obj"), "z": z, "par": true});
            let ov = seg::render(ana, it, &args, ctx)?;
            for j in 0..bh {
                for i in 0..w {
                    let k = ((j + 1) * w + i) * 4;
                    if ov[k + 3] > 200 {
                        let c = [ov[k], ov[k + 1], ov[k + 2]];
                        for dy in -thick..=thick {
                            for dx in -thick..=thick {
                                let (yy, xx) = ((y + j) as i64 + dy, i as i64 + dx);
                                if yy >= 0 && xx >= 0 && (yy as usize) < h && (xx as usize) < w {
                                    let q = (yy as usize * w + xx as usize) * 3;
                                    rgb[q..q + 3].copy_from_slice(&c);
                                }
                            }
                        }
                    }
                }
            }
            y += bh;
        }
    }
    if let Some(rs) = a.get("rois").and_then(|v| v.as_array()) {
        for (r, (p, closed)) in rs.iter().flat_map(|r| roi_paths(r).into_iter().map(move |q| (r, q))) {
            if p.len() < 2 {
                continue;
            }
            let c = hexcol(r.get("col").and_then(|v| v.as_str()).unwrap_or(""));
            let n = p.len();
            let segs = if closed { n } else { n - 1 };
            for k in 0..segs {
                let ((x0, y0), (x1, y1)) = (p[k], p[(k + 1) % n]);
                let (x0, y0, x1, y1) = (x0 * s, y0 * s, x1 * s, y1 * s);
                let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                let m = (len * 2.0).ceil().max(1.0) as usize;
                for q in 0..=m {
                    let t = q as f64 / m as f64;
                    stamp(rgb, w, h, x0 + t * (x1 - x0), y0 + t * (y1 - y0), lw / 2.0, c);
                }
            }
        }
    }
    Ok(())
}

/// 채널 나란히 붙인 그림: a.cells = [{name, ch}], cols(0=자동), gap(px), scale(1·2·4), bg, path(없으면 임시 파일)
pub fn montage(ana: &Ana, it: &Item, a: &Value, base: P, ctx: &Ctx, tmp: &dyn Fn(&str) -> PathBuf) -> Result<(PathBuf, usize, usize), Error> {
    let d = it.meta.dims;
    let cells: Vec<Value> = a.get("cells").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if cells.is_empty() {
        return Err(Error::msg("붙일 채널이 없음"));
    }
    let sc = pu(a, "scale", 1).clamp(1, 16);
    let (cw, ch) = (d.x.div_ceil(sc), d.y.div_ceil(sc));
    let n = cells.len();
    let mut cols = pu(a, "cols", 0);
    if cols == 0 {
        cols = if n <= 3 { n } else if n == 4 { 2 } else { (n as f64).sqrt().ceil() as usize };
    }
    let cols = cols.clamp(1, n);
    let rows = n.div_ceil(cols);
    let gap = pu(a, "gap", 8).min(2000) / sc.max(1);
    let (w, h) = (cols * cw + (cols - 1) * gap, rows * ch + (rows - 1) * gap);
    if (w as u64) * (h as u64) > 1_500_000_000 {
        return Err(Error::msg("그림이 너무 큼 — 크기를 1/2·1/4로 줄이세요"));
    }
    let bg: Vec<u8> = a.get("bg").and_then(|v| v.as_array()).map(|v| v.iter().map(|x| x.as_u64().unwrap_or(255) as u8).collect()).unwrap_or(vec![255, 255, 255]);
    let mut out = vec![0u8; w * h * 3];
    for px in out.chunks_mut(3) {
        px.copy_from_slice(&[bg[0], bg.get(1).copied().unwrap_or(bg[0]), bg.get(2).copied().unwrap_or(bg[0])]);
    }
    for (k, cell) in cells.iter().enumerate() {
        ctx.check()?;
        let disp = view::parse_disp(cell.get("ch").unwrap_or(&json!([])), d.c);
        let mut rgb = vec![0u8; cw * ch * 3];
        let band = 1024usize;
        let mut y = 0usize;
        while y < ch {
            let bh = band.min(ch - y);
            let px = view::render(ana, it, base, &disp, [0.0, (y * sc) as f64, d.x as f64, (bh * sc) as f64], cw, bh, false, [0, 0, 0])?;
            for i in 0..cw * bh {
                rgb[(y * cw + i) * 3..(y * cw + i) * 3 + 3].copy_from_slice(&px[i * 4..i * 4 + 3]);
            }
            y += bh;
        }
        draw(ana, it, a, base.z, &mut rgb, cw, ch, 1.0 / sc as f64, ctx)?;
        let (ox, oy) = ((k % cols) * (cw + gap), (k / cols) * (ch + gap));
        for j in 0..ch {
            let s0 = j * cw * 3;
            let t0 = ((oy + j) * w + ox) * 3;
            out[t0..t0 + cw * 3].copy_from_slice(&rgb[s0..s0 + cw * 3]);
        }
        (ctx.progress)((k + 1) as f64 / n as f64);
    }
    let q = it.meta.sx * 1000.0 * sc as f64;
    let desc = if q > 0.0 { format!("Micrograph Editor\nPixelSize = {:.6} nm\nMPP = {:.8}", q, q / 1000.0) } else { String::new() };
    let path = match a.get("path").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        Some(p) => PathBuf::from(p),
        None => tmp(ps(a, "name", "montage")),
    };
    otif::write_rgb(&path, w, h, &out, &desc)?;
    Ok((path, w, h))
}
