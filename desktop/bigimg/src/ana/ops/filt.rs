//! 필터·형태학·배경 빼기
//! - 가우스(σ, 4σ에서 자름), LoG, Sobel: 가장자리 화소 반복 (scipy mode='nearest'와 같음)
//! - 중앙값·평균·최소·최대·분산: ImageJ와 같은 원형 커널 (x²+y² ≤ r²+1), 가장자리 반복
//! - Rolling ball: ImageJ BackgroundSubtracter의 rolling ball 방식 (축소·볼 굴리기·확대·3×3 평균 미리 흐리기)

use std::sync::Arc;

use rayon::prelude::*;
use serde_json::Value;

use super::{build, clampi, derive, out_dtype, pb, pf, ps};
use crate::ana::meta::{DType, P};
use crate::ana::{Ana, Ctx, Item};
use crate::Error;

/// 1차원 가우스 커널 (scipy와 같음: 반지름 = int(4σ + 0.5), 합 1). order 2 = 2차 미분
pub fn gkernel(sigma: f64, order: u8) -> Vec<f32> {
    let r = (4.0 * sigma + 0.5) as isize;
    let s2 = sigma * sigma;
    let mut phi: Vec<f64> = (-r..=r).map(|x| (-0.5 / s2 * (x * x) as f64).exp()).collect();
    let sum: f64 = phi.iter().sum();
    phi.iter_mut().for_each(|v| *v /= sum);
    if order == 2 {
        for (i, v) in phi.iter_mut().enumerate() {
            let x = (i as isize - r) as f64;
            *v *= x * x / (s2 * s2) - 1.0 / s2;
        }
    }
    phi.iter().map(|&v| v as f32).collect()
}

/// 가로 방향 1차원 합성곱 (가장자리 반복)
fn conv_x(src: &[f32], w: usize, h: usize, k: &[f32]) -> Vec<f32> {
    let r = (k.len() / 2) as isize;
    let mut o = vec![0f32; w * h];
    o.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let s = &src[y * w..(y + 1) * w];
        for x in 0..w {
            let mut a = 0f32;
            for (j, &kv) in k.iter().enumerate() {
                a += kv * s[clampi(x as isize + j as isize - r, w)];
            }
            row[x] = a;
        }
    });
    o
}

/// 세로 방향 1차원 합성곱 (가장자리 반복)
fn conv_y(src: &[f32], w: usize, h: usize, k: &[f32]) -> Vec<f32> {
    let r = (k.len() / 2) as isize;
    let mut o = vec![0f32; w * h];
    o.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (j, &kv) in k.iter().enumerate() {
            let yy = clampi(y as isize + j as isize - r, h);
            let s = &src[yy * w..(yy + 1) * w];
            for x in 0..w {
                row[x] += kv * s[x];
            }
        }
    });
    o
}

pub fn gauss2d(src: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    if sigma <= 0.0 {
        return src.to_vec();
    }
    let k = gkernel(sigma, 0);
    conv_y(&conv_x(src, w, h, &k), w, h, &k)
}

/// 상자 평균 (2r+1)², 가장자리 반복
pub fn boxmean(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let k = vec![1.0 / (2 * r + 1) as f32; 2 * r + 1];
    conv_y(&conv_x(src, w, h, &k), w, h, &k)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rank {
    Median,
    Mean,
    Min,
    Max,
    Variance,
}

/// ImageJ 원형 커널: 줄마다 반폭 (dy = -r..r)
pub fn circle(r: f64) -> Vec<isize> {
    let r2 = r * r + 1.0;
    let ri = (r2.sqrt() + 1e-9).floor() as isize;
    (-ri..=ri).map(|dy| ((r2 - (dy * dy) as f64).max(0.0).sqrt() + 1e-9).floor() as isize).collect()
}

/// 원형(또는 네모) 커널의 순위 필터
pub fn rank_k(src: &[f32], w: usize, h: usize, half: &[isize], kind: Rank) -> Vec<f32> {
    let ry = (half.len() / 2) as isize;
    let mut o = vec![0f32; w * h];
    // 가장자리 반복을 위한 줄 단위 누적합 (평균·분산)
    let need_sum = matches!(kind, Rank::Mean | Rank::Variance);
    let maxr = *half.iter().max().unwrap_or(&0);
    let pref: Vec<Vec<f64>> = if need_sum {
        (0..h)
            .into_par_iter()
            .map(|y| {
                let s = &src[y * w..(y + 1) * w];
                let n = w + 2 * maxr as usize;
                let mut p = vec![0f64; 2 * (n + 1)];
                for i in 0..n {
                    let v = s[clampi(i as isize - maxr, w)] as f64;
                    p[i + 1] = p[i] + v;
                    p[n + 1 + i + 1] = p[n + 1 + i] + v * v;
                }
                p
            })
            .collect()
    } else {
        Vec::new()
    };
    let cnt: f64 = half.iter().map(|&k| (2 * k + 1) as f64).sum();
    if matches!(kind, Rank::Min | Rank::Max) {
        let is_min = kind == Rank::Min;
        o.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            row.iter_mut().for_each(|v| *v = if is_min { f32::MAX } else { f32::MIN });
            let mut tmp = vec![0f32; w];
            for (j, &k) in half.iter().enumerate() {
                let yy = clampi(y as isize + j as isize - ry, h);
                slide(&src[yy * w..(yy + 1) * w], k.max(0) as usize, is_min, &mut tmp);
                for x in 0..w {
                    row[x] = if is_min { row[x].min(tmp[x]) } else { row[x].max(tmp[x]) };
                }
            }
        });
        return o;
    }
    o.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let mut buf: Vec<f32> = Vec::with_capacity(cnt as usize);
        for x in 0..w {
            match kind {
                Rank::Mean | Rank::Variance => {
                    let n = w + 2 * maxr as usize;
                    let (mut s, mut s2) = (0f64, 0f64);
                    for (j, &k) in half.iter().enumerate() {
                        let yy = clampi(y as isize + j as isize - ry, h);
                        let p = &pref[yy];
                        let a = (x as isize - k + maxr) as usize;
                        let b = (x as isize + k + maxr + 1) as usize;
                        s += p[b] - p[a];
                        s2 += p[n + 1 + b] - p[n + 1 + a];
                    }
                    let m = s / cnt;
                    row[x] = if kind == Rank::Mean { m as f32 } else { (s2 / cnt - m * m).max(0.0) as f32 };
                }
                Rank::Min | Rank::Max => unreachable!(),
                Rank::Median => {
                    buf.clear();
                    for (j, &k) in half.iter().enumerate() {
                        let yy = clampi(y as isize + j as isize - ry, h);
                        let s = &src[yy * w..(yy + 1) * w];
                        for dx in -k..=k {
                            buf.push(s[clampi(x as isize + dx, w)]);
                        }
                    }
                    let mid = buf.len() / 2;
                    let (_, m, _) = buf.select_nth_unstable_by(mid, |a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    row[x] = *m;
                }
            }
        }
    });
    o
}

/// 한 줄의 이동 최소·최대 (창 2k+1, 가장자리 반복, van Herk–Gil-Werman)
fn slide(row: &[f32], k: usize, is_min: bool, out: &mut [f32]) {
    let w = row.len();
    if k == 0 {
        out.copy_from_slice(row);
        return;
    }
    let win = 2 * k + 1;
    let n = w + 2 * k;
    let get = |i: usize| row[clampi(i as isize - k as isize, w)];
    let op = |a: f32, b: f32| if is_min { a.min(b) } else { a.max(b) };
    let mut g = vec![0f32; n];
    let mut hh = vec![0f32; n];
    for i in 0..n {
        g[i] = if i % win == 0 { get(i) } else { op(g[i - 1], get(i)) };
    }
    for i in (0..n).rev() {
        hh[i] = if i == n - 1 || (i + 1) % win == 0 { get(i) } else { op(hh[i + 1], get(i)) };
    }
    for x in 0..w {
        out[x] = op(hh[x], g[x + 2 * k]);
    }
}

pub fn rank2d(src: &[f32], w: usize, h: usize, r: usize, kind: Rank) -> Vec<f32> {
    rank_k(src, w, h, &circle(r as f64), kind)
}

fn kernel_of(p: &Value) -> Vec<isize> {
    let r = pf(p, "r", 2.0).max(0.0);
    if ps(p, "shape", "disk") == "square" {
        let k = r.round() as isize;
        vec![k; (2 * k + 1) as usize]
    } else {
        circle(r)
    }
}

/// Sobel 크기 (scipy.ndimage.sobel과 같은 커널)
fn sobel(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let d = [-1.0f32, 0.0, 1.0];
    let s = [1.0f32, 2.0, 1.0];
    let gx = conv_y(&conv_x(src, w, h, &d), w, h, &s);
    let gy = conv_y(&conv_x(src, w, h, &s), w, h, &d);
    gx.iter().zip(gy.iter()).map(|(a, b)| (a * a + b * b).sqrt()).collect()
}

/// LoG (scipy.ndimage.gaussian_laplace와 같음)
fn log2d(src: &[f32], w: usize, h: usize, sigma: f64) -> Vec<f32> {
    let k0 = gkernel(sigma, 0);
    let k2 = gkernel(sigma, 2);
    let a = conv_y(&conv_x(src, w, h, &k2), w, h, &k0);
    let b = conv_y(&conv_x(src, w, h, &k0), w, h, &k2);
    a.iter().zip(b.iter()).map(|(x, y)| x + y).collect()
}

/// 필터 하나 (면마다): gauss(σ, σz) · median · mean · min · max · variance(r) · unsharp(σ, weight) · sobel · log(σ)
pub fn filter(ana: &Ana, it: &Arc<Item>, op: &str, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let (w, h) = (d.x, d.y);
    let op = op.to_string();
    let sigma = pf(p, "sigma", 2.0).max(0.0);
    let sz = pf(p, "sigmaZ", 0.0).max(0.0);
    let wt = pf(p, "weight", 0.6).clamp(0.0, 0.99) as f32;
    let kern = kernel_of(p);
    let mut meta = derive(it, &op, p);
    meta.dtype = out_dtype(p, it.meta.dtype, if matches!(op.as_str(), "log" | "variance") { "f32" } else { "same" });
    if op == "sobel" && meta.dtype != DType::F32 && pb(p, "f32", false) {
        meta.dtype = DType::F32;
    }
    let kz = if op == "gauss" && sz > 0.0 && d.z > 1 { gkernel(sz, 0) } else { Vec::new() };
    build(ana, &it.file, meta, ctx, |q| {
        let one = |s: &[f32]| -> Vec<f32> {
            match op.as_str() {
                "gauss" => gauss2d(s, w, h, sigma),
                "median" => rank_k(s, w, h, &kern, Rank::Median),
                "mean" => rank_k(s, w, h, &kern, Rank::Mean),
                "min" => rank_k(s, w, h, &kern, Rank::Min),
                "max" => rank_k(s, w, h, &kern, Rank::Max),
                "variance" => rank_k(s, w, h, &kern, Rank::Variance),
                "unsharp" => {
                    // ImageJ Unsharp Mask: (원본 − w·흐림) / (1 − w)
                    let g = gauss2d(s, w, h, sigma);
                    s.iter().zip(g.iter()).map(|(a, b)| (a - wt * b) / (1.0 - wt)).collect()
                }
                "sobel" => sobel(s, w, h),
                "log" => log2d(s, w, h, sigma),
                _ => s.to_vec(),
            }
        };
        if !kz.is_empty() {
            let r = (kz.len() / 2) as isize;
            let mut acc = vec![0f32; w * h];
            for (j, &kv) in kz.iter().enumerate() {
                let zz = clampi(q.z as isize + j as isize - r, d.z);
                let g = gauss2d(&ana.plane(it, P { z: zz, ..q })?, w, h, sigma);
                acc.iter_mut().zip(g.iter()).for_each(|(a, b)| *a += kv * b);
            }
            return Ok(acc);
        }
        Ok(one(&ana.plane(it, q)?))
    })
}

/// 형태학: op = erode | dilate | open | close | tophat | blackhat, r, shape = disk | square
pub fn morph(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let (w, h) = (d.x, d.y);
    let op = ps(p, "op", "open").to_string();
    let k = kernel_of(p);
    let meta = derive(it, "morph", p);
    build(ana, &it.file, meta, ctx, |q| {
        let s = ana.plane(it, q)?;
        let er = |x: &[f32]| rank_k(x, w, h, &k, Rank::Min);
        let di = |x: &[f32]| rank_k(x, w, h, &k, Rank::Max);
        Ok(match op.as_str() {
            "erode" => er(&s),
            "dilate" => di(&s),
            "close" => er(&di(&s)),
            "tophat" => {
                let o = di(&er(&s));
                s.iter().zip(o.iter()).map(|(a, b)| a - b).collect()
            }
            "blackhat" => {
                let c = er(&di(&s));
                c.iter().zip(s.iter()).map(|(a, b)| a - b).collect()
            }
            _ => di(&er(&s)),
        })
    })
}

/* ---------- Rolling ball (ImageJ 방식) ---------- */

struct Ball {
    z: Vec<f32>,
    width: usize,
    shrink: usize,
}

fn make_ball(radius: f64) -> Ball {
    let (shrink, trim) = if radius <= 10.0 {
        (1usize, 24)
    } else if radius <= 30.0 {
        (2, 24)
    } else if radius <= 100.0 {
        (4, 32)
    } else {
        (8, 40)
    };
    let small = (radius / shrink as f64).max(1.0);
    let rsq = small * small;
    let xtrim = ((trim as f64 * small) as i64 / 100) as f64;
    let half = (small - xtrim).round() as isize;
    let width = (2 * half + 1) as usize;
    let mut z = vec![0f32; width * width];
    for y in 0..width {
        for x in 0..width {
            let (xv, yv) = (x as isize - half, y as isize - half);
            let t = rsq - (xv * xv + yv * yv) as f64;
            z[y * width + x] = if t > 0.0 { t.sqrt() as f32 } else { 0.0 };
        }
    }
    Ball { z, width, shrink }
}

fn filter3_mean(px: &mut [f32], w: usize, h: usize) {
    let f3 = |px: &mut [f32], len: usize, p0: usize, inc: usize| {
        let mut v3 = px[p0];
        let mut v2 = v3;
        let mut p = p0;
        for i in 0..len {
            let v1 = v2;
            v2 = v3;
            if i < len - 1 {
                v3 = px[p + inc];
            }
            let m = (v1 + v2 + v3) * 0.333_333_34f32;
            if !m.is_nan() {
                px[p] = m;
            }
            p += inc;
        }
    };
    for y in 0..h {
        f3(px, w, y * w, 1);
    }
    for x in 0..w {
        f3(px, h, x, w);
    }
}

fn shrink_img(px: &[f32], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
    let (sw, sh) = (w.div_ceil(f), h.div_ceil(f));
    let mut s = vec![0f32; sw * sh];
    for ys in 0..sh {
        for xs in 0..sw {
            let mut m = f32::MAX;
            for y in ys * f..((ys + 1) * f).min(h) {
                for x in xs * f..((xs + 1) * f).min(w) {
                    m = m.min(px[y * w + x]);
                }
            }
            s[ys * sw + xs] = m;
        }
    }
    (s, sw, sh)
}

fn roll(ball: &Ball, px: &mut [f32], w: usize, h: usize) {
    let bw = ball.width;
    let r = (bw / 2) as isize;
    let mut cache = vec![0f32; w * bw];
    let (wi, hi) = (w as isize, h as isize);
    for y in -r..hi + r {
        let next_write = ((y + r) as usize) % bw;
        let next_read = y + r;
        if next_read < hi {
            let nr = next_read as usize;
            cache[next_write * w..(next_write + 1) * w].copy_from_slice(&px[nr * w..(nr + 1) * w]);
            px[nr * w..(nr + 1) * w].iter_mut().for_each(|v| *v = -f32::MAX);
        }
        let y0 = (y - r).max(0);
        let yb0 = y0 - y + r;
        let yend = (y + r).min(hi - 1);
        for x in -r..wi + r {
            let mut z = f32::MAX;
            let x0 = (x - r).max(0);
            let xb0 = x0 - x + r;
            let xend = (x + r).min(wi - 1);
            let mut yb = yb0;
            for yp in y0..=yend {
                let mut cp = (yp as usize % bw) * w + x0 as usize;
                let mut bp = (xb0 + yb * bw as isize) as usize;
                for _ in x0..=xend {
                    let zr = cache[cp] - ball.z[bp];
                    if z > zr {
                        z = zr;
                    }
                    cp += 1;
                    bp += 1;
                }
                yb += 1;
            }
            let mut yb = yb0;
            for yp in y0..=yend {
                let mut p = (x0 + yp * wi) as usize;
                let mut bp = (xb0 + yb * bw as isize) as usize;
                for _ in x0..=xend {
                    let zm = z + ball.z[bp];
                    if px[p] < zm {
                        px[p] = zm;
                    }
                    p += 1;
                    bp += 1;
                }
                yb += 1;
            }
        }
    }
}

fn interp_arrays(len: usize, slen: usize, f: usize) -> (Vec<usize>, Vec<f32>) {
    let mut idx = vec![0usize; len];
    let mut wt = vec![0f32; len];
    for i in 0..len {
        let mut si = (i as isize - (f / 2) as isize) / f as isize;
        if si >= slen as isize - 1 {
            si = slen as isize - 2;
        }
        let si = si.max(0) as usize;
        idx[i] = si;
        let dist = (i as f32 + 0.5) / f as f32 - (si as f32 + 0.5);
        wt[i] = 1.0 - dist;
    }
    (idx, wt)
}

fn enlarge(small: &[f32], sw: usize, sh: usize, px: &mut [f32], w: usize, h: usize, f: usize) {
    let (xi, xw) = interp_arrays(w, sw, f);
    let (yi, yw) = interp_arrays(h, sh, f);
    let line = |sy: usize| -> Vec<f32> { (0..w).map(|x| small[sy * sw + xi[x]] * xw[x] + small[sy * sw + xi[x] + 1] * (1.0 - xw[x])).collect() };
    for y in 0..h {
        let l0 = line(yi[y]);
        let l1 = line(yi[y] + 1);
        let wy = yw[y];
        for x in 0..w {
            px[y * w + x] = l0[x] * wy + l1[x] * (1.0 - wy);
        }
    }
}

/// ImageJ rolling ball 배경 (light: 밝은 배경, smooth: 3×3 평균으로 미리 흐림)
pub fn rollball_bg(src: &[f32], w: usize, h: usize, radius: f64, light: bool, smooth: bool) -> Vec<f32> {
    let ball = make_ball(radius);
    let mut px: Vec<f32> = if light { src.iter().map(|v| -v).collect() } else { src.to_vec() };
    if smooth {
        filter3_mean(&mut px, w, h);
    }
    if ball.shrink > 1 && w > 1 && h > 1 {
        let (mut s, sw, sh) = shrink_img(&px, w, h, ball.shrink);
        roll(&ball, &mut s, sw, sh);
        if sw >= 2 && sh >= 2 {
            enlarge(&s, sw, sh, &mut px, w, h, ball.shrink);
        }
    } else {
        roll(&ball, &mut px, w, h);
    }
    if light {
        px.iter_mut().for_each(|v| *v = -*v);
    }
    px
}

/// Rolling ball 배경 빼기: r(px), light, smooth, bg(배경 자체를 결과로)
pub fn rollball(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let r = pf(p, "r", 50.0).max(0.5);
    let light = pb(p, "light", false);
    let smooth = pb(p, "smooth", true);
    let bg = pb(p, "bg", false);
    let mut meta = derive(it, "rollball", p);
    meta.dtype = out_dtype(p, it.meta.dtype, "same");
    let dt = meta.dtype;
    build(ana, &it.file, meta, ctx, |q| {
        let s = ana.plane(it, q)?;
        let b = rollball_bg(&s, d.x, d.y, r, light, smooth);
        if bg {
            return Ok(b);
        }
        // ImageJ: 정수 형식은 (원본 − 배경 + 0.5)를 내림, 밝은 배경은 최댓값 기준
        Ok(match dt {
            DType::F32 => s.iter().zip(b.iter()).map(|(a, c)| a - c).collect(),
            _ => {
                let off = if light { dt.max() } else { 0.0 };
                s.iter().zip(b.iter()).map(|(a, c)| a - c + off).collect()
            }
        })
    })
}
