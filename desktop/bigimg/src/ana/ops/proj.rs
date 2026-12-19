//! Z 투영 (최대·평균·최소·합)과 EDOF(초점 맞은 부분만 모으기)

use std::sync::Arc;

use serde_json::Value;

use super::filt::{gauss2d, rank2d, Rank};
use super::{build, derive, out_dtype, pb, ps, pu};
use crate::ana::meta::{DType, P};
use crate::ana::{Ana, Ctx, Item};
use crate::Error;

/// Z 투영: mode = max | avg | min | sum, z0..z1 (끝 포함)
pub fn zproj(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    let mode = ps(p, "mode", "max").to_string();
    let z0 = pu(p, "z0", 0).min(d.z - 1);
    let z1 = pu(p, "z1", d.z - 1).min(d.z - 1).max(z0);
    let mut meta = derive(it, "zproj", p);
    meta.dims.z = 1;
    meta.dtype = out_dtype(p, it.meta.dtype, if mode == "avg" || mode == "sum" { "f32" } else { "same" });
    let n = (z1 - z0 + 1) as f32;
    build(ana, &it.file, meta, ctx, |q| {
        let mut acc: Vec<f32> = ana.plane(it, P { z: z0, ..q })?.to_vec();
        for z in z0 + 1..=z1 {
            ctx.check()?;
            let s = ana.plane(it, P { z, ..q })?;
            match mode.as_str() {
                "min" => acc.iter_mut().zip(s.iter()).for_each(|(a, &b)| *a = a.min(b)),
                "avg" | "sum" => acc.iter_mut().zip(s.iter()).for_each(|(a, &b)| *a += b),
                _ => acc.iter_mut().zip(s.iter()).for_each(|(a, &b)| *a = a.max(b)),
            }
        }
        if mode == "avg" {
            acc.iter_mut().for_each(|a| *a /= n);
        }
        Ok(acc)
    })
}

/// EDOF: 화소마다 가장 선명한 Z를 골라 모음
/// ref: "sum"(모든 채널 합) 또는 채널 번호, win: 선명도 창 반지름(px), smooth: 깊이 지도 중앙값 반지름, depth: 깊이 지도 채널 추가
pub fn edof(ana: &Ana, it: &Arc<Item>, p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let d = it.meta.dims;
    if d.z < 2 {
        return Err(Error::msg("EDOF는 Z가 2장 이상인 사진에만 쓸 수 있음"));
    }
    let r = pu(p, "win", 4).clamp(1, 50);
    let sm = pu(p, "smooth", 3).min(30);
    let add_depth = pb(p, "depth", false);
    let refc: Option<usize> = match p.get("ref").and_then(|v| v.as_u64()) {
        Some(c) if (c as usize) < d.c => Some(c as usize),
        _ => None,
    };
    let (w, h) = (d.x, d.y);
    // (m, t)마다 깊이 지도
    let mut depth: Vec<Vec<f32>> = Vec::new();
    for m in 0..d.m {
        for t in 0..d.t {
            let mut best = vec![f32::MIN; w * h];
            let mut bz = vec![0f32; w * h];
            for z in 0..d.z {
                ctx.check()?;
                let mut img = vec![0f32; w * h];
                for c in 0..d.c {
                    if refc.is_some_and(|rc| rc != c) {
                        continue;
                    }
                    let s = ana.plane(it, P::new(m, t, z, c))?;
                    img.iter_mut().zip(s.iter()).for_each(|(a, &b)| *a += b);
                }
                let f = focus(&img, w, h, r);
                for i in 0..w * h {
                    if f[i] > best[i] {
                        best[i] = f[i];
                        bz[i] = z as f32;
                    }
                }
                (ctx.progress)(0.5 * ((m * d.t + t) * d.z + z + 1) as f64 / (d.m * d.t * d.z) as f64);
            }
            if sm > 0 {
                bz = rank2d(&bz, w, h, sm, Rank::Median);
            }
            depth.push(bz);
        }
    }
    let mut meta = derive(it, "edof", p);
    meta.dims.z = 1;
    if add_depth {
        meta.dims.c = d.c + 1;
        let mut ch = crate::ana::meta::Chan { name: "Depth (µm)".into(), color: [255, 255, 255], ..Default::default() };
        if it.meta.sz == 0.0 {
            ch.name = "Depth (Z index)".into();
        }
        meta.chans.push(ch);
        meta.dtype = DType::F32;
    }
    let sz = it.meta.sz;
    build(ana, &it.file, meta, ctx, |q| {
        let dm = &depth[q.m * d.t + q.t];
        if q.c == d.c {
            return Ok(dm.iter().map(|&z| if sz > 0.0 { z * sz as f32 } else { z }).collect());
        }
        let mut o = vec![0f32; w * h];
        for z in 0..d.z {
            if !dm.iter().any(|&v| v as usize == z) {
                continue;
            }
            let s = ana.plane(it, P { z, ..q })?;
            for i in 0..w * h {
                if dm[i] as usize == z {
                    o[i] = s[i];
                }
            }
        }
        Ok(o)
    })
}

/// 선명도: 살짝 흐린 사진의 지역 분산 (창 (2r+1)²)
fn focus(img: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let g = gauss2d(img, w, h, 1.0);
    let sq: Vec<f32> = g.iter().map(|v| v * v).collect();
    let m1 = super::filt::boxmean(&g, w, h, r);
    let m2 = super::filt::boxmean(&sq, w, h, r);
    m1.iter().zip(m2.iter()).map(|(a, b)| (b - a * a).max(0.0)).collect()
}
