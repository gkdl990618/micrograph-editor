//! 분석(Analysis) 알고리즘: 임계값(scikit-image와 같은 계산) · 거리 변환 · 연결 성분 · 구멍 메우기 ·
//! 붙은 객체 나누기(watershed) · 윤곽 따라가기 · 볼록 껍질 · 둘레 · 3D 표면적
//! 화소 좌표: (i, j) = (가로, 세로) 번호. 부피는 x가 가장 빠르게 도는 순서 (z, y, x)

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

pub const BIG: f64 = 1e20;

/* ---------- 히스토그램 (skimage.exposure.histogram과 같은 규칙) ----------
   값이 모두 정수면 최솟값~최댓값 정수 칸(bincount), 아니면 256칸(numpy.histogram, float32 계산) */
pub struct Hist {
    pub counts: Vec<u64>,
    /// 칸 가운데 (정수 칸은 정수, 실수 칸은 float32 값)
    pub centers: Vec<f64>,
    pub int: bool,
}

pub fn integral(v: &[f32]) -> bool {
    v.iter().all(|&x| !x.is_finite() || (x == x.trunc() && x.abs() < 16_777_216.0))
}

pub fn hist_sk(v: &[f32], int: bool) -> Option<Hist> {
    let (mut lo, mut hi, mut n) = (f32::MAX, f32::MIN, 0usize);
    for &x in v {
        if x.is_finite() {
            n += 1;
            lo = lo.min(x);
            hi = hi.max(x);
        }
    }
    if n == 0 {
        return None;
    }
    if int && (hi - lo) as f64 <= (1u64 << 22) as f64 {
        let nb = (hi - lo) as usize + 1;
        let mut c = vec![0u64; nb];
        for &x in v {
            if x.is_finite() {
                c[(x - lo) as usize] += 1;
            }
        }
        return Some(Hist { counts: c, centers: (0..nb).map(|k| lo as f64 + k as f64).collect(), int: true });
    }
    let (fe, le) = if lo == hi { (lo - 0.5, hi + 0.5) } else { (lo, hi) };
    let nb = 256usize;
    let delta = le - fe;
    let step = delta / nb as f32;
    let mut edges = vec![0f32; nb + 1];
    for (k, e) in edges.iter_mut().enumerate() {
        *e = (k as f32 * step) + fe;
    }
    edges[nb] = le;
    let mut c = vec![0u64; nb];
    for &x in v {
        if !x.is_finite() {
            continue;
        }
        let f = ((x - fe) / delta) * nb as f32;
        let mut k = if f > 0.0 { f as usize } else { 0 };
        if k >= nb {
            k = nb - 1;
        }
        if x < edges[k] && k > 0 {
            k -= 1;
        }
        if k + 1 < nb && x >= edges[k + 1] {
            k += 1;
        }
        c[k] += 1;
    }
    let centers = (0..nb).map(|k| ((edges[k] + edges[k + 1]) / 2.0) as f64).collect();
    Some(Hist { counts: c, centers, int: false })
}

/// numpy의 float32 합 (pairwise summation)
fn pairwise_f32(a: &[f32]) -> f32 {
    let n = a.len();
    if n < 8 {
        let mut s = 0f32;
        for &x in a {
            s += x;
        }
        s
    } else if n <= 128 {
        let mut r = [0f32; 8];
        r.copy_from_slice(&a[..8]);
        let mut i = 8;
        while i + 8 <= n {
            for j in 0..8 {
                r[j] += a[i + j];
            }
            i += 8;
        }
        let mut s = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
        while i < n {
            s += a[i];
            i += 1;
        }
        s
    } else {
        let mut n2 = n / 2;
        n2 -= n2 % 8;
        pairwise_f32(&a[..n2]) + pairwise_f32(&a[n2..])
    }
}

fn cumsum32(a: &[f32]) -> Vec<f32> {
    let mut s = 0f32;
    a.iter().map(|&x| {
        s += x;
        s
    }).collect()
}

fn argmax(v: impl Iterator<Item = f64>) -> usize {
    let (mut bi, mut bv) = (0usize, f64::NEG_INFINITY);
    for (i, x) in v.enumerate() {
        if x > bv || (i == 0 && x.is_nan()) {
            bv = x;
            bi = i;
        }
    }
    bi
}

pub fn otsu(h: &Hist) -> f64 {
    let n = h.counts.len();
    if n == 1 {
        return h.centers[0];
    }
    let c: Vec<f32> = h.counts.iter().map(|&x| x as f32).collect();
    let w1 = cumsum32(&c);
    let mut w2 = cumsum32(&c.iter().rev().copied().collect::<Vec<_>>());
    w2.reverse();
    if h.int {
        let cb: Vec<f64> = c.iter().zip(&h.centers).map(|(&a, &b)| a as f64 * b).collect();
        let mut s = 0f64;
        let m1: Vec<f64> = cb.iter().zip(&w1).map(|(&x, &w)| {
            s += x;
            s / w as f64
        }).collect();
        let mut s = 0f64;
        let mut m2: Vec<f64> = cb.iter().rev().zip(w2.iter().rev()).map(|(&x, &w)| {
            s += x;
            s / w as f64
        }).collect();
        m2.reverse();
        let k = argmax((0..n - 1).map(|i| ((w1[i] * w2[i + 1]) as f64) * (m1[i] - m2[i + 1]).powi(2)));
        h.centers[k]
    } else {
        let cb: Vec<f32> = c.iter().zip(&h.centers).map(|(&a, &b)| a * b as f32).collect();
        let s1 = cumsum32(&cb);
        let m1: Vec<f32> = s1.iter().zip(&w1).map(|(&a, &b)| a / b).collect();
        let mut s2 = cumsum32(&cb.iter().rev().copied().collect::<Vec<_>>());
        let w2r: Vec<f32> = w2.iter().rev().copied().collect();
        for (a, &b) in s2.iter_mut().zip(&w2r) {
            *a /= b;
        }
        s2.reverse();
        let m2 = s2;
        let k = argmax((0..n - 1).map(|i| {
            let d = m1[i] - m2[i + 1];
            ((w1[i] * w2[i + 1]) * (d * d)) as f64
        }));
        h.centers[k]
    }
}

pub fn yen(h: &Hist) -> f64 {
    let n = h.counts.len();
    if n == 1 {
        return h.centers[0];
    }
    let c: Vec<f32> = h.counts.iter().map(|&x| x as f32).collect();
    let tot = pairwise_f32(&c);
    let pmf: Vec<f32> = c.iter().map(|&x| x / tot).collect();
    let p1 = cumsum32(&pmf);
    let p1s = cumsum32(&pmf.iter().map(|&x| x * x).collect::<Vec<_>>());
    let mut p2s = cumsum32(&pmf.iter().rev().map(|&x| x * x).collect::<Vec<_>>());
    p2s.reverse();
    let k = argmax((0..n - 1).map(|i| {
        let a = 1.0f32 / (p1s[i] * p2s[i + 1]);
        let b = p1[i] * (1.0 - p1[i]);
        ((a * (b * b)) as f64).ln() as f32 as f64
    }));
    h.centers[k]
}

pub fn isodata(h: &Hist) -> Option<f64> {
    let n = h.counts.len();
    if n == 1 {
        return Some(h.centers[0]);
    }
    let c: Vec<f32> = h.counts.iter().map(|&x| x as f32).collect();
    let csl = cumsum32(&c);
    let last = csl[n - 1];
    let csh: Vec<f32> = csl.iter().map(|&x| last - x).collect();
    if h.int {
        let mut s = 0f64;
        let ci: Vec<f64> = c.iter().zip(&h.centers).map(|(&a, &b)| {
            s += a as f64 * b;
            s
        }).collect();
        let bw = h.centers[1] - h.centers[0];
        for i in 0..n - 1 {
            let lower = ci[i] / csl[i] as f64;
            let higher = (ci[n - 1] - ci[i]) / csh[i] as f64;
            let d = (lower + higher) / 2.0 - h.centers[i];
            if d >= 0.0 && d < bw {
                return Some(h.centers[i]);
            }
        }
    } else {
        let ci = cumsum32(&c.iter().zip(&h.centers).map(|(&a, &b)| a * b as f32).collect::<Vec<_>>());
        let bw = h.centers[1] as f32 - h.centers[0] as f32;
        for i in 0..n - 1 {
            let lower = ci[i] / csl[i];
            let higher = (ci[n - 1] - ci[i]) / csh[i];
            let d = (lower + higher) / 2.0 - h.centers[i] as f32;
            if d >= 0.0 && d < bw {
                return Some(h.centers[i]);
            }
        }
    }
    None
}

pub fn triangle(h: &Hist, first: f64) -> f64 {
    let n = h.counts.len();
    let mut hist: Vec<u64> = h.counts.clone();
    let mut peak = 0usize;
    for i in 0..n {
        if hist[i] > hist[peak] {
            peak = i;
        }
    }
    let ph = hist[peak];
    let nz: Vec<usize> = (0..n).filter(|&i| hist[i] > 0).collect();
    let (mut low, high) = (nz[0], nz[nz.len() - 1]);
    if low == high {
        return first;
    }
    let flip = (peak as i64 - low as i64) < (high as i64 - peak as i64);
    if flip {
        hist.reverse();
        low = n - high - 1;
        peak = n - peak - 1;
    }
    let width = peak - low;
    if width == 0 {
        return h.centers[if flip { n - low - 1 } else { low }];
    }
    let norm = ((ph as f64).powi(2) + (width as f64).powi(2)).sqrt();
    let (phn, wn) = (ph as f64 / norm, width as f64 / norm);
    let k = argmax((0..width).map(|x| phn * x as f64 - wn * hist[x + low] as f64)) + low;
    h.centers[if flip { n - k - 1 } else { k }]
}

/// Li (최소 교차 엔트로피, 반복). 정수 값은 히스토그램으로(skimage와 같음), 실수는 값으로 (f64)
pub fn li(v: &[f32], int: bool) -> f64 {
    let fin: Vec<f32> = v.iter().copied().filter(|x| x.is_finite()).collect();
    if fin.is_empty() {
        return f64::NAN;
    }
    let lo = fin.iter().copied().fold(f32::MAX, f32::min) as f64;
    let hi = fin.iter().copied().fold(f32::MIN, f32::max) as f64;
    if lo == hi {
        return lo;
    }
    if int {
        let h = hist_sk(&fin, true).unwrap();
        let w: Vec<f64> = h.counts.iter().map(|&c| c as f64).collect();
        let x: Vec<f64> = h.centers.iter().map(|c| c - lo).collect();
        let tot: f64 = w.iter().sum();
        let mut t_next = x.iter().zip(&w).map(|(a, b)| a * b).sum::<f64>() / tot;
        let mut t_curr = -1.0;
        while (t_next - t_curr).abs() > 0.5 {
            t_curr = t_next;
            let (mut sf, mut nf, mut sb, mut nb) = (0f64, 0f64, 0f64, 0f64);
            for (a, b) in x.iter().zip(&w) {
                if *a > t_curr {
                    sf += a * b;
                    nf += b;
                } else {
                    sb += a * b;
                    nb += b;
                }
            }
            let (mf, mb) = (sf / nf, sb / nb);
            if mb == 0.0 {
                break;
            }
            t_next = (mb - mf) / (mb.ln() - mf.ln());
        }
        return t_next + lo;
    }
    let x: Vec<f64> = fin.iter().map(|&a| a as f64 - lo).collect();
    let tol = ((hi - lo) * 1e-7).max(1e-12);
    let mut t_next = x.iter().sum::<f64>() / x.len() as f64;
    let mut t_curr = -2.0 * tol;
    let mut it = 0;
    while (t_next - t_curr).abs() > tol && it < 1000 {
        it += 1;
        t_curr = t_next;
        let (mut sf, mut nf, mut sb, mut nb) = (0f64, 0f64, 0f64, 0f64);
        for &a in &x {
            if a > t_curr {
                sf += a;
                nf += 1.0;
            } else {
                sb += a;
                nb += 1.0;
            }
        }
        let (mf, mb) = (sf / nf, sb / nb);
        if mb == 0.0 {
            break;
        }
        t_next = (mb - mf) / (mb.ln() - mf.ln());
    }
    t_next + lo
}

/* ---------- 거리 변환 (Felzenszwalb–Huttenlocher, 정확한 유클리드 거리의 제곱) ---------- */
fn dt1(f: &[f64], d: &mut [f64], v: &mut [usize], z: &mut [f64], s2: f64) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f64::NEG_INFINITY;
    z[1] = f64::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s = ((f[q] + s2 * (q * q) as f64) - (f[p] + s2 * (p * p) as f64)) / (2.0 * s2 * (q as f64 - p as f64));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            if s <= z[k] {
                // k == 0: 맨 앞 포물선을 바꿈
                v[0] = q;
                z[0] = f64::NEG_INFINITY;
                z[1] = f64::INFINITY;
                break;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f64::INFINITY;
            break;
        }
    }
    k = 0;
    for q in 0..n {
        while z[k + 1] < q as f64 {
            k += 1;
        }
        let dq = q as f64 - v[k] as f64;
        d[q] = s2 * dq * dq + f[v[k]];
    }
}

/// src[i]이 참인 곳까지의 거리 제곱 (부피 w·h·nz, 축마다 화소 간격 sp = [x, y, z])
pub fn sqdist(src: &[bool], w: usize, h: usize, nz: usize, sp: [f64; 3]) -> Vec<f32> {
    let mut g: Vec<f64> = src.iter().map(|&s| if s { 0.0 } else { BIG }).collect();
    let nmax = w.max(h).max(nz);
    let mut f = vec![0f64; nmax];
    let mut d = vec![0f64; nmax];
    let mut v = vec![0usize; nmax];
    let mut z = vec![0f64; nmax + 1];
    // x
    let s2 = sp[0] * sp[0];
    for r in 0..h * nz {
        let o = r * w;
        f[..w].copy_from_slice(&g[o..o + w]);
        dt1(&f[..w], &mut d[..w], &mut v[..w], &mut z[..w + 1], s2);
        g[o..o + w].copy_from_slice(&d[..w]);
    }
    // y
    if h > 1 {
        let s2 = sp[1] * sp[1];
        for zz in 0..nz {
            for x in 0..w {
                let o = zz * w * h + x;
                for y in 0..h {
                    f[y] = g[o + y * w];
                }
                dt1(&f[..h], &mut d[..h], &mut v[..h], &mut z[..h + 1], s2);
                for y in 0..h {
                    g[o + y * w] = d[y];
                }
            }
        }
    }
    // z
    if nz > 1 {
        let s2 = sp[2] * sp[2];
        let pl = w * h;
        for o in 0..pl {
            for zz in 0..nz {
                f[zz] = g[o + zz * pl];
            }
            dt1(&f[..nz], &mut d[..nz], &mut v[..nz], &mut z[..nz + 1], s2);
            for zz in 0..nz {
                g[o + zz * pl] = d[zz];
            }
        }
    }
    g.into_iter().map(|x| x as f32).collect()
}

/* ---------- 이진 형태학 (원판, skimage binary_* 와 같은 경계 규칙) ---------- */
/// 침식: 반지름 r 원 안이 모두 객체일 때만 남김 (사진 밖은 객체로 봄)
pub fn erode(m: &mut [u8], w: usize, h: usize, r: f64) {
    let src: Vec<bool> = m.iter().map(|&x| x == 0).collect();
    if !src.iter().any(|&b| b) {
        return;
    }
    let d = sqdist(&src, w, h, 1, [1.0, 1.0, 1.0]);
    let r2 = (r * r) as f32;
    for (x, &dd) in m.iter_mut().zip(&d) {
        if *x != 0 && dd <= r2 {
            *x = 0;
        }
    }
}
/// 팽창: 반지름 r 안에 객체 화소가 있으면 객체 (사진 밖은 배경)
pub fn dilate(m: &mut [u8], w: usize, h: usize, r: f64) {
    let src: Vec<bool> = m.iter().map(|&x| x != 0).collect();
    if !src.iter().any(|&b| b) {
        return;
    }
    let d = sqdist(&src, w, h, 1, [1.0, 1.0, 1.0]);
    let r2 = (r * r) as f32;
    for (x, &dd) in m.iter_mut().zip(&d) {
        if *x == 0 && dd <= r2 {
            *x = 1;
        }
    }
}

/// 구멍 메우기 (scipy binary_fill_holes와 같음: 배경은 4방향으로 이어진 것만 바깥)
pub fn fill_holes(m: &mut [u8], w: usize, h: usize) {
    let mut out = vec![false; w * h];
    {
        let mut q = VecDeque::new();
        let push = |i: usize, out: &mut Vec<bool>, q: &mut VecDeque<usize>| {
            if m[i] == 0 && !out[i] {
                out[i] = true;
                q.push_back(i);
            }
        };
        for x in 0..w {
            push(x, &mut out, &mut q);
            push((h - 1) * w + x, &mut out, &mut q);
        }
        for y in 0..h {
            push(y * w, &mut out, &mut q);
            push(y * w + w - 1, &mut out, &mut q);
        }
        while let Some(i) = q.pop_front() {
            let (x, y) = (i % w, i / w);
            if x > 0 {
                push(i - 1, &mut out, &mut q);
            }
            if x + 1 < w {
                push(i + 1, &mut out, &mut q);
            }
            if y > 0 {
                push(i - w, &mut out, &mut q);
            }
            if y + 1 < h {
                push(i + w, &mut out, &mut q);
            }
        }
    }
    for (i, v) in m.iter_mut().enumerate() {
        if *v == 0 && !out[i] {
            *v = 1;
        }
    }
}

/* ---------- 이웃 ---------- */
/// (dz, dy, dx) 이웃 목록. full = 8(2D)·26(3D) 이웃, 아니면 4·6
pub fn nbrs(d3: bool, full: bool) -> Vec<(i32, i32, i32)> {
    let mut v = Vec::new();
    for dz in if d3 { -1i32..=1 } else { 0i32..=0 } {
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                if dz == 0 && dy == 0 && dx == 0 {
                    continue;
                }
                let k = dz.abs() + dy.abs() + dx.abs();
                if full || k == 1 {
                    v.push((dz, dy, dx));
                }
            }
        }
    }
    v
}

#[derive(Clone, Copy)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
    pub nz: usize,
}
impl Grid {
    #[inline]
    pub fn n(&self) -> usize {
        self.w * self.h * self.nz
    }
    #[inline]
    pub fn step(&self, i: usize, o: (i32, i32, i32)) -> Option<usize> {
        let x = (i % self.w) as i64 + o.2 as i64;
        let r = i / self.w;
        let y = (r % self.h) as i64 + o.1 as i64;
        let z = (r / self.h) as i64 + o.0 as i64;
        if x < 0 || y < 0 || z < 0 || x >= self.w as i64 || y >= self.h as i64 || z >= self.nz as i64 {
            None
        } else {
            Some((z as usize * self.h + y as usize) * self.w + x as usize)
        }
    }
}

/* ---------- 연결 성분 (번호는 래스터 순서로 처음 나온 차례: skimage.measure.label과 같음) ---------- */
fn find(p: &mut [u32], mut a: u32) -> u32 {
    while p[a as usize] != a {
        let g = p[p[a as usize] as usize];
        p[a as usize] = g;
        a = g;
    }
    a
}

pub fn label(m: &[u8], g: Grid, full: bool) -> (Vec<u32>, u32) {
    let d3 = g.nz > 1;
    let prev: Vec<(i64, i64, i64)> = nbrs(d3, full).into_iter().filter(|&(dz, dy, dx)| dz < 0 || (dz == 0 && dy < 0) || (dz == 0 && dy == 0 && dx < 0)).map(|(a, b, c)| (a as i64, b as i64, c as i64)).collect();
    let (w, h, nz) = (g.w as i64, g.h as i64, g.nz as i64);
    let mut lab = vec![0u32; g.n()];
    let mut par: Vec<u32> = vec![0];
    for z in 0..nz {
        for y in 0..h {
            for x in 0..w {
                let i = ((z * h + y) * w + x) as usize;
                if m[i] == 0 {
                    continue;
                }
                let mut l = 0u32;
                for &(dz, dy, dx) in &prev {
                    let (xx, yy, zz) = (x + dx, y + dy, z + dz);
                    if xx < 0 || yy < 0 || zz < 0 || xx >= w || yy >= h {
                        continue;
                    }
                    let lj = lab[((zz * h + yy) * w + xx) as usize];
                    if lj == 0 {
                        continue;
                    }
                    let rj = find(&mut par, lj);
                    if l == 0 {
                        l = rj;
                    } else {
                        let rl = find(&mut par, l);
                        if rl != rj {
                            let (a, b) = if rl < rj { (rl, rj) } else { (rj, rl) };
                            par[b as usize] = a;
                            l = a;
                        }
                    }
                }
                if l == 0 {
                    l = par.len() as u32;
                    par.push(l);
                }
                lab[i] = l;
            }
        }
    }
    let mut map = vec![0u32; par.len()];
    let mut next = 0u32;
    for v in lab.iter_mut() {
        if *v == 0 {
            continue;
        }
        let r = find(&mut par, *v) as usize;
        if map[r] == 0 {
            next += 1;
            map[r] = next;
        }
        *v = map[r];
    }
    (lab, next)
}

/// keep[l]가 참인 번호만 남기고 1부터 다시 매김 (순서 유지)
pub fn relabel(lab: &mut [u32], keep: &[bool]) -> u32 {
    let mut map = vec![0u32; keep.len()];
    let mut n = 0u32;
    for (l, &k) in keep.iter().enumerate().skip(1) {
        if k {
            n += 1;
            map[l] = n;
        }
    }
    for v in lab.iter_mut() {
        if *v != 0 {
            *v = map[*v as usize];
        }
    }
    n
}

/* ---------- 붙은 객체 나누기: 거리 지도 → h-maxima 씨앗 → watershed → 경계선 지우기 ---------- */
#[derive(PartialEq, Eq)]
struct HE(u32, std::cmp::Reverse<u64>, usize);
impl Ord for HE {
    fn cmp(&self, o: &Self) -> Ordering {
        self.0.cmp(&o.0).then(self.1.cmp(&o.1))
    }
}
impl PartialOrd for HE {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// m: 객체 마스크 (바뀜). h: 씨앗을 나누는 높이 (px 단위 거리). sp: 화소 간격 비 [1, y/x, z/x]
pub fn split(m: &mut [u8], g: Grid, h: f64, sp: [f64; 3]) {
    let n = g.n();
    let src: Vec<bool> = m.iter().map(|&x| x == 0).collect();
    if !src.iter().any(|&b| b) || !m.iter().any(|&x| x != 0) {
        return;
    }
    let d: Vec<f32> = sqdist(&src, g.w, g.h, g.nz, sp).into_iter().map(|x| x.sqrt()).collect();
    let d3 = g.nz > 1;
    let full = nbrs(d3, true);
    let face = nbrs(d3, false);
    // h-maxima: (D - h)를 D 아래에서 팽창 복원 → D - R >= h 인 곳이 씨앗
    let mut r: Vec<f32> = (0..n).map(|i| if m[i] != 0 { (d[i] - h as f32).max(0.0) } else { 0.0 }).collect();
    // 시작: 이웃보다 낮지 않은 화소만 (나머지는 이웃에서 올라감)
    let mut heap: BinaryHeap<(u32, usize)> = BinaryHeap::new();
    for i in 0..n {
        if m[i] == 0 || r[i] <= 0.0 {
            continue;
        }
        let top = full.iter().all(|&o| g.step(i, o).is_none_or(|j| r[j] <= r[i]));
        if top {
            heap.push((r[i].to_bits(), i));
        }
    }
    while let Some((rb, i)) = heap.pop() {
        let ri = f32::from_bits(rb);
        if ri < r[i] {
            continue;
        }
        for &o in &full {
            if let Some(j) = g.step(i, o) {
                if m[j] != 0 {
                    let nv = ri.min(d[j]);
                    if nv > r[j] {
                        r[j] = nv;
                        heap.push((nv.to_bits(), j));
                    }
                }
            }
        }
    }
    let seed: Vec<u8> = (0..n).map(|i| (m[i] != 0 && (d[i] - r[i]) as f64 >= h - 1e-6) as u8).collect();
    let (mut lab, ns) = label(&seed, g, true);
    if ns < 2 {
        return;
    }
    // 높은 거리부터 채움 (같은 높이는 먼저 들어온 것부터)
    let mut age = 0u64;
    let mut q: BinaryHeap<HE> = BinaryHeap::new();
    for i in 0..n {
        if lab[i] != 0 {
            q.push(HE(d[i].to_bits(), std::cmp::Reverse(age), i));
            age += 1;
        }
    }
    while let Some(HE(_, _, i)) = q.pop() {
        let l = lab[i];
        for &o in &face {
            if let Some(j) = g.step(i, o) {
                if m[j] != 0 && lab[j] == 0 {
                    lab[j] = l;
                    q.push(HE(d[j].to_bits(), std::cmp::Reverse(age), j));
                    age += 1;
                }
            }
        }
    }
    // 경계선: 번호가 더 작은 다른 객체와 닿은 화소를 지움 (8·26방향으로도 떨어지게)
    let mut cut = vec![false; n];
    for i in 0..n {
        let a = lab[i];
        if a == 0 {
            continue;
        }
        for &o in &full {
            if let Some(j) = g.step(i, o) {
                let b = lab[j];
                if b != 0 && b < a {
                    cut[i] = true;
                    break;
                }
            }
        }
    }
    for i in 0..n {
        if cut[i] {
            m[i] = 0;
        }
    }
}

/// i에서 이어진 객체를 모두 지움
pub fn flood_clear(m: &mut [u8], g: Grid, i: usize, full: bool) {
    if m[i] == 0 {
        return;
    }
    let nb = nbrs(g.nz > 1, full);
    let mut q = vec![i];
    m[i] = 0;
    while let Some(p) = q.pop() {
        for &o in &nb {
            if let Some(j) = g.step(p, o) {
                if m[j] != 0 {
                    m[j] = 0;
                    q.push(j);
                }
            }
        }
    }
}

/* ---------- 윤곽: 화소 모서리를 따라 바깥 경계 (객체를 오른쪽에 두고 돎, 8방향 연결) ---------- */
/// inside(i, j): 객체 화소인가. (sx, sy) = 래스터 순서로 처음 나온 객체 화소. 점은 화소 모서리 좌표
pub fn trace(inside: &dyn Fn(i64, i64) -> bool, sx: i64, sy: i64) -> Vec<(i64, i64)> {
    let (mut x, mut y) = (sx, sy);
    let (mut dx, mut dy) = (1i64, 0i64);
    let mut out = vec![(x, y)];
    let mut guard = 0u64;
    loop {
        x += dx;
        y += dy;
        if x == sx && y == sy && dx == 1 && dy == 0 {
            break;
        }
        // 앞쪽 두 화소: 왼쪽(AL)·오른쪽(AR)
        let (al, ar) = match (dx, dy) {
            (1, 0) => ((x, y - 1), (x, y)),
            (0, 1) => ((x, y), (x - 1, y)),
            (-1, 0) => ((x - 1, y), (x - 1, y - 1)),
            _ => ((x - 1, y - 1), (x, y - 1)),
        };
        let (ndx, ndy) = if inside(al.0, al.1) {
            (dy, -dx)
        } else if inside(ar.0, ar.1) {
            (dx, dy)
        } else {
            (-dy, dx)
        };
        if (ndx, ndy) != (dx, dy) {
            out.push((x, y));
        }
        dx = ndx;
        dy = ndy;
        guard += 1;
        if guard > 400_000_000 {
            break;
        }
        if x == sx && y == sy && dx == 1 && dy == 0 {
            break;
        }
    }
    if out.len() > 1 && out[out.len() - 1] == out[0] {
        out.pop();
    }
    out
}

/// 점 줄이기 (Ramer–Douglas–Peucker, 닫힌 다각형)
pub fn simplify(p: &[(f64, f64)], eps: f64) -> Vec<(f64, f64)> {
    let n = p.len();
    if n < 5 || eps <= 0.0 {
        return p.to_vec();
    }
    // 첫 점과 가장 먼 점으로 둘로 나눠 각각 줄임
    let far = (1..n).max_by(|&a, &b| {
        let da = (p[a].0 - p[0].0).powi(2) + (p[a].1 - p[0].1).powi(2);
        let db = (p[b].0 - p[0].0).powi(2) + (p[b].1 - p[0].1).powi(2);
        da.partial_cmp(&db).unwrap_or(Ordering::Equal)
    }).unwrap();
    let mut keep = vec![false; n + 1];
    keep[0] = true;
    keep[far] = true;
    keep[n] = true;
    let at = |i: usize| if i == n { p[0] } else { p[i] };
    let mut st = vec![(0usize, far), (far, n)];
    while let Some((a, b)) = st.pop() {
        if b <= a + 1 {
            continue;
        }
        let (x1, y1) = at(a);
        let (x2, y2) = at(b);
        let l = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt().max(1e-12);
        let (mut md, mut mi) = (0f64, 0usize);
        for i in a + 1..b {
            let (x, y) = at(i);
            let d = ((x2 - x1) * (y1 - y) - (x1 - x) * (y2 - y1)).abs() / l;
            if d > md {
                md = d;
                mi = i;
            }
        }
        if md > eps {
            keep[mi] = true;
            st.push((a, mi));
            st.push((mi, b));
        }
    }
    (0..n).filter(|&i| keep[i]).map(|i| p[i]).collect()
}

/* ---------- 볼록 껍질 (정수 점, monotone chain) ---------- */
pub fn hull(mut pts: Vec<(i64, i64)>) -> Vec<(i64, i64)> {
    pts.sort_unstable();
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: (i64, i64), a: (i64, i64), b: (i64, i64)| (a.0 - o.0) as i128 * (b.1 - o.1) as i128 - (a.1 - o.1) as i128 * (b.0 - o.0) as i128;
    let mut lo: Vec<(i64, i64)> = Vec::new();
    for &p in &pts {
        while lo.len() >= 2 && cross(lo[lo.len() - 2], lo[lo.len() - 1], p) <= 0 {
            lo.pop();
        }
        lo.push(p);
    }
    let mut up: Vec<(i64, i64)> = Vec::new();
    for &p in pts.iter().rev() {
        while up.len() >= 2 && cross(up[up.len() - 2], up[up.len() - 1], p) <= 0 {
            up.pop();
        }
        up.push(p);
    }
    lo.pop();
    up.pop();
    lo.extend(up);
    lo
}

pub fn poly_area(p: &[(i64, i64)]) -> f64 {
    let n = p.len();
    if n < 3 {
        return 0.0;
    }
    let mut s: i128 = 0;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        s += a.0 as i128 * b.1 as i128 - b.0 as i128 * a.1 as i128;
    }
    (s.abs() as f64) / 2.0
}

/// (최대 Feret 지름, 최소 Feret 지름 = 가장 좁은 폭) — 볼록 껍질 위에서
pub fn feret(p: &[(i64, i64)]) -> (f64, f64) {
    let n = p.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    if n == 1 {
        return (0.0, 0.0);
    }
    let f = |q: (i64, i64)| (q.0 as f64, q.1 as f64);
    let mut dmax = 0f64;
    if n <= 4000 {
        for i in 0..n {
            for j in i + 1..n {
                let (a, b) = (f(p[i]), f(p[j]));
                dmax = dmax.max((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2));
            }
        }
    } else {
        let step = n / 2000 + 1;
        for i in (0..n).step_by(step) {
            for j in 0..n {
                let (a, b) = (f(p[i]), f(p[j]));
                dmax = dmax.max((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2));
            }
        }
    }
    if n == 2 {
        return (dmax.sqrt(), 0.0);
    }
    // 가장 좁은 폭: 껍질 변마다 가장 먼 꼭짓점까지 거리 (회전 캘리퍼스)
    let mut wmin = f64::INFINITY;
    let mut k = 1usize;
    for i in 0..n {
        let (a, b) = (f(p[i]), f(p[(i + 1) % n]));
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let l = (ex * ex + ey * ey).sqrt();
        if l == 0.0 {
            continue;
        }
        let dist = |q: (f64, f64)| ((q.0 - a.0) * ey - (q.1 - a.1) * ex).abs() / l;
        let mut guard = 0;
        while dist(f(p[(k + 1) % n])) >= dist(f(p[k % n])) && guard < n {
            k += 1;
            guard += 1;
        }
        wmin = wmin.min(dist(f(p[k % n])));
    }
    (dmax.sqrt(), if wmin.is_finite() { wmin } else { 0.0 })
}

/// skimage.measure.perimeter(neighborhood=4)와 같은 둘레 (객체 상자 안, 바깥은 배경)
pub fn perimeter(inside: &dyn Fn(i64, i64) -> bool, x0: i64, y0: i64, w: i64, h: i64) -> f64 {
    let ww = (w + 2) as usize;
    let hh = (h + 2) as usize;
    // 경계 화소: 객체이면서 4방향 이웃 중 배경이 있음
    let mut b = vec![0u8; ww * hh];
    for j in 0..h {
        for i in 0..w {
            let (x, y) = (x0 + i, y0 + j);
            if inside(x, y) && !(inside(x - 1, y) && inside(x + 1, y) && inside(x, y - 1) && inside(x, y + 1)) {
                b[(j + 1) as usize * ww + (i + 1) as usize] = 1;
            }
        }
    }
    let wt = |k: usize| -> f64 {
        match k {
            5 | 7 | 15 | 17 | 25 | 27 => 1.0,
            21 | 33 => std::f64::consts::SQRT_2,
            13 | 23 => (1.0 + std::f64::consts::SQRT_2) / 2.0,
            _ => 0.0,
        }
    };
    let mut s = 0f64;
    for y in 1..hh - 1 {
        for x in 1..ww - 1 {
            if b[y * ww + x] == 0 {
                continue;
            }
            let at = |dx: isize, dy: isize| b[(y as isize + dy) as usize * ww + (x as isize + dx) as usize] as usize;
            let k = 1 + 2 * (at(-1, 0) + at(1, 0) + at(0, -1) + at(0, 1)) + 10 * (at(-1, -1) + at(1, -1) + at(-1, 1) + at(1, 1));
            s += wt(k);
        }
    }
    s
}

/* ---------- 3D 표면적: marching cubes (값 0.5 높이면, 꼭짓점은 모서리 가운데) ----------
   경우(256가지)마다 면 위의 선분을 이어 닫힌 고리를 만들고 부채꼴로 삼각형을 나눔.
   애매한 면(대각선 두 꼭짓점만 안쪽)은 안쪽 꼭짓점을 서로 떼어 놓음 → 이웃 상자와 같은 선분이라 표면이 닫힘 */
const MC_EDGE: [(usize, usize); 12] = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)];
const MC_CORNER: [(i64, i64, i64); 8] = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), (0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)];
// 면: 꼭짓점 4개(돌아가는 순서)와 그 사이 모서리 4개 (k번째 모서리 = 꼭짓점 k와 k+1 사이)
const MC_FACE: [([usize; 4], [usize; 4]); 6] = [
    ([0, 1, 2, 3], [0, 1, 2, 3]),
    ([4, 5, 6, 7], [4, 5, 6, 7]),
    ([0, 1, 5, 4], [0, 9, 4, 8]),
    ([3, 2, 6, 7], [2, 10, 6, 11]),
    ([0, 3, 7, 4], [3, 11, 7, 8]),
    ([1, 2, 6, 5], [1, 10, 5, 9]),
];

fn mc_tables() -> &'static Vec<Vec<[usize; 3]>> {
    static T: std::sync::OnceLock<Vec<Vec<[usize; 3]>>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        (0..256usize)
            .map(|case| {
                let ins = |k: usize| case >> k & 1 == 1;
                // 모서리마다 이어진 모서리 (최대 2개)
                let mut adj: Vec<Vec<usize>> = vec![Vec::new(); 12];
                for (cs, es) in MC_FACE.iter() {
                    let act: Vec<usize> = (0..4).filter(|&k| ins(cs[k]) != ins(cs[(k + 1) % 4])).collect();
                    let mut link = |a: usize, b: usize| {
                        adj[es[a]].push(es[b]);
                        adj[es[b]].push(es[a]);
                    };
                    if act.len() == 2 {
                        link(act[0], act[1]);
                    } else if act.len() == 4 {
                        // 안쪽 꼭짓점 k: 그 꼭짓점에 닿은 두 모서리 (k-1, k)를 잇기
                        for k in 0..4 {
                            if ins(cs[k]) {
                                link((k + 3) % 4, k);
                            }
                        }
                    }
                }
                let mut seen = [false; 12];
                let mut tris = Vec::new();
                for e0 in 0..12 {
                    if seen[e0] || adj[e0].len() != 2 {
                        continue;
                    }
                    let mut loop_ = vec![e0];
                    seen[e0] = true;
                    let (mut prev, mut cur) = (e0, adj[e0][0]);
                    while cur != e0 {
                        seen[cur] = true;
                        loop_.push(cur);
                        let nx = if adj[cur][0] != prev { adj[cur][0] } else { adj[cur][1] };
                        prev = cur;
                        cur = nx;
                        if loop_.len() > 12 {
                            break;
                        }
                    }
                    for k in 1..loop_.len().saturating_sub(1) {
                        tris.push([loop_[0], loop_[k], loop_[k + 1]]);
                    }
                }
                tris
            })
            .collect()
    })
}

/// get(x, y, z): 그 화소가 객체인가. 상자 (x0..x0+w, ...) 둘레 한 칸까지 (바깥은 배경)
pub fn surface(get: &dyn Fn(i64, i64, i64) -> bool, x0: i64, y0: i64, z0: i64, w: i64, h: i64, d: i64, sp: [f64; 3]) -> f64 {
    let tab = mc_tables();
    let mut area = 0f64;
    for z in z0 - 1..z0 + d {
        for y in y0 - 1..y0 + h {
            for x in x0 - 1..x0 + w {
                let mut case = 0usize;
                for (k, o) in MC_CORNER.iter().enumerate() {
                    if get(x + o.0, y + o.1, z + o.2) {
                        case |= 1 << k;
                    }
                }
                if case == 0 || case == 255 {
                    continue;
                }
                let pos = |e: usize| {
                    let (a, b) = MC_EDGE[e];
                    let (p, q) = (MC_CORNER[a], MC_CORNER[b]);
                    [(x as f64 + (p.0 + q.0) as f64 / 2.0) * sp[0], (y as f64 + (p.1 + q.1) as f64 / 2.0) * sp[1], (z as f64 + (p.2 + q.2) as f64 / 2.0) * sp[2]]
                };
                for t in &tab[case] {
                    let (a, b, c) = (pos(t[0]), pos(t[1]), pos(t[2]));
                    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                    let cx = u[1] * v[2] - u[2] * v[1];
                    let cy = u[2] * v[0] - u[0] * v[2];
                    let cz = u[0] * v[1] - u[1] * v[0];
                    area += 0.5 * (cx * cx + cy * cy + cz * cz).sqrt();
                }
            }
        }
    }
    area
}
