//! 크기·방향: 자르기(XY·Z·T·타일·채널), 90° 회전, 임의 각도 회전, 뒤집기, 크기 바꾸기(Resample), Binning

use std::sync::Arc;

use serde_json::Value;

use super::{build, derive, pb, pf, ps, pu, pvec};
use crate::ana::meta::{Dims, P};
use crate::ana::{Ana, Ctx, Item};
use crate::Error;

/// 자르기: x,y,w,h (화소) · z0..z1 · t0..t1 · m0..m1 (끝 포함) · chans(고를 채널)
pub fn crop(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let x = pu(p, "x", 0).min(d.x - 1);
    let y = pu(p, "y", 0).min(d.y - 1);
    let w = pu(p, "w", d.x).clamp(1, d.x - x);
    let h = pu(p, "h", d.y).clamp(1, d.y - y);
    let r = |k0: &str, k1: &str, n: usize| -> (usize, usize) {
        let a = pu(p, k0, 0).min(n - 1);
        let b = pu(p, k1, n - 1).min(n - 1).max(a);
        (a, b - a + 1)
    };
    let (z0, nz) = r("z0", "z1", d.z);
    let (t0, nt) = r("t0", "t1", d.t);
    let (m0, nm) = r("m0", "m1", d.m);
    let mut chans: Vec<usize> = pvec(p, "chans").iter().map(|&c| c as usize).filter(|&c| c < d.c).collect();
    if chans.is_empty() {
        chans = (0..d.c).collect();
    }
    let mut meta = derive(it, "crop", p);
    meta.dims = Dims::new(w, h, nz, chans.len(), nt, nm);
    meta.chans = chans.iter().map(|&c| it.meta.chans[c].clone()).collect();
    if let Some(tl) = meta.tiles.as_mut() {
        if tl.list.len() == d.m {
            tl.list = tl.list[m0..m0 + nm].to_vec();
        }
    }
    build(ana, &it.file, meta, ctx, |q| ana.region(it, P { m: m0 + q.m, t: t0 + q.t, z: z0 + q.z, c: chans[q.c] }, x, y, w, h))
}

/// 90° 단위 회전 (k: 1 = 시계 방향 90°, 2 = 180°, 3 = 시계 방향 270°)
pub fn rot90(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let k = pu(p, "k", 1) % 4;
    let mut meta = derive(it, "rot90", p);
    let (w, h) = (d.x, d.y);
    if k % 2 == 1 {
        meta.dims.x = h;
        meta.dims.y = w;
        std::mem::swap(&mut meta.sx, &mut meta.sy);
    }
    let (ow, oh) = (meta.dims.x, meta.dims.y);
    build(ana, &it.file, meta, ctx, |q| {
        let s = ana.plane(it, q)?;
        let mut o = vec![0f32; ow * oh];
        for yo in 0..oh {
            for xo in 0..ow {
                let (xi, yi) = match k {
                    0 => (xo, yo),
                    1 => (yo, h - 1 - xo),
                    2 => (w - 1 - xo, h - 1 - yo),
                    _ => (w - 1 - yo, xo),
                };
                o[yo * ow + xo] = s[yi * w + xi];
            }
        }
        Ok(o)
    })
}

/// 보간: 최근접 / 이중선형 / 삼차(Keys, a = -0.5). 바깥은 out 값
#[inline]
pub fn sample(s: &[f32], w: usize, h: usize, x: f64, y: f64, mode: u8, out: f32) -> f32 {
    match mode {
        0 => {
            let (xi, yi) = (x.round(), y.round());
            if xi < 0.0 || yi < 0.0 || xi > (w - 1) as f64 || yi > (h - 1) as f64 {
                out
            } else {
                s[yi as usize * w + xi as usize]
            }
        }
        1 => {
            if x < -0.5 || y < -0.5 || x > w as f64 - 0.5 || y > h as f64 - 0.5 {
                return out;
            }
            let x0 = x.floor();
            let y0 = y.floor();
            let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);
            let g = |xx: f64, yy: f64| -> f32 {
                if xx < 0.0 || yy < 0.0 || xx > (w - 1) as f64 || yy > (h - 1) as f64 {
                    out
                } else {
                    s[yy as usize * w + xx as usize]
                }
            };
            let a = g(x0, y0) * (1.0 - fx) + g(x0 + 1.0, y0) * fx;
            let b = g(x0, y0 + 1.0) * (1.0 - fx) + g(x0 + 1.0, y0 + 1.0) * fx;
            a * (1.0 - fy) + b * fy
        }
        _ => {
            if x < -0.5 || y < -0.5 || x > w as f64 - 0.5 || y > h as f64 - 0.5 {
                return out;
            }
            let x0 = x.floor() as isize;
            let y0 = y.floor() as isize;
            let (fx, fy) = (x - x0 as f64, y - y0 as f64);
            let k = |t: f64| -> f64 {
                let t = t.abs();
                if t <= 1.0 {
                    1.5 * t * t * t - 2.5 * t * t + 1.0
                } else if t < 2.0 {
                    -0.5 * t * t * t + 2.5 * t * t - 4.0 * t + 2.0
                } else {
                    0.0
                }
            };
            let mut acc = 0f64;
            for j in -1..=2isize {
                let wy = k(fy - j as f64);
                let yy = super::clampi(y0 + j, h);
                for i in -1..=2isize {
                    let xx = super::clampi(x0 + i, w);
                    acc += s[yy * w + xx] as f64 * k(fx - i as f64) * wy;
                }
            }
            acc as f32
        }
    }
}

fn interp_mode(p: &Value) -> u8 {
    match ps(p, "interp", "bilinear") {
        "nearest" => 0,
        "bicubic" => 2,
        _ => 1,
    }
}

/// 임의 각도 회전 (deg: 시계 방향, expand: 잘리지 않게 크기 넓힘)
pub fn rotate(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let deg = pf(p, "deg", 0.0);
    let mode = interp_mode(p);
    let expand = pb(p, "expand", true);
    let th = deg.to_radians();
    let (c, s) = (th.cos(), th.sin());
    let (w, h) = (d.x as f64, d.y as f64);
    let (ow, oh) = if expand {
        // 네 모서리를 돌린 범위 (scipy.ndimage.rotate reshape와 같은 크기 계산)
        let xs = [0.0, w, 0.0, w].map(|x| x);
        let ys = [0.0, 0.0, h, h];
        let rx: Vec<f64> = (0..4).map(|i| c * xs[i] - s * ys[i]).collect();
        let ry: Vec<f64> = (0..4).map(|i| s * xs[i] + c * ys[i]).collect();
        let pw = rx.iter().cloned().fold(f64::MIN, f64::max) - rx.iter().cloned().fold(f64::MAX, f64::min);
        let ph = ry.iter().cloned().fold(f64::MIN, f64::max) - ry.iter().cloned().fold(f64::MAX, f64::min);
        ((pw + 0.5) as usize, (ph + 0.5) as usize)
    } else {
        (d.x, d.y)
    };
    let mut meta = derive(it, "rotate", p);
    meta.dtype = super::out_dtype(p, it.meta.dtype, "same");
    meta.dims.x = ow.max(1);
    meta.dims.y = oh.max(1);
    let (icx, icy) = ((w - 1.0) / 2.0, (h - 1.0) / 2.0);
    let (ocx, ocy) = ((ow as f64 - 1.0) / 2.0, (oh as f64 - 1.0) / 2.0);
    let fill = pf(p, "fill", 0.0) as f32;
    build(ana, &it.file, meta, ctx, |q| {
        let src = ana.plane(it, q)?;
        let mut o = vec![0f32; ow * oh];
        for yo in 0..oh {
            for xo in 0..ow {
                // 출력 → 입력 (시계 방향 회전의 역)
                let (dx, dy) = (xo as f64 - ocx, yo as f64 - ocy);
                let xi = c * dx + s * dy + icx;
                let yi = -s * dx + c * dy + icy;
                o[yo * ow + xo] = sample(&src, d.x, d.y, xi, yi, mode, fill);
            }
        }
        Ok(o)
    })
}

/// 뒤집기: h(좌우) · v(상하) · z(Z 순서)
pub fn flip(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let ax = ps(p, "axis", "h").to_string();
    let meta = derive(it, "flip", p);
    build(ana, &it.file, meta, ctx, |q| {
        if ax == "z" {
            return Ok(ana.plane(it, P { z: d.z - 1 - q.z, ..q })?.to_vec());
        }
        let s = ana.plane(it, q)?;
        let mut o = vec![0f32; d.plane()];
        for y in 0..d.y {
            for x in 0..d.x {
                let (xi, yi) = if ax == "v" { (x, d.y - 1 - y) } else { (d.x - 1 - x, y) };
                o[y * d.x + x] = s[yi * d.x + xi];
            }
        }
        Ok(o)
    })
}

/// 크기 바꾸기: 배율 fx·fy(·fz) 또는 새 크기 w·h(·z). 화소 중심 기준, 가장자리는 반복
pub fn resample(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let mut ow = pu(p, "w", 0);
    let mut oh = pu(p, "h", 0);
    let mut oz = pu(p, "nz", 0);
    if ow == 0 {
        ow = ((d.x as f64) * pf(p, "fx", 1.0)).round().max(1.0) as usize;
    }
    if oh == 0 {
        oh = ((d.y as f64) * pf(p, "fy", pf(p, "fx", 1.0))).round().max(1.0) as usize;
    }
    if oz == 0 {
        oz = ((d.z as f64) * pf(p, "fz", 1.0)).round().max(1.0) as usize;
    }
    let mode = match ps(p, "interp", "bilinear") {
        "nearest" => 0u8,
        "bicubic" => 2,
        "area" => 3,
        _ => 1,
    };
    let (fx, fy, fz) = (ow as f64 / d.x as f64, oh as f64 / d.y as f64, oz as f64 / d.z as f64);
    let mut meta = derive(it, "resample", p);
    meta.dtype = super::out_dtype(p, it.meta.dtype, "same");
    meta.dims.x = ow;
    meta.dims.y = oh;
    meta.dims.z = oz;
    meta.sx /= fx;
    meta.sy /= fy;
    if d.z > 1 {
        meta.sz /= fz;
    }
    let xy = |src: &[f32]| -> Vec<f32> {
        let mut o = vec![0f32; ow * oh];
        if mode == 3 && fx < 1.0 && fy < 1.0 {
            // 면적 평균 (축소용)
            for yo in 0..oh {
                let (ya, yb) = (yo as f64 / fy, (yo + 1) as f64 / fy);
                for xo in 0..ow {
                    let (xa, xb) = (xo as f64 / fx, (xo + 1) as f64 / fx);
                    let mut sum = 0f64;
                    let mut ws = 0f64;
                    for yy in ya.floor() as usize..(yb.ceil() as usize).min(d.y) {
                        let wy = ((yy + 1) as f64).min(yb) - (yy as f64).max(ya);
                        for xx in xa.floor() as usize..(xb.ceil() as usize).min(d.x) {
                            let wx = ((xx + 1) as f64).min(xb) - (xx as f64).max(xa);
                            sum += src[yy * d.x + xx] as f64 * wx * wy;
                            ws += wx * wy;
                        }
                    }
                    o[yo * ow + xo] = (sum / ws.max(1e-12)) as f32;
                }
            }
            return o;
        }
        let m = if mode == 3 { 1 } else { mode };
        for yo in 0..oh {
            let yi = ((yo as f64 + 0.5) / fy - 0.5).clamp(0.0, (d.y - 1) as f64);
            for xo in 0..ow {
                let xi = ((xo as f64 + 0.5) / fx - 0.5).clamp(0.0, (d.x - 1) as f64);
                o[yo * ow + xo] = sample(src, d.x, d.y, xi, yi, m, 0.0);
            }
        }
        o
    };
    build(ana, &it.file, meta, ctx, |q| {
        if oz == d.z {
            return Ok(xy(&ana.plane(it, q)?));
        }
        // Z 방향: 이웃한 두 면을 선형 보간 (최근접이면 가까운 면)
        let zi = ((q.z as f64 + 0.5) / fz - 0.5).clamp(0.0, (d.z - 1) as f64);
        let z0 = zi.floor() as usize;
        let z1 = (z0 + 1).min(d.z - 1);
        let f = (zi - z0 as f64) as f32;
        let a = ana.plane(it, P { z: z0, ..q })?;
        if mode == 0 || f == 0.0 || z1 == z0 {
            let zz = if mode == 0 && f >= 0.5 { z1 } else { z0 };
            return Ok(xy(&ana.plane(it, P { z: zz, ..q })?));
        }
        let b = ana.plane(it, P { z: z1, ..q })?;
        let mix: Vec<f32> = a.iter().zip(b.iter()).map(|(x, y)| x * (1.0 - f) + y * f).collect();
        Ok(xy(&mix))
    })
}

/// Binning: n×n 화소를 하나로 (평균 또는 합). nz: Z 방향 묶음
pub fn bin(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let n = pu(p, "n", 2).max(1);
    let nz = pu(p, "nz", 1).max(1).min(d.z);
    let sum = ps(p, "mode", "mean") == "sum";
    let (ow, oh, oz) = ((d.x / n).max(1), (d.y / n).max(1), (d.z / nz).max(1));
    let mut meta = derive(it, "bin", p);
    meta.dims.x = ow;
    meta.dims.y = oh;
    meta.dims.z = oz;
    meta.sx *= n as f64;
    meta.sy *= n as f64;
    meta.sz *= nz as f64;
    if sum {
        meta.dtype = crate::ana::meta::DType::F32;
    }
    let k = (n * n * nz) as f32;
    build(ana, &it.file, meta, ctx, |q| {
        let mut o = vec![0f32; ow * oh];
        for zz in 0..nz {
            let s = ana.plane(it, P { z: q.z * nz + zz, ..q })?;
            for yo in 0..oh {
                for dy in 0..n {
                    let row = &s[(yo * n + dy) * d.x..];
                    for xo in 0..ow {
                        let mut a = 0f32;
                        for dx in 0..n {
                            a += row[xo * n + dx];
                        }
                        o[yo * ow + xo] += a;
                    }
                }
            }
        }
        if !sum {
            for v in o.iter_mut() {
                *v /= k;
            }
        }
        Ok(o)
    })
}
