//! 내보내는 그림에 윤곽 넣기 (ROI 색 그대로 · 분석 객체)

use serde_json::{json, Value};

use super::ops::{pf, ps};
use super::{seg, Ana, Ctx, Item};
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
