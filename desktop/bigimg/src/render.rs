//! 사진 → 출력 화소 계산 (자르기·회전·크기 변경)
//! 출력 화소 (u, v)의 가운데를 사진 좌표로 되돌려 그 자리의 값을 읽음 (지금 프로그램의 캔버스 변환과 같은 식)
//!   x = cx + cos(a)·(u − W/2)/fx − sin(a)·(v − H/2)/fy
//!   y = cy + sin(a)·(u − W/2)/fx + cos(a)·(v − H/2)/fy

use rayon::prelude::*;
use serde::Deserialize;

use crate::px::{Block, Px};
use crate::source::Source;
use crate::Error;

/// 출력 기하 (프로그램의 outGeom과 같은 값)
#[derive(Deserialize, Clone, Debug)]
pub struct Geom {
    pub cx: f64,
    pub cy: f64,
    /// 회전 (라디안, 자르기 상자가 시계 방향으로 돈 각도)
    pub a: f64,
    /// 회전 각도 (도)
    pub deg: f64,
    /// 출력 크기
    #[serde(rename = "W")]
    pub ow: f64,
    #[serde(rename = "H")]
    pub oh: f64,
    pub fx: f64,
    pub fy: f64,
    /// 자르기 영역 왼쪽 위 (정수, f = 1·회전 없음일 때 그대로 복사)
    pub x: i64,
    pub y: i64,
    /// 회전 보간: 부드럽게(true) / 픽셀 복제(false)
    #[serde(default = "yes")]
    pub rot_smooth: bool,
    /// 크기 변경 보간: 부드럽게(true) / 픽셀 복제(false)
    #[serde(default = "yes")]
    pub scale_smooth: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Copy, PartialEq)]
enum Kern {
    Nearest,
    Bilinear,
    Bicubic,
}

impl Geom {
    /// 화면 보기용 (회전 없는 사각 영역 → ow×oh)
    pub fn view(x0: f64, y0: f64, w: f64, h: f64, ow: usize, oh: usize) -> Geom {
        Geom {
            cx: x0 + w / 2.0,
            cy: y0 + h / 2.0,
            a: 0.0,
            deg: 0.0,
            ow: ow as f64,
            oh: oh as f64,
            fx: ow as f64 / w,
            fy: oh as f64 / h,
            x: x0.round() as i64,
            y: y0.round() as i64,
            rot_smooth: true,
            scale_smooth: true,
        }
    }
    fn right(&self) -> bool {
        let d = self.deg.rem_euclid(90.0);
        d.abs() < 1e-9 || (90.0 - d).abs() < 1e-9
    }
    /// 원본 픽셀을 그대로 옮기는 경우 (f = 1이고 90° 단위 회전)
    pub fn exact(&self) -> bool {
        (self.fx - 1.0).abs() < 1e-9 && (self.fy - 1.0).abs() < 1e-9 && self.right()
    }
}

/// 출력 영역 [i0, i0+iw) × [j0, j0+ih) (배율 rs의 출력 화소)을 계산. 결과는 원래 깊이
pub fn render<T: Px>(src: &Source, g: &Geom, rs: f64, i0: usize, j0: usize, iw: usize, ih: usize) -> Result<Block<T>, Error> {
    let bands = src.bands;
    let mut out = Block::<T>::new(iw, ih, bands);
    if iw == 0 || ih == 0 {
        return Ok(out);
    }
    let (w, h) = (src.w as f64, src.h as f64);
    // 1) 회전 없는 원래 크기: 그대로 복사 (무손실)
    if rs == 1.0 && g.exact() && g.deg.rem_euclid(360.0).abs() < 1e-9 {
        return src.read_l0::<T>(g.x + i0 as i64, g.y + j0 as i64, iw, ih);
    }
    // 출력 화소 하나가 덮는 사진 화소 수
    let foot = 1.0 / (rs * g.fx.min(g.fy));
    // 줄인 미리보기(rs < 1)는 실제 출력을 부드럽게 줄인 모습과 같게 항상 부드럽게 (출력 1 px이 사진 1 px 이상을 덮을 때)
    let smooth = if rs < 1.0 - 1e-9 && foot >= 1.0 {
        true
    } else if g.right() && (g.fx - 1.0).abs() < 1e-9 {
        false
    } else {
        g.rot_smooth && !g.right() || g.scale_smooth && (g.fx - 1.0).abs() > 1e-9
    };
    let nl = src.n_levels();
    let l = if smooth && foot > 1.0 { (foot.log2().floor() as usize).min(nl - 1) } else { 0 };
    let (lw, lh) = src.level_dims(l);
    let (sx, sy) = (lw as f64 / w, lh as f64 / h);
    let foot_l = foot * sx;
    let kern = if !smooth {
        Kern::Nearest
    } else if foot_l < 0.999 {
        Kern::Bicubic
    } else {
        Kern::Bilinear
    };
    // 2×2 나눠 읽기 (줄일 때 계단 현상 줄임)
    let ss = if kern == Kern::Bilinear && foot_l > 1.2 { 2 } else { 1 };
    let (ca, sa) = (g.a.cos(), g.a.sin());
    let map = |u: f64, v: f64| -> (f64, f64) {
        let du = (u - g.ow / 2.0) / g.fx;
        let dv = (v - g.oh / 2.0) / g.fy;
        (g.cx + ca * du - sa * dv, g.cy + sa * du + ca * dv)
    };
    // 필요한 사진 영역 (단계 좌표)
    let corners = [
        map(i0 as f64 / rs, j0 as f64 / rs),
        map((i0 + iw) as f64 / rs, j0 as f64 / rs),
        map(i0 as f64 / rs, (j0 + ih) as f64 / rs),
        map((i0 + iw) as f64 / rs, (j0 + ih) as f64 / rs),
    ];
    let pad = 3.0;
    let mx0 = corners.iter().map(|c| c.0).fold(f64::MAX, f64::min) * sx - pad;
    let mx1 = corners.iter().map(|c| c.0).fold(f64::MIN, f64::max) * sx + pad;
    let my0 = corners.iter().map(|c| c.1).fold(f64::MAX, f64::min) * sy - pad;
    let my1 = corners.iter().map(|c| c.1).fold(f64::MIN, f64::max) * sy + pad;
    let rx0 = (mx0.floor() as i64).clamp(0, lw as i64);
    let ry0 = (my0.floor() as i64).clamp(0, lh as i64);
    let rx1 = (mx1.ceil() as i64).clamp(0, lw as i64);
    let ry1 = (my1.ceil() as i64).clamp(0, lh as i64);
    if rx1 <= rx0 || ry1 <= ry0 {
        return Ok(out);
    }
    let reg = src.read::<T>(l, rx0, ry0, (rx1 - rx0) as usize, (ry1 - ry0) as usize)?;
    let (rw, rh) = (reg.w as i64, reg.h as i64);
    let (lwi, lhi) = (lw as i64, lh as i64);
    // 단계 화소 (xi, yi)의 값 (사진 안이면 가장자리로 붙임)
    let get = |xi: i64, yi: i64, b: usize| -> f32 {
        let xc = xi.clamp(0, lwi - 1) - rx0;
        let yc = yi.clamp(0, lhi - 1) - ry0;
        let xc = xc.clamp(0, rw - 1);
        let yc = yc.clamp(0, rh - 1);
        reg.data[((yc * rw + xc) as usize) * bands + b].f()
    };
    // 확대 보간: Mitchell–Netravali (B = C = 1/3). 브라우저 캔버스의 고품질 확대와 같은 필터라 일반 사진 결과와 거의 같음
    let bc = |x: f64| -> f64 {
        const B: f64 = 1.0 / 3.0;
        const C: f64 = 1.0 / 3.0;
        let x = x.abs();
        if x < 1.0 {
            ((12.0 - 9.0 * B - 6.0 * C) * x * x * x + (-18.0 + 12.0 * B + 6.0 * C) * x * x + (6.0 - 2.0 * B)) / 6.0
        } else if x < 2.0 {
            ((-B - 6.0 * C) * x * x * x + (6.0 * B + 30.0 * C) * x * x + (-12.0 * B - 48.0 * C) * x + (8.0 * B + 24.0 * C)) / 6.0
        } else {
            0.0
        }
    };
    let cub = |t: f64| -> [f64; 4] { [bc(1.0 + t), bc(t), bc(1.0 - t), bc(2.0 - t)] };
    out.data.par_chunks_mut(iw * bands).enumerate().for_each(|(jj, row)| {
        let mut acc = [0f32; 4];
        for ii in 0..iw {
            acc[0] = 0.0;
            acc[1] = 0.0;
            acc[2] = 0.0;
            let mut inside = 0u32;
            for sj in 0..ss {
                for si in 0..ss {
                    let u = (i0 + ii) as f64 / rs + (si as f64 + 0.5) / (ss as f64 * rs);
                    let v = (j0 + jj) as f64 / rs + (sj as f64 + 0.5) / (ss as f64 * rs);
                    let (x, y) = map(u, v);
                    // 사진 밖이면 검은색 (지금 프로그램처럼)
                    if x < 0.0 || y < 0.0 || x >= w || y >= h {
                        continue;
                    }
                    inside += 1;
                    let xs = x * sx - 0.5;
                    let ys = y * sy - 0.5;
                    match kern {
                        Kern::Nearest => {
                            let xi = (x * sx).floor() as i64;
                            let yi = (y * sy).floor() as i64;
                            for b in 0..bands {
                                acc[b] += get(xi, yi, b);
                            }
                        }
                        Kern::Bilinear => {
                            let xf = xs.floor();
                            let yf = ys.floor();
                            let (tx, ty) = ((xs - xf) as f32, (ys - yf) as f32);
                            let (xi, yi) = (xf as i64, yf as i64);
                            for b in 0..bands {
                                let a = get(xi, yi, b) * (1.0 - tx) + get(xi + 1, yi, b) * tx;
                                let c = get(xi, yi + 1, b) * (1.0 - tx) + get(xi + 1, yi + 1, b) * tx;
                                acc[b] += a * (1.0 - ty) + c * ty;
                            }
                        }
                        Kern::Bicubic => {
                            let xf = xs.floor();
                            let yf = ys.floor();
                            let wx = cub(xs - xf);
                            let wy = cub(ys - yf);
                            let (xi, yi) = (xf as i64, yf as i64);
                            for b in 0..bands {
                                let mut s = 0.0f64;
                                for (m, wyv) in wy.iter().enumerate() {
                                    let mut r = 0.0f64;
                                    for (n, wxv) in wx.iter().enumerate() {
                                        r += get(xi - 1 + n as i64, yi - 1 + m as i64, b) as f64 * wxv;
                                    }
                                    s += r * wyv;
                                }
                                acc[b] += s as f32;
                            }
                        }
                    }
                }
            }
            let k = (ss * ss) as f32;
            for b in 0..bands {
                // 사진 밖 부분은 0(검은색)으로 섞임
                row[ii * bands + b] = if inside == 0 { T::default() } else { T::from_f(acc[b] / k) };
            }
        }
    });
    Ok(out)
}
