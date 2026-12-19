//! 복원: Clearing(초점 밖 흐림 배경 빼기), 탈색(Bleaching) 보정, 흔들림(Drift) 보정

use std::sync::Arc;

use serde_json::{json, Value};

use super::filt::gauss2d;
use super::geom::sample;
use super::{build, derive, out_dtype, pb, pf, ps, pu};
use crate::ana::meta::P;
use crate::ana::{Ana, Ctx, Item};
use crate::Error;

/// 초점 밖 흐림 배경: 살짝 흐린 사진(σ 1 px)을 구조 크기만 한 원판으로 열기(opening)한 뒤 부드럽게 (σ = r/2)
/// 원판보다 작은 구조(초점 맞은 신호)는 빠지고, 그보다 넓게 변하는 흐림만 남음
pub fn clear_bg(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    use super::filt::{circle, rank_k, Rank};
    let s = gauss2d(src, w, h, 1.0);
    let k = circle(r as f64);
    let op = rank_k(&rank_k(&s, w, h, &k, Rank::Min), w, h, &k, Rank::Max);
    gauss2d(&op, w, h, (r as f64 / 2.0).max(0.5))
}

/// Clearing: scale(남길 구조의 지름, µm; 화소 크기를 모르면 px), strength(%)
/// 결과 = 원본 − 강도 × 배경
pub fn clear(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let scale = pf(p, "scale", 1.0).max(0.01);
    let px = if it.meta.sx > 0.0 && !pb(p, "px", false) { scale / it.meta.sx } else { scale };
    let r = (px.ceil() as usize).clamp(1, 500);
    let st = (pf(p, "strength", 100.0) / 100.0).clamp(0.0, 1.0) as f32;
    let keep_bg = pb(p, "bg", false);
    let mut meta = derive(it, "clear", p);
    meta.dtype = out_dtype(p, it.meta.dtype, "same");
    if let Some(hh) = meta.hist.last_mut() {
        hh["radius_px"] = json!(r);
    }
    build(ana, &it.file, meta, ctx, |q| {
        let s = ana.plane(it, q)?;
        let bg = clear_bg(&s, d.x, d.y, r);
        if keep_bg {
            return Ok(bg);
        }
        Ok(s.iter().zip(bg.iter()).map(|(a, b)| (a - st * b).max(0.0)).collect())
    })
}

/// 평균 세기 a·e^(−b·k) + c 맞추기 (b는 격자 탐색 후 황금분할, a·c는 선형 최소제곱)
pub fn fit_exp(y: &[f64]) -> (f64, f64, f64) {
    let n = y.len();
    let k: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let solve_ac = |b: f64| -> (f64, f64, f64) {
        let e: Vec<f64> = k.iter().map(|&t| (-b * t).exp()).collect();
        let (se, see, sy, sey) = (e.iter().sum::<f64>(), e.iter().map(|v| v * v).sum::<f64>(), y.iter().sum::<f64>(), e.iter().zip(y).map(|(a, b)| a * b).sum::<f64>());
        let nn = n as f64;
        let det = see * nn - se * se;
        if det.abs() < 1e-15 {
            return (0.0, sy / nn, f64::MAX);
        }
        let a = (sey * nn - se * sy) / det;
        let c = (see * sy - se * sey) / det;
        let r: f64 = e.iter().zip(y).map(|(ev, yv)| (a * ev + c - yv).powi(2)).sum();
        (a, c, r)
    };
    let mut best = (0.0, 1e-9, f64::MAX);
    for i in 0..400 {
        let b = 10f64.powf(-5.0 + 6.0 * i as f64 / 399.0) / (n as f64).max(1.0) * 10.0;
        let (_, _, r) = solve_ac(b);
        if r < best.2 {
            best = (b, b, r);
        }
    }
    let (mut lo, mut hi) = (best.0 / 1.2, best.0 * 1.2);
    let g = 0.618_033_988_75;
    for _ in 0..80 {
        let m1 = hi - g * (hi - lo);
        let m2 = lo + g * (hi - lo);
        if solve_ac(m1).2 < solve_ac(m2).2 {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    let b = (lo + hi) / 2.0;
    let (a, c, _) = solve_ac(b);
    (a, b, c)
}

/// 탈색 보정: mode = ratio | exp | hist, axis = t | z, bg(ratio의 바닥값)
pub fn bleach(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let axis_z = ps(p, "axis", if d.t > 1 { "t" } else { "z" }) == "z";
    let n = if axis_z { d.z } else { d.t };
    if n < 2 {
        return Err(Error::msg(if axis_z { "Z가 2장 이상이어야 함" } else { "시간(T)이 2장 이상이어야 함" }));
    }
    let mode = ps(p, "mode", "exp").to_string();
    let bgc = pf(p, "bg", 0.0) as f32;
    let key = |q: P| if axis_z { q.z } else { q.t };
    let at = |q: P, k: usize| if axis_z { P { z: k, ..q } } else { P { t: k, ..q } };
    // (m, c, 다른 축)마다 평균 곡선
    let other = if axis_z { d.t } else { d.z };
    let mut gain: std::collections::HashMap<(usize, usize, usize), Vec<f64>> = std::collections::HashMap::new();
    let mut hist_ref: std::collections::HashMap<(usize, usize, usize), Vec<f32>> = std::collections::HashMap::new();
    let mut fits = Vec::new();
    for m in 0..d.m {
        for c in 0..d.c {
            for o in 0..other {
                ctx.check()?;
                let base = if axis_z { P::new(m, o, 0, c) } else { P::new(m, 0, o, c) };
                if mode == "hist" {
                    let r = ana.plane(it, at(base, 0))?;
                    let mut s: Vec<f32> = r.to_vec();
                    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    hist_ref.insert((m, c, o), s);
                    continue;
                }
                let means: Vec<f64> = (0..n).map(|k| ana.plane(it, at(base, k)).map(|v| v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64)).collect::<Result<_, _>>()?;
                let g: Vec<f64> = if mode == "ratio" {
                    let m0 = means[0] - bgc as f64;
                    means.iter().map(|&mk| if mk - bgc as f64 > 1e-9 { m0 / (mk - bgc as f64) } else { 1.0 }).collect()
                } else {
                    let (a, b, cc) = fit_exp(&means);
                    fits.push(json!({"m": m, "c": c, "a": a, "b": b, "c0": cc}));
                    let f0 = a + cc;
                    (0..n).map(|k| { let fk = a * (-b * k as f64).exp() + cc; if fk.abs() > 1e-9 { f0 / fk } else { 1.0 } }).collect()
                };
                gain.insert((m, c, o), g);
            }
        }
    }
    let mut meta = derive(it, "bleach", p);
    meta.dtype = out_dtype(p, it.meta.dtype, "same");
    if let Some(hh) = meta.hist.last_mut() {
        hh["fit"] = json!(fits);
    }
    build(ana, &it.file, meta, ctx, |q| {
        let o = if axis_z { q.t } else { q.z };
        let s = ana.plane(it, q)?;
        let k = key(q);
        if mode == "hist" {
            // 첫 면의 분포에 맞춤 (순위 → 값)
            let r = &hist_ref[&(q.m, q.c, o)];
            let mut idx: Vec<usize> = (0..s.len()).collect();
            idx.sort_by(|&a, &b| s[a].partial_cmp(&s[b]).unwrap_or(std::cmp::Ordering::Equal));
            let mut out = vec![0f32; s.len()];
            let nn = s.len();
            let mut i = 0;
            while i < nn {
                // 같은 값끼리는 같은 결과 (평균 순위)
                let mut j = i;
                while j + 1 < nn && s[idx[j + 1]] == s[idx[i]] {
                    j += 1;
                }
                let rank = (i + j) as f64 / 2.0 / (nn - 1).max(1) as f64;
                let pos = rank * (r.len() - 1) as f64;
                let lo = pos.floor() as usize;
                let hi = (lo + 1).min(r.len() - 1);
                let v = r[lo] + (r[hi] - r[lo]) * (pos - lo as f64) as f32;
                for &q2 in &idx[i..=j] {
                    out[q2] = v;
                }
                i = j + 1;
            }
            return Ok(out);
        }
        let g = gain[&(q.m, q.c, o)][k] as f32;
        Ok(s.iter().map(|&v| (v - bgc) * g + bgc).collect())
    })
}

/// 흔들림 보정 (2D 이동): axis = t | z, ref = first | prev, chan(기준 채널, 없으면 합), crop(공통 영역만), interp
pub fn drift(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let axis_z = ps(p, "axis", if d.t > 1 { "t" } else { "z" }) == "z";
    let n = if axis_z { d.z } else { d.t };
    if n < 2 {
        return Err(Error::msg(if axis_z { "Z가 2장 이상이어야 함" } else { "시간(T)이 2장 이상이어야 함" }));
    }
    let prev = ps(p, "ref", "first") == "prev";
    let chan: Option<usize> = p.get("chan").and_then(|v| v.as_u64()).map(|v| v as usize).filter(|&c| c < d.c);
    let crop = pb(p, "crop", false);
    let up = pu(p, "up", 20).clamp(1, 100);
    let mode = match ps(p, "interp", "bilinear") {
        "nearest" => 0u8,
        "bicubic" => 2,
        _ => 1,
    };
    // 이동량 (m, 다른 축)마다
    let other = if axis_z { d.t } else { d.z };
    let mut shifts: std::collections::HashMap<(usize, usize), Vec<(f64, f64)>> = std::collections::HashMap::new();
    let total = d.m * other * n;
    let mut done = 0usize;
    for m in 0..d.m {
        for o in 0..other {
            let img = |k: usize| -> Result<Vec<f32>, Error> {
                let mut acc = vec![0f32; d.plane()];
                for c in 0..d.c {
                    if chan.is_some_and(|cc| cc != c) {
                        continue;
                    }
                    let q = if axis_z { P::new(m, o, k, c) } else { P::new(m, k, o, c) };
                    acc.iter_mut().zip(ana.plane(it, q)?.iter()).for_each(|(a, b)| *a += b);
                }
                Ok(acc)
            };
            let mut sh = vec![(0f64, 0f64); n];
            let first = img(0)?;
            let mut last = first.clone();
            for k in 1..n {
                ctx.check()?;
                let cur = img(k)?;
                let refi = if prev { &last } else { &first };
                // ref를 cur로 옮기는 양 → cur를 그만큼 되돌림
                let (dx, dy, _) = super::fft::phase_corr(&cur, refi, d.x, d.y, up);
                sh[k] = if prev { (sh[k - 1].0 + dx, sh[k - 1].1 + dy) } else { (dx, dy) };
                if prev {
                    last = cur;
                }
                done += 1;
                (ctx.progress)(0.5 * done as f64 / total as f64);
            }
            shifts.insert((m, o), sh);
        }
    }
    // 공통 영역 (crop일 때)
    let (mut x0, mut y0, mut x1, mut y1) = (0f64, 0f64, d.x as f64, d.y as f64);
    if crop {
        for sh in shifts.values() {
            for &(dx, dy) in sh {
                // 결과 x는 원래 x + dx에서 가져오므로 [−dx, W − dx)가 유효
                x0 = x0.max(-dx);
                y0 = y0.max(-dy);
                x1 = x1.min(d.x as f64 - dx);
                y1 = y1.min(d.y as f64 - dy);
            }
        }
    }
    let (cx0, cy0) = (x0.ceil() as usize, y0.ceil() as usize);
    let (cw, chh) = (((x1.floor() as isize - cx0 as isize).max(1)) as usize, ((y1.floor() as isize - cy0 as isize).max(1)) as usize);
    let mut meta = derive(it, "drift", p);
    meta.dtype = out_dtype(p, it.meta.dtype, "same");
    if crop {
        meta.dims.x = cw;
        meta.dims.y = chh;
    }
    if let Some(hh) = meta.hist.last_mut() {
        let mut v: Vec<_> = shifts.iter().map(|(k, s)| json!({"m": k.0, "o": k.1, "shift": s})).collect();
        v.truncate(8);
        hh["shifts"] = json!(v);
    }
    let (ow, oh) = (meta.dims.x, meta.dims.y);
    build(ana, &it.file, meta, ctx, |q| {
        let o = if axis_z { q.t } else { q.z };
        let k = if axis_z { q.z } else { q.t };
        let (dx, dy) = shifts[&(q.m, o)][k];
        let s = ana.plane(it, q)?;
        let (ox, oy) = if crop { (cx0 as f64, cy0 as f64) } else { (0.0, 0.0) };
        let mut out = vec![0f32; ow * oh];
        for y in 0..oh {
            for x in 0..ow {
                // 결과 (x, y) ← 원래 (x + dx, y + dy)
                out[y * ow + x] = sample(&s, d.x, d.y, x as f64 + ox + dx, y as f64 + oy + dy, mode, 0.0);
            }
        }
        Ok(out)
    })
}
