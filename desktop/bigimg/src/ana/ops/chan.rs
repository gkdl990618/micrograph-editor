//! 채널: 고르기·순서 바꾸기, 나누기, 합치기(merge), 계산기, 형식 바꾸기, 염료 분리(선형 분해)

use std::sync::Arc;

use serde_json::{json, Value};

use super::{build, derive, out_dtype, pb, pf, ps, pu, pvec};
use crate::ana::meta::{DType, P};
use crate::ana::{Ana, Ctx, Item};
use crate::Error;

/// 채널 고르기·순서 바꾸기: sel = [채널 번호...]
pub fn pick(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let sel: Vec<usize> = pvec(p, "sel").iter().map(|&c| c as usize).filter(|&c| c < d.c).collect();
    if sel.is_empty() {
        return Err(Error::msg("고른 채널이 없음"));
    }
    let mut meta = derive(it, "chans", p);
    meta.dims.c = sel.len();
    meta.chans = sel.iter().map(|&c| it.meta.chans[c].clone()).collect();
    build(ana, &it.file, meta, ctx, |q| Ok(ana.plane(it, P { c: sel[q.c], ..q })?.to_vec()))
}

/// 채널마다 따로 사본
pub fn split(ana: &Ana, it: &Arc<Item>, ctx: &Ctx) -> Result<Vec<Arc<Item>>, Error> {
    let d = it.meta.dims;
    let mut out = Vec::new();
    for c in 0..d.c {
        let p = json!({"c": c});
        let mut meta = derive(it, "split", &p);
        meta.dims.c = 1;
        meta.chans = vec![it.meta.chans[c].clone()];
        meta.name = format!("{} - {}", it.meta.name, it.meta.chans[c].name);
        out.push(build(ana, &it.file, meta, ctx, |q| Ok(ana.plane(it, P { c, ..q })?.to_vec()))?);
    }
    Ok(out)
}

/// 여러 사진의 채널을 하나로: sel = [[사진 순번, 채널], ...] (없으면 모든 채널). X·Y·Z·T 크기가 같아야 함
pub fn merge(ana: &Ana, its: &[Arc<Item>], p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d0 = its[0].meta.dims;
    let mut sel: Vec<(usize, usize)> = p
        .get("sel")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_array().map(|v| (v.first().and_then(|n| n.as_u64()).unwrap_or(0) as usize, v.get(1).and_then(|n| n.as_u64()).unwrap_or(0) as usize))).collect())
        .unwrap_or_default();
    if sel.is_empty() {
        for (i, it) in its.iter().enumerate() {
            for c in 0..it.meta.dims.c {
                sel.push((i, c));
            }
        }
    }
    let mut dt = its[0].meta.dtype;
    for &(i, c) in &sel {
        let it = its.get(i).ok_or_else(|| Error::msg("합칠 사진 번호가 잘못됨"))?;
        let d = it.meta.dims;
        if d.x != d0.x || d.y != d0.y || d.z != d0.z || d.t != d0.t || d.m != d0.m {
            return Err(Error::msg(format!("크기가 다른 사진은 합칠 수 없음 ({}: {}×{}×Z{}×T{} / 기준 {}×{}×Z{}×T{})", it.meta.name, d.x, d.y, d.z, d.t, d0.x, d0.y, d0.z, d0.t)));
        }
        if c >= d.c {
            return Err(Error::msg("채널 번호가 잘못됨"));
        }
        dt = dt.wider(it.meta.dtype);
    }
    let mut meta = derive(&its[0], "merge", p);
    meta.dims.c = sel.len();
    meta.dtype = dt;
    meta.bits = sel.iter().map(|&(i, _)| its[i].meta.bits).max().unwrap_or(16);
    meta.chans = sel.iter().map(|&(i, c)| its[i].meta.chans[c].clone()).collect();
    if let Some(h) = meta.hist.last_mut() {
        h["inputs"] = json!(its.iter().map(|x| x.meta.name.clone()).collect::<Vec<_>>());
    }
    build(ana, &its[0].file, meta, ctx, |q| {
        let (i, c) = sel[q.c];
        Ok(ana.plane(&its[i], P { c, ..q })?.to_vec())
    })
}

/// 계산기: 두 사진(같은 크기, 두 번째가 채널·Z 하나면 모두에 씀) 또는 사진과 상수
/// op: add sub mul div min max diff avg and or xor | 상수: addk subk mulk divk mink maxk | 하나: abs sqrt sqr log exp invert
pub fn calc(ana: &Ana, its: &[Arc<Item>], p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let a = &its[0];
    let d = a.meta.dims;
    let op = ps(p, "op", "add").to_string();
    let k = pf(p, "k", 0.0) as f32;
    let two = matches!(op.as_str(), "add" | "sub" | "mul" | "div" | "min" | "max" | "diff" | "avg" | "and" | "or" | "xor");
    let b = if two { Some(its.get(1).ok_or_else(|| Error::msg("두 번째 사진을 고르세요"))?.clone()) } else { None };
    if let Some(b) = &b {
        let e = b.meta.dims;
        if e.x != d.x || e.y != d.y || (e.z != d.z && e.z != 1) || (e.c != d.c && e.c != 1) || (e.t != d.t && e.t != 1) {
            return Err(Error::msg("두 사진의 크기가 맞지 않음 (가로·세로가 같고 Z·채널·T는 같거나 하나여야 함)"));
        }
    }
    let def = if matches!(op.as_str(), "div" | "mul" | "divk" | "mulk" | "log" | "exp" | "sqrt" | "sqr") { "f32" } else { "same" };
    let mut meta = derive(a, "calc", p);
    meta.dtype = out_dtype(p, a.meta.dtype, def);
    if let (Some(b), Some(h)) = (&b, meta.hist.last_mut()) {
        h["with"] = json!(b.meta.name);
    }
    let inv_max = a.meta.sat().unwrap_or(1.0);
    let bit = matches!(op.as_str(), "and" | "or" | "xor");
    build(ana, &a.file, meta, ctx, |q| {
        let x = ana.plane(a, q)?;
        let y = match &b {
            Some(b) => {
                let e = b.meta.dims;
                Some(ana.plane(b, P { m: q.m.min(e.m - 1), t: if e.t == 1 { 0 } else { q.t }, z: if e.z == 1 { 0 } else { q.z }, c: if e.c == 1 { 0 } else { q.c } })?)
            }
            None => None,
        };
        let mut o = vec![0f32; x.len()];
        for i in 0..x.len() {
            let u = x[i];
            let v = y.as_ref().map(|y| y[i]).unwrap_or(k);
            o[i] = match op.as_str() {
                "add" | "addk" => u + v,
                "sub" | "subk" => u - v,
                "mul" | "mulk" => u * v,
                "div" | "divk" => {
                    if v == 0.0 {
                        0.0
                    } else {
                        u / v
                    }
                }
                "min" | "mink" => u.min(v),
                "max" | "maxk" => u.max(v),
                "diff" => (u - v).abs(),
                "avg" => (u + v) / 2.0,
                "abs" => u.abs(),
                "sqrt" => u.max(0.0).sqrt(),
                "sqr" => u * u,
                "log" => {
                    if u > 0.0 {
                        u.ln()
                    } else {
                        0.0
                    }
                }
                "exp" => u.exp(),
                "invert" => inv_max - u,
                _ if bit => {
                    let (iu, iv) = (u.max(0.0) as u32, v.max(0.0) as u32);
                    (match op.as_str() {
                        "and" => iu & iv,
                        "or" => iu | iv,
                        _ => iu ^ iv,
                    }) as f32
                }
                _ => u,
            };
        }
        Ok(o)
    })
}

/// 화소 형식 바꾸기: dtype(u8·u16·f32), scale: clip(값 그대로 자름) | stretch(전체 최소~최대를 새 범위로)
pub fn convert(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let dt = DType::parse(ps(p, "dtype", "u16")).ok_or_else(|| Error::msg("형식이 잘못됨"))?;
    let stretch = ps(p, "scale", "clip") == "stretch";
    let mut meta = derive(it, "convert", p);
    meta.dtype = dt;
    meta.bits = (dt.bytes() * 8) as u32;
    // 채널마다 전체 범위 (stretch일 때)
    let mut rng = vec![(0f32, 1f32); d.c];
    if stretch {
        for (c, r) in rng.iter_mut().enumerate() {
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for m in 0..d.m {
                for t in 0..d.t {
                    for z in 0..d.z {
                        ctx.check()?;
                        for &v in ana.plane(it, P::new(m, t, z, c))?.iter() {
                            if v.is_finite() {
                                lo = lo.min(v);
                                hi = hi.max(v);
                            }
                        }
                    }
                }
            }
            *r = (lo, if hi > lo { hi } else { lo + 1.0 });
        }
    }
    let top = if dt == DType::F32 { 1.0 } else { dt.max() };
    build(ana, &it.file, meta, ctx, |q| {
        let s = ana.plane(it, q)?;
        if !stretch {
            return Ok(s.to_vec());
        }
        let (lo, hi) = rng[q.c];
        Ok(s.iter().map(|&v| (v - lo) / (hi - lo) * top).collect())
    })
}

/* ---------- 염료 분리 (선형 분해, 음수 없는 최소제곱) ---------- */

/// 작은 NNLS (Lawson–Hanson). a: m×n (행 우선), b: m → x: n
pub fn nnls(a: &[f64], m: usize, n: usize, b: &[f64]) -> Vec<f64> {
    let mut x = vec![0f64; n];
    let mut passive = vec![false; n];
    let at = |i: usize, j: usize| a[i * n + j];
    let grad = |x: &[f64]| -> Vec<f64> {
        let mut r = vec![0f64; m];
        for i in 0..m {
            let mut s = b[i];
            for j in 0..n {
                s -= at(i, j) * x[j];
            }
            r[i] = s;
        }
        (0..n).map(|j| (0..m).map(|i| at(i, j) * r[i]).sum()).collect()
    };
    let solve_p = |passive: &[bool]| -> Vec<f64> {
        let idx: Vec<usize> = (0..n).filter(|&j| passive[j]).collect();
        let k = idx.len();
        let mut z = vec![0f64; n];
        if k == 0 {
            return z;
        }
        // 정규방정식 (k ≤ 8)
        let mut g = vec![0f64; k * k];
        let mut h = vec![0f64; k];
        for (p, &jp) in idx.iter().enumerate() {
            for (q, &jq) in idx.iter().enumerate() {
                g[p * k + q] = (0..m).map(|i| at(i, jp) * at(i, jq)).sum();
            }
            h[p] = (0..m).map(|i| at(i, jp) * b[i]).sum();
        }
        if let Some(s) = solve(&mut g, &mut h, k) {
            for (p, &j) in idx.iter().enumerate() {
                z[j] = s[p];
            }
        }
        z
    };
    for _ in 0..(3 * n + 10) {
        let w = grad(&x);
        let cand = (0..n).filter(|&j| !passive[j] && w[j] > 1e-12).max_by(|&i, &j| w[i].partial_cmp(&w[j]).unwrap());
        let Some(j) = cand else { break };
        passive[j] = true;
        loop {
            let z = solve_p(&passive);
            if (0..n).filter(|&j| passive[j]).all(|j| z[j] > 0.0) {
                x = z;
                break;
            }
            let mut alpha = f64::MAX;
            for j in 0..n {
                if passive[j] && z[j] <= 0.0 {
                    let a = x[j] / (x[j] - z[j]).max(1e-300);
                    alpha = alpha.min(a);
                }
            }
            for j in 0..n {
                x[j] += alpha * (z[j] - x[j]);
                if passive[j] && x[j].abs() < 1e-12 {
                    passive[j] = false;
                    x[j] = 0.0;
                }
            }
            if !passive.iter().any(|&p| p) {
                break;
            }
        }
    }
    x
}

/// 가우스 소거 (부분 피벗). g: k×k, h: k
pub fn solve(g: &mut [f64], h: &mut [f64], k: usize) -> Option<Vec<f64>> {
    for c in 0..k {
        let piv = (c..k).max_by(|&i, &j| g[i * k + c].abs().partial_cmp(&g[j * k + c].abs()).unwrap())?;
        if g[piv * k + c].abs() < 1e-14 {
            return None;
        }
        if piv != c {
            for j in 0..k {
                g.swap(c * k + j, piv * k + j);
            }
            h.swap(c, piv);
        }
        for r in c + 1..k {
            let f = g[r * k + c] / g[c * k + c];
            for j in c..k {
                g[r * k + j] -= f * g[c * k + j];
            }
            h[r] -= f * h[c];
        }
    }
    let mut x = vec![0f64; k];
    for r in (0..k).rev() {
        let mut s = h[r];
        for j in r + 1..k {
            s -= g[r * k + j] * x[j];
        }
        x[r] = s / g[r * k + r];
    }
    Some(x)
}

/// 선형 분해: mix = 측정 채널 C × 염료 K (열마다 한 염료의 채널별 비율, 합 1로 맞춤). method: nnls | ls
pub fn unmix(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let rows: Vec<Vec<f64>> = p.get("mix").and_then(|v| v.as_array()).map(|a| a.iter().map(|r| r.as_array().map(|r| r.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default()).collect()).unwrap_or_default();
    // rows[k] = 염료 k의 채널별 지문
    let k = rows.len();
    if k == 0 || k > d.c || rows.iter().any(|r| r.len() != d.c) {
        return Err(Error::msg(format!("분리 행렬이 잘못됨 (염료 수 ≤ 채널 수 {}, 염료마다 채널 {}개 값)", d.c, d.c)));
    }
    let mut a = vec![0f64; d.c * k];
    for (j, r) in rows.iter().enumerate() {
        let s: f64 = r.iter().map(|v| v.max(0.0)).sum::<f64>().max(1e-12);
        for (i, v) in r.iter().enumerate() {
            a[i * k + j] = v.max(0.0) / s;
        }
    }
    let ls = ps(p, "method", "nnls") == "ls";
    // 최소제곱 의사역행렬 (빠른 길)
    let mut g = vec![0f64; k * k];
    for p_ in 0..k {
        for q in 0..k {
            g[p_ * k + q] = (0..d.c).map(|i| a[i * k + p_] * a[i * k + q]).sum();
        }
    }
    let mut pinv = vec![0f64; k * d.c];
    for i in 0..d.c {
        let mut gg = g.clone();
        let mut h: Vec<f64> = (0..k).map(|j| a[i * k + j]).collect();
        let s = solve(&mut gg, &mut h, k).ok_or_else(|| Error::msg("분리 행렬이 풀리지 않음 (두 염료의 지문이 너무 비슷함)"))?;
        for j in 0..k {
            pinv[j * d.c + i] = s[j];
        }
    }
    let names: Vec<String> = p.get("names").and_then(|v| v.as_array()).map(|v| v.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default();
    let mut meta = derive(it, "unmix", p);
    meta.dims.c = k;
    meta.dtype = out_dtype(p, it.meta.dtype, "f32");
    meta.chans = (0..k).map(|j| {
        let mut ch = it.meta.chans.get(j).cloned().unwrap_or_default();
        if let Some(n) = names.get(j) {
            if !n.is_empty() {
                ch.name = n.clone();
            }
        }
        ch
    }).collect();
    let nc = d.c;
    // 면마다: 같은 (m,t,z)의 모든 채널을 읽어 화소마다 풂
    build(ana, &it.file, meta, ctx, |q| {
        let src: Vec<Arc<Vec<f32>>> = (0..nc).map(|c| ana.plane(it, P { c, ..q })).collect::<Result<_, _>>()?;
        let n = d.plane();
        let mut o = vec![0f32; n];
        let mut b = vec![0f64; nc];
        for px in 0..n {
            for c in 0..nc {
                b[c] = src[c][px] as f64;
            }
            let mut x = vec![0f64; k];
            for j in 0..k {
                x[j] = (0..nc).map(|i| pinv[j * nc + i] * b[i]).sum();
            }
            if !ls && x.iter().any(|&v| v < 0.0) {
                x = nnls(&a, nc, k, &b);
            }
            o[px] = x[q.c] as f32;
        }
        Ok(o)
    })
}

/// 염료 지문: 단일 염색 대조 사진에서 채널별 상대 세기 (밝은 화소 상위 frac, 채널별 바닥값 뺌)
/// 또는 auto: 이 사진 안에서 채널마다 그 채널이 가장 우세한 밝은 화소들의 평균 비율
pub fn fingerprint(ana: &Ana, a: &Value) -> Result<Value, Error> {
    let it = ana.get(pu(a, "id", 0) as u32)?;
    let d = it.meta.dims;
    let base = P { m: pu(a, "m", 0), t: pu(a, "t", 0), z: pu(a, "z", 0), c: 0 };
    let frac = pf(a, "frac", 0.02).clamp(0.0005, 0.5);
    let planes: Vec<Arc<Vec<f32>>> = (0..d.c).map(|c| ana.plane(&it, P { c, ..base })).collect::<Result<_, _>>()?;
    let n = d.plane();
    // 채널별 바닥값 (하위 5%)
    let floor: Vec<f32> = planes
        .iter()
        .map(|pl| {
            let mut s: Vec<f32> = pl.iter().step_by((n / 200_000).max(1)).copied().collect();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            s[(s.len() as f64 * 0.05) as usize]
        })
        .collect();
    let auto = pb(a, "auto", false);
    let mut out: Vec<Vec<f64>> = Vec::new();
    let mains: Vec<usize> = if auto { (0..d.c).collect() } else { vec![pu(a, "main", usize::MAX)] };
    for &main in &mains {
        // 기준 채널: 지정이 없으면 전체 합이 가장 큰 채널
        let mc = if main < d.c { main } else { (0..d.c).max_by(|&i, &j| { let si: f64 = planes[i].iter().map(|&v| (v - floor[i]).max(0.0) as f64).sum(); let sj: f64 = planes[j].iter().map(|&v| (v - floor[j]).max(0.0) as f64).sum(); si.partial_cmp(&sj).unwrap() }).unwrap_or(0) };
        let score: Vec<f32> = (0..n)
            .map(|i| {
                let v = (planes[mc][i] - floor[mc]).max(0.0);
                if auto {
                    let tot: f32 = (0..d.c).map(|c| (planes[c][i] - floor[c]).max(0.0)).sum::<f32>().max(1e-6);
                    v * (v / tot)
                } else {
                    v
                }
            })
            .collect();
        let mut s2: Vec<f32> = score.iter().step_by((n / 200_000).max(1)).copied().collect();
        s2.sort_by(|a, b| b.partial_cmp(a).unwrap());
        let thr = s2[((s2.len() as f64 * frac) as usize).min(s2.len() - 1)];
        let mut acc = vec![0f64; d.c];
        let mut cnt = 0usize;
        for i in 0..n {
            if score[i] >= thr && score[i] > 0.0 {
                for c in 0..d.c {
                    acc[c] += (planes[c][i] - floor[c]).max(0.0) as f64;
                }
                cnt += 1;
            }
        }
        let s: f64 = acc.iter().sum::<f64>().max(1e-12);
        out.push(acc.iter().map(|v| v / s).collect());
        let _ = cnt;
    }
    Ok(json!({"fp": out, "floor": floor}))
}
