//! Deconvolution: 이론 PSF(광시야/공초점, 스칼라 회절 모델) + Richardson–Lucy
//! - PSF(r, z) = |∫₀¹ J0(k·NA·r·ρ) · exp(i·k·z·√(n² − NA²ρ²)) · ρ dρ|²  (k = 2π/λ, 담금액과 시료 굴절률이 같다고 봄)
//! - 공초점은 들뜸 PSF × 방출 PSF (핀홀이 아주 작다고 봄)
//! - 큰 사진은 XY를 조각으로 나눠 계산(가장자리는 거울 반사로 채움), Z는 한꺼번에

use std::sync::Arc;

use rustfft::num_complex::Complex32;
use serde_json::{json, Value};

use super::fft::{good_size, Fft3};
use super::{derive, out_dtype, pb, pf, ps, pu, pvec, reflecti};
use crate::ana::meta::P;
use crate::ana::{Ana, Ctx, Item};
use crate::Error;

/// 베셀 함수 J0 (Numerical Recipes 근사, 오차 ~1e-8)
pub fn j0(x: f64) -> f64 {
    let ax = x.abs();
    if ax < 8.0 {
        let y = x * x;
        let a1 = 57568490574.0 + y * (-13362590354.0 + y * (651619640.7 + y * (-11214424.18 + y * (77392.33017 + y * (-184.9052456)))));
        let a2 = 57568490411.0 + y * (1029532985.0 + y * (9494680.718 + y * (59272.64853 + y * (267.8532712 + y))));
        a1 / a2
    } else {
        let z = 8.0 / ax;
        let y = z * z;
        let xx = ax - 0.785398164;
        let a1 = 1.0 + y * (-0.1098628627e-2 + y * (0.2734510407e-4 + y * (-0.2073370639e-5 + y * 0.2093887211e-6)));
        let a2 = -0.1562499995e-1 + y * (0.1430488765e-3 + y * (-0.6911147651e-5 + y * (0.7621095161e-6 - y * 0.934935152e-7)));
        (0.636619772 / ax).sqrt() * (xx.cos() * a1 - z * xx.sin() * a2)
    }
}

/// 광시야 PSF 세기 (정규화 전): r, z (µm), na, n(굴절률), lam (µm)
pub fn psf_point(r: f64, z: f64, na: f64, n: f64, lam: f64, nq: usize) -> f64 {
    let k = 2.0 * std::f64::consts::PI / lam;
    let na = na.min(n * 0.999);
    // 심프슨 적분
    let m = nq + nq % 2;
    let h = 1.0 / m as f64;
    let (mut re, mut im) = (0f64, 0f64);
    for i in 0..=m {
        let rho = i as f64 * h;
        let w = if i == 0 || i == m { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
        let b = j0(k * na * r * rho);
        let ph = k * z * (n * n - na * na * rho * rho).sqrt();
        re += w * b * ph.cos() * rho;
        im += w * b * ph.sin() * rho;
    }
    re *= h / 3.0;
    im *= h / 3.0;
    re * re + im * im
}

pub struct PsfOpt {
    pub na: f64,
    pub n: f64,
    pub em: f64,
    pub ex: f64,
    pub confocal: bool,
    pub dx: f64,
    pub dz: f64,
    pub hx: usize,
    pub hz: usize,
}

/// 3D PSF (크기 (2hz+1)×(2hx+1)×(2hx+1), 합 1). 화소 안 3×3 점 평균
pub fn make_psf(o: &PsfOpt) -> Vec<f32> {
    let (nx, nz) = (2 * o.hx + 1, 2 * o.hz + 1);
    let rmax = (o.hx as f64 * 1.5 + 2.0) * o.dx;
    let dr = o.dx / 8.0;
    let nr = (rmax / dr).ceil() as usize + 2;
    let mut psf = vec![0f32; nz * nx * nx];
    let one = |lam: f64, z: f64| -> Vec<f64> { (0..nr).map(|i| psf_point(i as f64 * dr, z, o.na, o.n, lam, 400)).collect() };
    for kz in 0..nz {
        let z = (kz as f64 - o.hz as f64) * o.dz;
        let em = one(o.em, z);
        let ex = if o.confocal { Some(one(if o.ex > 0.0 { o.ex } else { o.em * 0.9 }, z)) } else { None };
        let prof = |r: f64| -> f64 {
            let f = r / dr;
            let i = f.floor() as usize;
            if i + 1 >= nr {
                return 0.0;
            }
            let t = f - i as f64;
            let a = em[i] * (1.0 - t) + em[i + 1] * t;
            match &ex {
                Some(e) => a * (e[i] * (1.0 - t) + e[i + 1] * t),
                None => a,
            }
        };
        for y in 0..nx {
            for x in 0..nx {
                let mut s = 0f64;
                for sy in 0..3 {
                    for sx in 0..3 {
                        let xx = (x as f64 - o.hx as f64 + (sx as f64 - 1.0) / 3.0) * o.dx;
                        let yy = (y as f64 - o.hx as f64 + (sy as f64 - 1.0) / 3.0) * o.dx;
                        s += prof((xx * xx + yy * yy).sqrt());
                    }
                }
                psf[(kz * nx + y) * nx + x] = (s / 9.0) as f32;
            }
        }
    }
    let sum: f64 = psf.iter().map(|&v| v as f64).sum();
    psf.iter_mut().for_each(|v| *v = (*v as f64 / sum) as f32);
    psf
}

/// 크기 결정: 가로 반폭은 초점면 PSF의 1/1000 지점까지 (최대 64), Z 반폭은 스택 깊이까지 (최대 64)
/// Z 반폭은 축 방향 FWHM(≈ 2nλ/NA²)의 4배까지 (스택 깊이·32장 이내) — 그보다 먼 면은 가로 창 안에 남는 빛이 적음
pub fn psf_extent(na: f64, n: f64, em: f64, dx: f64, dz: f64, nz_img: usize) -> (usize, usize) {
    let airy = 0.61 * em / na.max(0.05); // µm
    let hx = ((airy * 4.0) / dx).ceil().clamp(3.0, 64.0) as usize;
    let fz = 2.0 * n.max(1.0) * em / (na * na).max(1e-3); // µm
    let hz = if nz_img > 1 && dz > 0.0 { ((4.0 * fz / dz).ceil() as usize).clamp(2, 32).min(nz_img - 1) } else { 0 };
    (hx, hz)
}

fn opts_for(it: &Item, p: &Value, c: usize) -> Result<PsfOpt, Error> {
    let m = &it.meta;
    let dx = if pf(p, "dx", 0.0) > 0.0 { pf(p, "dx", 0.0) } else { m.sx };
    if dx <= 0.0 {
        return Err(Error::msg("화소 크기(µm)를 알아야 PSF를 만들 수 있음 — 화소 크기를 입력하세요"));
    }
    let dz = if pf(p, "dz", 0.0) > 0.0 { pf(p, "dz", 0.0) } else { m.sz };
    let na = if pf(p, "na", 0.0) > 0.0 { pf(p, "na", 0.0) } else { m.na };
    if na <= 0.0 {
        return Err(Error::msg("대물렌즈 NA를 입력하세요"));
    }
    let n = if pf(p, "ri", 0.0) > 0.9 { pf(p, "ri", 0.0) } else if m.ri > 0.9 { m.ri } else if na > 1.0 { 1.518 } else { 1.0 };
    if na >= n {
        return Err(Error::msg(format!("NA({})는 굴절률({})보다 작아야 함", na, n)));
    }
    let ems = pvec(p, "em");
    let em = ems.get(c).copied().filter(|&v| v > 200.0).unwrap_or_else(|| { let e = m.chans[c].em; if e > 200.0 { e } else { 520.0 } });
    let exs = pvec(p, "ex");
    let ex = exs.get(c).copied().filter(|&v| v > 200.0).unwrap_or(m.chans[c].ex);
    let confocal = match ps(p, "scope", "auto") {
        "confocal" => true,
        "widefield" => false,
        _ => m.scope == "confocal",
    };
    let nz_img = if ps(p, "dims", "auto") == "2d" { 1 } else { m.dims.z };
    let (hx, hz) = psf_extent(na, n, em / 1000.0, dx, dz, nz_img);
    let hx = if pu(p, "hx", 0) > 0 { pu(p, "hx", 0) } else { hx };
    Ok(PsfOpt { na, n, em: em / 1000.0, ex: ex / 1000.0, confocal, dx, dz: if dz > 0.0 { dz } else { 1.0 }, hx, hz })
}

/// PSF 미리보기 정보 (화면): 반폭, 초점면 FWHM 등
pub fn psf_info(a: &Value) -> Result<Value, Error> {
    let o = PsfOpt { na: pf(a, "na", 1.4), n: pf(a, "ri", 1.518), em: pf(a, "em", 520.0) / 1000.0, ex: pf(a, "ex", 0.0) / 1000.0, confocal: pb(a, "confocal", false), dx: pf(a, "dx", 0.1), dz: pf(a, "dz", 0.2), hx: pu(a, "hx", 16), hz: pu(a, "hz", 0) };
    let psf = make_psf(&o);
    let n = 2 * o.hx + 1;
    let c = (o.hz * n + o.hx) * n;
    let row: Vec<f32> = psf[c..c + n].to_vec();
    let mx = row.iter().cloned().fold(0f32, f32::max);
    let half = mx / 2.0;
    let mut w = 0.0;
    for i in o.hx..n - 1 {
        if row[i] >= half && row[i + 1] < half {
            w = (i - o.hx) as f64 + (row[i] - half) as f64 / (row[i] - row[i + 1]) as f64;
            break;
        }
    }
    let zprof: Vec<f32> = (0..2 * o.hz + 1).map(|z| psf[(z * n + o.hx) * n + o.hx] / psf[c + o.hx]).collect();
    let mut out = json!({"row": row, "fwhm_um": 2.0 * w * o.dx, "airy_um": 0.61 * o.em / o.na, "zprof": zprof});
    if pb(a, "full", false) {
        out["psf"] = json!(psf);
        out["shape"] = json!([2 * o.hz + 1, n, n]);
    }
    Ok(out)
}

/// Richardson–Lucy (볼륨 하나, 이미 채워진 패딩 크기). psf_otf: 이 크기의 OTF
fn rl(f: &Fft3, data: &[f32], mask: &[bool], otf: &[Complex32], iters: usize, ctx: &Ctx, prog: &dyn Fn(f64)) -> Result<Vec<f32>, Error> {
    let cnt = mask.iter().filter(|&&m| m).count().max(1);
    let mean = (data.iter().zip(mask.iter()).filter(|x| *x.1).map(|(&v, _)| v.max(0.0) as f64).sum::<f64>() / cnt as f64).max(1e-6) as f32;
    // 채운 영역 밖은 늘 0 (선형 합성곱)
    let mut u: Vec<f32> = mask.iter().map(|&m| if m { mean } else { 0.0 }).collect();
    for k in 0..iters {
        ctx.check()?;
        let mut s = f.forward(&u);
        s.iter_mut().zip(otf.iter()).for_each(|(a, b)| *a *= b);
        let est = f.inverse(&mut s);
        let ratio: Vec<f32> = data.iter().zip(est.iter()).map(|(&d, &e)| if e > 1e-12 { d.max(0.0) / e } else { 0.0 }).collect();
        let mut s2 = f.forward(&ratio);
        s2.iter_mut().zip(otf.iter()).for_each(|(a, b)| *a *= b.conj());
        let corr = f.inverse(&mut s2);
        u.iter_mut().zip(corr.iter()).zip(mask.iter()).for_each(|((a, &c), &m)| *a = if m { (*a * c).max(0.0) } else { 0.0 });
        prog((k + 1) as f64 / iters as f64);
    }
    Ok(u)
}

/// PSF를 패딩 크기에 원점 중심으로 놓고 FFT
fn otf_of(f: &Fft3, psf: &[f32], hx: usize, hz: usize) -> Vec<Complex32> {
    let (nx, ny, nz) = (f.nx, f.ny, f.nz);
    let pw = 2 * hx + 1;
    let pz = 2 * hz + 1;
    let mut big = vec![0f32; nx * ny * nz];
    for z in 0..pz {
        let zz = (z as isize - hz as isize).rem_euclid(nz as isize) as usize;
        for y in 0..pw {
            let yy = (y as isize - hx as isize).rem_euclid(ny as isize) as usize;
            for x in 0..pw {
                let xx = (x as isize - hx as isize).rem_euclid(nx as isize) as usize;
                big[(zz * ny + yy) * nx + xx] += psf[(z * pw + y) * pw + x];
            }
        }
    }
    f.forward(&big)
}

/// Deconvolution: iters, na, ri, em[](nm, 채널별), ex[], scope(auto·widefield·confocal), dims(auto·2d), tile(조각 크기, 0 = 한 번에), pad(reflect·zero)
pub fn decon(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let iters = pu(p, "iters", 20).clamp(1, 500);
    let two_d = ps(p, "dims", "auto") == "2d" || d.z == 1;
    let zero_pad = ps(p, "pad", "reflect") == "zero";
    let mut meta = derive(it, "decon", p);
    meta.dtype = out_dtype(p, it.meta.dtype, "f32");
    // 채널마다 PSF
    let mut psfs = Vec::new();
    for c in 0..d.c {
        let mut o = opts_for(it, p, c)?;
        if two_d {
            o.hz = 0;
        }
        let full = make_psf(&o);
        psfs.push((full, o.hx, o.hz));
    }
    if let Some(h) = meta.hist.last_mut() {
        let o = opts_for(it, p, 0)?;
        h["psf"] = json!({"na": o.na, "ri": o.n, "em_nm": (0..d.c).map(|c| opts_for(it, p, c).map(|o| o.em * 1000.0).unwrap_or(0.0)).collect::<Vec<_>>(), "scope": if o.confocal { "confocal" } else { "widefield" }, "dx": o.dx, "dz": o.dz});
    }
    // (m, t, c)마다 볼륨 하나를 조각으로 풀어 결과를 바로 씀
    let (w, h, nz) = (d.x, d.y, if two_d { 1 } else { d.z });
    let tile_req = pu(p, "tile", 0);
    let total_vol = d.m * d.t * d.c * if two_d { d.z } else { 1 };
    let mut done_vol = 0usize;
    let wr = ana.writer(meta.dims, meta.dtype)?;
    for m in 0..d.m {
        for t in 0..d.t {
            for c in 0..d.c {
                let zs: Vec<Vec<usize>> = if two_d { (0..d.z).map(|z| vec![z]).collect() } else { vec![(0..d.z).collect()] };
                for zl in zs {
                    ctx.check()?;
                    let (psf, hx, hz) = &psfs[c];
                    let vol: Vec<Arc<Vec<f32>>> = zl.iter().map(|&z| ana.plane(it, P::new(m, t, z, c))).collect::<Result<_, _>>()?;
                    let k = done_vol;
                    let out = decon_volume(&vol, w, h, nz, psf, *hx, *hz, iters, tile_req, zero_pad, ctx, &|f| (ctx.progress)((k as f64 + f) / total_vol as f64))?;
                    for (i, &z) in zl.iter().enumerate() {
                        wr.put(P::new(m, t, z, c), &out[i])?;
                    }
                    done_vol += 1;
                }
            }
        }
    }
    ana.finish(wr, meta, &it.file)
}

/// 볼륨 하나 (면 목록) → 복원된 면 목록
#[allow(clippy::too_many_arguments)]
fn decon_volume(vol: &[Arc<Vec<f32>>], w: usize, h: usize, nz: usize, psf: &[f32], hx: usize, hz: usize, iters: usize, tile_req: usize, zero_pad: bool, ctx: &Ctx, prog: &dyn Fn(f64)) -> Result<Vec<Vec<f32>>, Error> {
    // 여백: 가로 hx, Z hz (선형 합성곱이 되도록)
    let mz = hz;
    let pz = if nz > 1 { good_size(nz + 2 * mz) } else { 1 };
    // 조각 크기: 패딩 포함 화소 수가 약 2400만 이하
    let budget = 24_000_000usize;
    let mut tile = if tile_req > 0 { tile_req } else { ((budget / pz) as f64).sqrt() as usize - 2 * hx };
    tile = tile.clamp(64, w.max(h));
    let (tw, th) = (tile.min(w), tile.min(h));
    let nxp = good_size(tw + 2 * hx);
    let nyp = good_size(th + 2 * hx);
    let f = Fft3::new(nxp, nyp, pz);
    let otf = otf_of(&f, psf, hx, hz);
    let mut out = vec![vec![0f32; w * h]; nz];
    let ntx = w.div_ceil(tw);
    let nty = h.div_ceil(th);
    let ntiles = ntx * nty;
    for ty in 0..nty {
        for tx in 0..ntx {
            ctx.check()?;
            let (x0, y0) = (tx * tw, ty * th);
            let (cw, ch) = (tw.min(w - x0), th.min(h - y0));
            // 패딩한 볼륨: 조각 + 주변(실제 이웃 화소, 사진 밖은 거울 반사 또는 0)
            let ox = x0 as isize - hx as isize;
            let oy = y0 as isize - hx as isize;
            let oz = -(mz as isize);
            let mut data = vec![0f32; nxp * nyp * pz];
            let mut mask = vec![false; nxp * nyp * pz];
            for z in 0..pz {
                let zi = oz + z as isize;
                let zz = if nz == 1 {
                    Some(0)
                } else if zero_pad {
                    if zi >= 0 && zi < nz as isize { Some(zi as usize) } else { None }
                } else if z < nz + 2 * mz {
                    Some(reflecti(zi, nz))
                } else {
                    None
                };
                let Some(zz) = zz else { continue };
                let src = &vol[zz];
                for y in 0..nyp {
                    let yi = oy + y as isize;
                    if y >= th + 2 * hx && !zero_pad {
                        continue;
                    }
                    let yy = if zero_pad {
                        if yi < 0 || yi >= h as isize {
                            continue;
                        }
                        yi as usize
                    } else {
                        reflecti(yi, h)
                    };
                    let row = &src[yy * w..(yy + 1) * w];
                    let base = (z * nyp + y) * nxp;
                    for x in 0..nxp {
                        if x >= tw + 2 * hx && !zero_pad {
                            break;
                        }
                        let xi = ox + x as isize;
                        if zero_pad {
                            if xi >= 0 && xi < w as isize {
                                data[base + x] = row[xi as usize];
                                mask[base + x] = true;
                            }
                        } else {
                            data[base + x] = row[reflecti(xi, w)];
                            mask[base + x] = true;
                        }
                    }
                }
            }
            let k = ty * ntx + tx;
            let u = rl(&f, &data, &mask, &otf, iters, ctx, &|fr| prog((k as f64 + fr) / ntiles as f64))?;
            for z in 0..nz {
                let pzz = z + mz;
                for y in 0..ch {
                    let src = &u[(pzz * nyp + y + hx) * nxp + hx..];
                    out[z][(y0 + y) * w + x0..(y0 + y) * w + x0 + cw].copy_from_slice(&src[..cw]);
                }
            }
        }
    }
    Ok(out)
}
