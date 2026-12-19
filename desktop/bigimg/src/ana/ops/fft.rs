//! FFT 도우미: 2D·3D 실수 FFT (가로는 실수→복소, 나머지 축은 복소), 위상 상관(이동량 찾기)

use std::sync::Arc;

use rayon::prelude::*;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use rustfft::num_complex::Complex32;
use rustfft::{Fft, FftPlanner};

/// n 이상이면서 2·3·5·7로만 나뉘는 가장 작은 수 (FFT가 빠른 크기)
pub fn good_size(n: usize) -> usize {
    let mut m = n.max(1);
    loop {
        let mut k = m;
        for p in [2, 3, 5, 7] {
            while k % p == 0 {
                k /= p;
            }
        }
        if k == 1 {
            return m;
        }
        m += 1;
    }
}

pub struct Fft3 {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub cx: usize,
    r2c: Arc<dyn RealToComplex<f32>>,
    c2r: Arc<dyn ComplexToReal<f32>>,
    fy: Arc<dyn Fft<f32>>,
    fyi: Arc<dyn Fft<f32>>,
    fz: Arc<dyn Fft<f32>>,
    fzi: Arc<dyn Fft<f32>>,
}

impl Fft3 {
    pub fn new(nx: usize, ny: usize, nz: usize) -> Fft3 {
        let mut rp = RealFftPlanner::<f32>::new();
        let mut cp = FftPlanner::<f32>::new();
        Fft3 {
            nx,
            ny,
            nz,
            cx: nx / 2 + 1,
            r2c: rp.plan_fft_forward(nx),
            c2r: rp.plan_fft_inverse(nx),
            fy: cp.plan_fft_forward(ny),
            fyi: cp.plan_fft_inverse(ny),
            fz: cp.plan_fft_forward(nz.max(1)),
            fzi: cp.plan_fft_inverse(nz.max(1)),
        }
    }

    /// 실수 (nz×ny×nx) → 스펙트럼 (nz×ny×cx)
    pub fn forward(&self, real: &[f32]) -> Vec<Complex32> {
        let (nx, ny, nz, cx) = (self.nx, self.ny, self.nz, self.cx);
        let mut spec = vec![Complex32::new(0.0, 0.0); nz * ny * cx];
        spec.par_chunks_mut(cx).zip(real.par_chunks(nx)).for_each_init(
            || (self.r2c.make_input_vec(), self.r2c.make_scratch_vec()),
            |(inb, scr), (out, row)| {
                inb.copy_from_slice(row);
                let _ = self.r2c.process_with_scratch(inb, out, scr);
            },
        );
        self.axes(&mut spec, false);
        spec
    }

    /// 스펙트럼 → 실수 (정규화 포함). spec은 바뀜
    pub fn inverse(&self, spec: &mut [Complex32]) -> Vec<f32> {
        let (nx, ny, nz, cx) = (self.nx, self.ny, self.nz, self.cx);
        self.axes(spec, true);
        let norm = 1.0 / (nx * ny * nz) as f32;
        let mut real = vec![0f32; nz * ny * nx];
        real.par_chunks_mut(nx).zip(spec.par_chunks_mut(cx)).for_each_init(
            || self.c2r.make_scratch_vec(),
            |scr, (out, row)| {
                row[0].im = 0.0;
                if nx % 2 == 0 {
                    row[cx - 1].im = 0.0;
                }
                let _ = self.c2r.process_with_scratch(row, out, scr);
                out.iter_mut().for_each(|v| *v *= norm);
            },
        );
        real
    }

    /// Y축·Z축 복소 FFT (inv면 역방향, Z 먼저)
    fn axes(&self, spec: &mut [Complex32], inv: bool) {
        let (ny, nz, cx) = (self.ny, self.nz, self.cx);
        let fy = if inv { &self.fyi } else { &self.fy };
        let fz = if inv { &self.fzi } else { &self.fz };
        let do_y = |spec: &mut [Complex32]| {
            // 면마다(z) 세로줄 FFT
            spec.par_chunks_mut(ny * cx).for_each(|pl| {
                let mut buf = vec![Complex32::new(0.0, 0.0); ny];
                let mut scr = vec![Complex32::new(0.0, 0.0); fy.get_inplace_scratch_len()];
                for x in 0..cx {
                    for y in 0..ny {
                        buf[y] = pl[y * cx + x];
                    }
                    fy.process_with_scratch(&mut buf, &mut scr);
                    for y in 0..ny {
                        pl[y * cx + x] = buf[y];
                    }
                }
            });
        };
        let do_z = |spec: &mut [Complex32]| {
            if nz < 2 {
                return;
            }
            let plane = ny * cx;
            // 세로 줄(y)마다 묶어서 병렬
            let ptr = SendPtr(spec.as_mut_ptr());
            (0..ny).into_par_iter().for_each(|y| {
                let p = ptr;
                let mut buf = vec![Complex32::new(0.0, 0.0); nz];
                let mut scr = vec![Complex32::new(0.0, 0.0); fz.get_inplace_scratch_len()];
                for x in 0..cx {
                    let base = y * cx + x;
                    // 서로 다른 (y, x) 줄만 건드리므로 안전
                    unsafe {
                        for z in 0..nz {
                            buf[z] = *p.0.add(z * plane + base);
                        }
                        fz.process_with_scratch(&mut buf, &mut scr);
                        for z in 0..nz {
                            *p.0.add(z * plane + base) = buf[z];
                        }
                    }
                }
            });
        };
        if inv {
            do_z(spec);
            do_y(spec);
        } else {
            do_y(spec);
            do_z(spec);
        }
    }
}

#[derive(Clone, Copy)]
struct SendPtr(*mut Complex32);
unsafe impl Send for SendPtr {}
unsafe impl Sync for SendPtr {}

/// 위상 상관 표면 (원점 = 이동 0, 감싸는 순서). 창 적용·평균 빼기 포함
pub fn phase_surface(a: &[f32], b: &[f32], w: usize, h: usize) -> Vec<f32> {
    let f = Fft3::new(w, h, 1);
    let win = |v: &[f32]| -> Vec<f32> {
        let mean = v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64;
        let mut o = vec![0f32; w * h];
        for y in 0..h {
            let wy = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * (y as f64 + 0.5) / h as f64).cos();
            for x in 0..w {
                let wx = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * (x as f64 + 0.5) / w as f64).cos();
                o[y * w + x] = ((v[y * w + x] as f64 - mean) * wx * wy) as f32;
            }
        }
        o
    };
    let fa = f.forward(&win(a));
    let fb = f.forward(&win(b));
    let mut r: Vec<Complex32> = fa.iter().zip(fb.iter()).map(|(x, y)| { let c = x * y.conj(); let m = c.norm(); if m > 1e-20 { c / m } else { Complex32::new(0.0, 0.0) } }).collect();
    f.inverse(&mut r)
}

/// 위상 상관: b를 (dx, dy)만큼 옮기면 a와 겹침 (a(x) ≈ b(x − d)). 반환 (dx, dy, 정규화 최고값)
/// up: 소수점 정밀도 배수 (1이면 정수, 20이면 0.05 px)
pub fn phase_corr(a: &[f32], b: &[f32], w: usize, h: usize, up: usize) -> (f64, f64, f64) {
    let f = Fft3::new(w, h, 1);
    // 해닝 창으로 가장자리 영향 줄임
    let win = |v: &[f32]| -> Vec<f32> {
        let mean = v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64;
        let mut o = vec![0f32; w * h];
        for y in 0..h {
            let wy = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * (y as f64 + 0.5) / h as f64).cos();
            for x in 0..w {
                let wx = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * (x as f64 + 0.5) / w as f64).cos();
                o[y * w + x] = ((v[y * w + x] as f64 - mean) * wx * wy) as f32;
            }
        }
        o
    };
    let fa = f.forward(&win(a));
    let fb = f.forward(&win(b));
    let mut r: Vec<Complex32> = fa
        .iter()
        .zip(fb.iter())
        .map(|(x, y)| {
            let c = x * y.conj();
            let m = c.norm();
            if m > 1e-20 {
                c / m
            } else {
                Complex32::new(0.0, 0.0)
            }
        })
        .collect();
    let rr = r.clone();
    let corr = f.inverse(&mut r);
    let (mut bi, mut bv) = (0usize, f32::MIN);
    for (i, &v) in corr.iter().enumerate() {
        if v > bv {
            bv = v;
            bi = i;
        }
    }
    let (px, py) = ((bi % w) as f64, (bi / w) as f64);
    let wrap = |v: f64, n: usize| if v > (n / 2) as f64 { v - n as f64 } else { v };
    let (mut dx, mut dy) = (wrap(px, w), wrap(py, h));
    if up > 1 {
        let (sx, sy) = refine(&rr, w, h, dx, dy, up);
        dx = sx;
        dy = sy;
    }
    (dx, dy, bv as f64)
}

/// 정수 최고점 주변 1.5 px를 1/up 간격으로 역DFT해서 소수점 위치 (Guizar-Sicairos 방식)
fn refine(r: &[Complex32], w: usize, h: usize, dx: f64, dy: f64, up: usize) -> (f64, f64) {
    let cx = w / 2 + 1;
    let n = (1.5 * up as f64).ceil() as usize * 2 + 1;
    let half = (n / 2) as f64;
    let tau = 2.0 * std::f64::consts::PI;
    // 가로 주파수: 실수 FFT 절반만 있으므로 켤레 대칭으로 전체를 만들어 계산
    let fxs: Vec<(usize, f64, bool)> = (0..w)
        .map(|k| {
            let fk = if k <= w / 2 { k as f64 } else { k as f64 - w as f64 };
            if k < cx {
                (k, fk, false)
            } else {
                (w - k, fk, true)
            }
        })
        .collect();
    let fy = |k: usize| if k <= h / 2 { k as f64 } else { k as f64 - h as f64 };
    // T[y][v] = Σ_x R[y][x] e^{i2π fx (dx + (v-half)/up)/w}
    let sxs: Vec<f64> = (0..n).map(|v| dx + (v as f64 - half) / up as f64).collect();
    let sys: Vec<f64> = (0..n).map(|u| dy + (u as f64 - half) / up as f64).collect();
    // 지수 표를 미리 만들어 둠
    let ex: Vec<(f64, f64)> = sxs.iter().flat_map(|&sx| fxs.iter().map(move |&(_, fk, _)| { let (s, c) = (tau * fk * sx / w as f64).sin_cos(); (c, s) })).collect();
    let ey: Vec<(f64, f64)> = sys.iter().flat_map(|&sy| (0..h).map(move |y| { let (s, c) = (tau * fy(y) * sy / h as f64).sin_cos(); (c, s) })).collect();
    let mut t = vec![(0f64, 0f64); h * n];
    t.par_chunks_mut(n).enumerate().for_each(|(y, row)| {
        let yy = (h - y) % h;
        let vals: Vec<(f64, f64)> = fxs
            .iter()
            .map(|&(k, _, conj)| if conj { let c = r[yy * cx + k]; (c.re as f64, -(c.im as f64)) } else { let c = r[y * cx + k]; (c.re as f64, c.im as f64) })
            .collect();
        for v in 0..n {
            let e = &ex[v * w..(v + 1) * w];
            let (mut re, mut im) = (0f64, 0f64);
            for (q, &(cre, cim)) in vals.iter().enumerate() {
                let (co, s) = e[q];
                re += cre * co - cim * s;
                im += cre * s + cim * co;
            }
            row[v] = (re, im);
        }
    });
    let mut best = (0usize, 0usize, f64::MIN);
    for u in 0..n {
        let e = &ey[u * h..(u + 1) * h];
        for v in 0..n {
            let mut re = 0f64;
            for y in 0..h {
                let (co, s) = e[y];
                let (a, b) = t[y * n + v];
                re += a * co - b * s;
            }
            if re > best.2 {
                best = (u, v, re);
            }
        }
    }
    (sxs[best.1], sys[best.0])
}
