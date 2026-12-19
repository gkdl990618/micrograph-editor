//! 처리(Process) 기능 모음. 모든 처리는 새 사본을 만들고 원본은 그대로 둠

pub mod chan;
pub mod decon;
pub mod fft;
pub mod filt;
pub mod geom;
pub mod proj;
pub mod restore;
pub mod stitch;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use rayon::prelude::*;
use serde_json::{json, Value};

use super::meta::{DType, Meta, P};
use super::{Ana, Ctx, Item};
use crate::Error;

/// 처리 이름 → 실행
pub fn run(ana: &Ana, ids: &[u32], op: &str, p: &Value, ctx: &Ctx) -> Result<Vec<Arc<Item>>, Error> {
    if ids.is_empty() {
        return Err(Error::msg("처리할 사진이 없음"));
    }
    let its: Vec<Arc<Item>> = ids.iter().map(|&i| ana.get(i)).collect::<Result<_, _>>()?;
    let one = |r: Result<Arc<Item>, Error>| r.map(|x| vec![x]);
    let it = &its[0];
    match op {
        // 크기·방향
        "crop" => one(geom::crop(ana, it, p, ctx)),
        "rot90" => one(geom::rot90(ana, it, p, ctx)),
        "rotate" => one(geom::rotate(ana, it, p, ctx)),
        "flip" => one(geom::flip(ana, it, p, ctx)),
        "resample" => one(geom::resample(ana, it, p, ctx)),
        "bin" => one(geom::bin(ana, it, p, ctx)),
        // 채널
        "chans" => one(chan::pick(ana, it, p, ctx)),
        "split" => chan::split(ana, it, ctx),
        "merge" => one(chan::merge(ana, &its, p, ctx)),
        "calc" => one(chan::calc(ana, &its, p, ctx)),
        "convert" => one(chan::convert(ana, it, p, ctx)),
        "unmix" => one(chan::unmix(ana, it, p, ctx)),
        // 투영
        "zproj" => one(proj::zproj(ana, it, p, ctx)),
        "edof" => one(proj::edof(ana, it, p, ctx)),
        // 필터·형태학·배경
        "gauss" | "median" | "mean" | "min" | "max" | "unsharp" | "sobel" | "log" | "variance" => one(filt::filter(ana, it, op, p, ctx)),
        "morph" => one(filt::morph(ana, it, p, ctx)),
        "rollball" => one(filt::rollball(ana, it, p, ctx)),
        // 복원
        "decon" => one(decon::decon(ana, it, p, ctx)),
        "clear" => one(restore::clear(ana, it, p, ctx)),
        "bleach" => one(restore::bleach(ana, it, p, ctx)),
        "drift" => one(restore::drift(ana, it, p, ctx)),
        // 타일 합치기
        "stitch" => one(stitch::stitch(ana, &its, p, ctx)),
        _ => Err(Error::msg(format!("알 수 없는 처리: {}", op))),
    }
}

/// 계산만 하고 사본은 만들지 않는 정보 요청 (염료 지문, PSF 미리보기 등)
pub fn info(ana: &Ana, a: &Value) -> Result<Value, Error> {
    let what = a.get("what").and_then(|v| v.as_str()).unwrap_or("");
    match what {
        "fingerprint" => chan::fingerprint(ana, a),
        "psf" => decon::psf_info(a),
        "tiles" => stitch::tiles_info(ana, a),
        _ => Err(Error::msg(format!("알 수 없는 정보 요청: {}", what))),
    }
}

/// 결과 사진 만들기: 출력 면마다 f(P)를 불러 채움 (면이 크면 하나씩, 작으면 여러 개를 동시에)
pub fn build(ana: &Ana, file: &str, meta: Meta, ctx: &Ctx, f: impl Fn(P) -> Result<Vec<f32>, Error> + Sync) -> Result<Arc<Item>, Error> {
    let d = meta.dims;
    if d.x == 0 || d.y == 0 {
        return Err(Error::msg("결과 크기가 0임"));
    }
    let w = ana.writer(d, meta.dtype)?;
    let n = d.planes();
    let done = AtomicUsize::new(0);
    let step = |p: P| -> Result<(), Error> {
        ctx.check()?;
        let v = f(p)?;
        if v.len() != d.plane() {
            return Err(Error::msg("내부 오류: 면 크기가 맞지 않음"));
        }
        w.put(p, &v)?;
        let k = done.fetch_add(1, Ordering::Relaxed) + 1;
        (ctx.progress)(k as f64 / n as f64);
        Ok(())
    };
    if d.plane() > 8 << 20 || n == 1 {
        for i in 0..n {
            step(d.at(i))?;
        }
    } else {
        (0..n).into_par_iter().try_for_each(|i| step(d.at(i)))?;
    }
    ana.finish(w, meta, file)
}

/* ---------- 매개변수 읽기 ---------- */
pub fn pf(p: &Value, k: &str, def: f64) -> f64 {
    p.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(def)
}
pub fn pu(p: &Value, k: &str, def: usize) -> usize {
    let v = pf(p, k, def as f64);
    if v.is_finite() && v >= 0.0 {
        v.round() as usize
    } else {
        def
    }
}
pub fn ps<'a>(p: &'a Value, k: &str, def: &'a str) -> &'a str {
    p.get(k).and_then(|v| v.as_str()).unwrap_or(def)
}
pub fn pb(p: &Value, k: &str, def: bool) -> bool {
    p.get(k).and_then(|v| v.as_bool()).unwrap_or(def)
}
pub fn pvec(p: &Value, k: &str) -> Vec<f64> {
    p.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default()
}
/// 출력 형식: "same"(입력과 같음) | "f32" | "u16" | "u8"
pub fn out_dtype(p: &Value, input: DType, def: &str) -> DType {
    let s = ps(p, "out", def);
    match s {
        "same" => input,
        x => DType::parse(x).unwrap_or(input),
    }
}

/// 처리 이름 + 매개변수를 이력에 남긴 새 정보
pub fn derive(it: &Item, op: &str, p: &Value) -> Meta {
    let mut m = it.meta.derive(op, p);
    m.hist.last_mut().map(|h| h["src"] = json!(it.meta.name));
    m
}

/// 경계 처리: 가장자리 화소 반복 (nearest)
#[inline]
pub fn clampi(i: isize, n: usize) -> usize {
    if i < 0 {
        0
    } else if i >= n as isize {
        n - 1
    } else {
        i as usize
    }
}

/// 경계 처리: 거울 반사 (scipy 'reflect': d c b a | a b c d | d c b a)
#[inline]
pub fn reflecti(mut i: isize, n: usize) -> usize {
    let n = n as isize;
    if n == 1 {
        return 0;
    }
    let p = 2 * n;
    i %= p;
    if i < 0 {
        i += p;
    }
    if i >= n {
        i = p - 1 - i;
    }
    i as usize
}
