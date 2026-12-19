//! 화면 그리기(채널 합성)와 화소 통계
//! - 확대: 원본 화소 그대로(최근접) / 축소: 축소 단계(평균)에서 면적 평균
//! - 채널마다 색·최소·최대·감마를 적용해 더함 (계산용 값은 바꾸지 않음)

use std::sync::Arc;

use serde_json::{json, Value};

use super::meta::P;
use super::{Ana, Item};
use crate::Error;

#[derive(Clone, Debug)]
pub struct ChDisp {
    pub on: bool,
    pub c: [f32; 3],
    pub lo: f32,
    pub hi: f32,
    pub g: f32,
}

pub fn parse_disp(v: &Value, nc: usize) -> Vec<ChDisp> {
    let arr = v.as_array().cloned().unwrap_or_default();
    (0..nc)
        .map(|i| {
            let o = arr.get(i).cloned().unwrap_or(json!({}));
            let col = o.get("c").and_then(|c| c.as_array()).map(|a| [0, 1, 2].map(|k| a.get(k).and_then(|x| x.as_f64()).unwrap_or(255.0) as f32 / 255.0)).unwrap_or([1.0, 1.0, 1.0]);
            let lo = o.get("lo").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            let hi = o.get("hi").and_then(|x| x.as_f64()).unwrap_or(255.0) as f32;
            ChDisp { on: o.get("on").and_then(|x| x.as_bool()).unwrap_or(true), c: col, lo, hi: if hi > lo { hi } else { lo + 1e-6 }, g: o.get("g").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.05, 20.0) as f32 }
        })
        .collect()
}

/// 보이는 영역(사진 좌표 rect)을 ow×oh 화면 크기로 그림 → RGBA
#[allow(clippy::too_many_arguments)]
pub fn render(ana: &Ana, it: &Item, base: P, disp: &[ChDisp], rect: [f64; 4], ow: usize, oh: usize, sat: bool, satc: [u8; 3]) -> Result<Vec<u8>, Error> {
    let d = it.meta.dims;
    let (ow, oh) = (ow.clamp(1, 16384), oh.clamp(1, 16384));
    let mut acc = vec![0f32; ow * oh * 3];
    let mut satm = if sat { vec![false; ow * oh] } else { Vec::new() };
    let satv = it.meta.sat();
    let s = rect[2] / ow as f64; // 화면 1 px = 사진 몇 px
    for (c, cd) in disp.iter().enumerate().take(d.c) {
        if !cd.on {
            continue;
        }
        let p = P { c, ..base };
        let inv = 1.0 / (cd.hi - cd.lo);
        let lin = (cd.g - 1.0).abs() < 1e-4;
        let mut put = |i: usize, v: f32, mx: f32| {
            let mut n = ((v - cd.lo) * inv).clamp(0.0, 1.0);
            if !lin {
                n = n.powf(cd.g);
            }
            let a = &mut acc[i * 3..i * 3 + 3];
            a[0] += n * cd.c[0];
            a[1] += n * cd.c[1];
            a[2] += n * cd.c[2];
            if sat {
                if let Some(sv) = satv {
                    if mx >= sv {
                        satm[i] = true;
                    }
                }
            }
        };
        if s <= 1.0 {
            // 확대: 필요한 원본 영역만 읽어 최근접
            let x0 = rect[0].floor().max(0.0) as usize;
            let y0 = rect[1].floor().max(0.0) as usize;
            let x1 = ((rect[0] + rect[2]).ceil() as usize).min(d.x);
            let y1 = ((rect[1] + rect[3]).ceil() as usize).min(d.y);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let (rw, rh) = (x1 - x0, y1 - y0);
            let reg = ana.region(it, p, x0, y0, rw, rh)?;
            let sy = rect[3] / oh as f64;
            let xs: Vec<Option<usize>> = (0..ow)
                .map(|ox| {
                    let x = rect[0] + (ox as f64 + 0.5) * s;
                    if x < 0.0 || x >= d.x as f64 {
                        None
                    } else {
                        Some((x as usize).clamp(x0, x1 - 1) - x0)
                    }
                })
                .collect();
            for oy in 0..oh {
                let y = rect[1] + (oy as f64 + 0.5) * sy;
                if y < 0.0 || y >= d.y as f64 {
                    continue;
                }
                let yy = (y as usize).clamp(y0, y1 - 1) - y0;
                let row = &reg[yy * rw..(yy + 1) * rw];
                for (ox, xo) in xs.iter().enumerate() {
                    if let Some(xx) = xo {
                        let v = row[*xx];
                        put(oy * ow + ox, v, v);
                    }
                }
            }
        } else {
            // 축소: 2^L 단계 선택 후 면적 평균
            let lv = (s.log2().floor() as u32).min(12);
            let (mean, mx, lw, lh) = ana.level(it, p, lv)?;
            let f = (1u64 << lv) as f64;
            let sl = s / f;
            for oy in 0..oh {
                let ya = (rect[1] + oy as f64 * rect[3] / oh as f64) / f;
                let yb = ya + rect[3] / oh as f64 / f;
                if yb <= 0.0 || ya >= lh as f64 {
                    continue;
                }
                let (iy0, iy1) = (ya.max(0.0).floor() as usize, (yb.min(lh as f64).ceil() as usize).max(1).min(lh));
                for ox in 0..ow {
                    let xa = (rect[0] + ox as f64 * s) / f;
                    let xb = xa + sl;
                    if xb <= 0.0 || xa >= lw as f64 {
                        continue;
                    }
                    let (ix0, ix1) = (xa.max(0.0).floor() as usize, (xb.min(lw as f64).ceil() as usize).max(1).min(lw));
                    let mut sum = 0f64;
                    let mut wsum = 0f64;
                    let mut m = f32::MIN;
                    for yy in iy0..iy1.max(iy0 + 1).min(lh) {
                        let wy = ((yy + 1) as f64).min(yb) - (yy as f64).max(ya);
                        if wy <= 0.0 {
                            continue;
                        }
                        for xx in ix0..ix1.max(ix0 + 1).min(lw) {
                            let wx = ((xx + 1) as f64).min(xb) - (xx as f64).max(xa);
                            if wx <= 0.0 {
                                continue;
                            }
                            let k = yy * lw + xx;
                            sum += mean[k] as f64 * wx * wy;
                            wsum += wx * wy;
                            if mx[k] > m {
                                m = mx[k];
                            }
                        }
                    }
                    if wsum > 0.0 {
                        put(oy * ow + ox, (sum / wsum) as f32, m);
                    }
                }
            }
        }
    }
    let mut out = vec![0u8; ow * oh * 4];
    for i in 0..ow * oh {
        if sat && satm[i] {
            out[i * 4..i * 4 + 4].copy_from_slice(&[satc[0], satc[1], satc[2], 255]);
            continue;
        }
        for k in 0..3 {
            out[i * 4 + k] = (acc[i * 3 + k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        out[i * 4 + 3] = 255;
    }
    Ok(out)
}

/// 2×2 평균·최댓값으로 반 크기
pub fn halve(src: &[f32], srcm: &[f32], w: usize, h: usize) -> (Vec<f32>, Vec<f32>, usize, usize) {
    let (w2, h2) = (w.div_ceil(2), h.div_ceil(2));
    let mut a = vec![0f32; w2 * h2];
    let mut m = vec![0f32; w2 * h2];
    for y in 0..h2 {
        for x in 0..w2 {
            let mut s = 0f32;
            let mut n = 0f32;
            let mut mx = f32::MIN;
            for dy in 0..2 {
                let yy = y * 2 + dy;
                if yy >= h {
                    continue;
                }
                for dx in 0..2 {
                    let xx = x * 2 + dx;
                    if xx >= w {
                        continue;
                    }
                    s += src[yy * w + xx];
                    n += 1.0;
                    mx = mx.max(srcm[yy * w + xx]);
                }
            }
            a[y * w2 + x] = s / n;
            m[y * w2 + x] = mx;
        }
    }
    (a, m, w2, h2)
}

/// 화소 통계: 범위·평균·표준편차·히스토그램·자동 대비 범위·포화 수
pub fn stats(ana: &Ana, it: &Item, base: P, stack: bool, bins: usize) -> Result<Value, Error> {
    let d = it.meta.dims;
    let planes: Vec<P> = if stack {
        let mut v = Vec::new();
        let n = d.z * d.t;
        let step = n.div_ceil(48).max(1);
        let mut k = 0;
        while k < n {
            v.push(P { m: base.m, t: k / d.z, z: k % d.z, c: base.c });
            k += step;
        }
        v
    } else {
        vec![base]
    };
    let mut vals: Vec<Arc<Vec<f32>>> = Vec::new();
    for p in &planes {
        vals.push(ana.plane(it, *p)?);
    }
    let stride = ((d.plane() * planes.len()) / 4_000_000).max(1);
    let (mut mn, mut mx, mut sum, mut sq, mut n) = (f32::MAX, f32::MIN, 0f64, 0f64, 0usize);
    let satv = it.meta.sat();
    let mut satn = 0usize;
    for v in &vals {
        for &x in v.iter().step_by(stride) {
            if x.is_nan() {
                continue;
            }
            mn = mn.min(x);
            mx = mx.max(x);
            sum += x as f64;
            sq += (x as f64) * (x as f64);
            n += 1;
            if let Some(s) = satv {
                if x >= s {
                    satn += 1;
                }
            }
        }
    }
    if n == 0 {
        return Ok(json!({"n": 0}));
    }
    let mean = sum / n as f64;
    let sd = (sq / n as f64 - mean * mean).max(0.0).sqrt();
    // 히스토그램 범위: 정수 형식은 0 ~ 포화 값, 실수는 최소~최대
    let (hlo, hhi) = match satv {
        Some(s) => (0f32.min(mn), s.max(mx)),
        None => (mn, if mx > mn { mx } else { mn + 1.0 }),
    };
    let bins = bins.clamp(16, 4096);
    let mut hist = vec![0u64; bins];
    // 자동 대비용 고운 히스토그램 (최소~최대)
    let fb = 8192usize;
    let mut fine = vec![0u64; fb];
    let fr = if mx > mn { (mx - mn) as f64 } else { 1.0 };
    for v in &vals {
        for &x in v.iter().step_by(stride) {
            if x.is_nan() {
                continue;
            }
            let b = (((x - hlo) as f64 / (hhi - hlo) as f64) * bins as f64) as isize;
            hist[b.clamp(0, bins as isize - 1) as usize] += 1;
            let fbk = (((x - mn) as f64 / fr) * (fb - 1) as f64) as usize;
            fine[fbk.min(fb - 1)] += 1;
        }
    }
    let pct = |q: f64| -> f64 {
        let target = (q * n as f64).ceil() as u64;
        let mut c = 0u64;
        for (i, &h) in fine.iter().enumerate() {
            c += h;
            if c >= target.max(1) {
                return mn as f64 + fr * i as f64 / (fb - 1) as f64;
            }
        }
        mx as f64
    };
    Ok(json!({
        "n": n, "min": mn, "max": mx, "mean": mean, "sd": sd,
        "hist": hist, "hlo": hlo, "hhi": hhi,
        "p001": pct(0.001), "p999": pct(0.999), "p01": pct(0.01), "p99": pct(0.99),
        "sat": satn, "satLevel": satv, "satPct": if n > 0 { satn as f64 * 100.0 / n as f64 } else { 0.0 },
        "sampled": stride > 1 || stack
    }))
}
