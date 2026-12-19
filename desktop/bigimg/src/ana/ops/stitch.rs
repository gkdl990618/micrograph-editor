//! 타일 합치기 (Stitching)
//! 1) 처음 위치: 스테이지 좌표(.lif TileScanInfo) 또는 행·열·겹침(%)
//!    스테이지 방향(좌우·상하 반전, X·Y 바뀜)은 8가지를 모두 맞춰 보고 겹침이 가장 잘 맞는 것을 고름
//! 2) 겹치는 타일 쌍마다 위상 상관으로 실제 어긋남을 찾고, 상관계수(NCC)로 확인
//! 3) 모든 쌍을 함께 만족하는 위치를 최소제곱으로 풂 (잘 안 맞는 쌍은 빼고 다시 풂)
//! 4) 겹친 곳은 가장자리로 갈수록 약해지는 가중치로 섞음 (밝기 맞추기 선택)

use std::sync::Arc;

use serde_json::{json, Value};

use super::geom::sample;
use super::{derive, pb, pf, ps, pu};
use crate::ana::meta::{Dims, P};
use crate::ana::{Ana, Ctx, Item};
use crate::Error;

struct Pair {
    i: usize,
    j: usize,
    /// 타일 j의 위치 − 타일 i의 위치 (px)
    dx: f64,
    dy: f64,
    ncc: f64,
    ok: bool,
}

/// 겹친 부분의 상관계수 (j를 i 기준 (ox, oy)에 놓았을 때)
fn ncc(a: &[f32], b: &[f32], w: usize, h: usize, ox: isize, oy: isize) -> (f64, usize) {
    let x0 = ox.max(0);
    let x1 = (w as isize + ox).min(w as isize);
    let y0 = oy.max(0);
    let y1 = (h as isize + oy).min(h as isize);
    if x1 - x0 < 4 || y1 - y0 < 4 {
        return (-1.0, 0);
    }
    let (mut sa, mut sb, mut saa, mut sbb, mut sab, mut n) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
    for y in y0..y1 {
        for x in x0..x1 {
            let va = a[y as usize * w + x as usize] as f64;
            let vb = b[(y - oy) as usize * w + (x - ox) as usize] as f64;
            sa += va;
            sb += vb;
            saa += va * va;
            sbb += vb * vb;
            sab += va * vb;
            n += 1.0;
        }
    }
    let cov = sab / n - sa / n * sb / n;
    let va = saa / n - (sa / n).powi(2);
    let vb = sbb / n - (sb / n).powi(2);
    if va <= 1e-12 || vb <= 1e-12 {
        return (0.0, n as usize);
    }
    (cov / (va * vb).sqrt(), n as usize)
}

/// 축소 단계 (2×2 평균)
pub struct Pyr {
    lv: Vec<(Vec<f32>, usize, usize)>,
}

impl Pyr {
    fn new(img: Vec<f32>, w: usize, h: usize) -> Pyr {
        let mut lv = vec![(img, w, h)];
        while lv.len() < 5 {
            let (src, sw, sh) = lv.last().unwrap();
            let (w2, h2) = (sw / 2, sh / 2);
            if w2 < 32 || h2 < 32 {
                break;
            }
            let mut o = vec![0f32; w2 * h2];
            for y in 0..h2 {
                for x in 0..w2 {
                    o[y * w2 + x] = (src[2 * y * sw + 2 * x] + src[2 * y * sw + 2 * x + 1] + src[(2 * y + 1) * sw + 2 * x] + src[(2 * y + 1) * sw + 2 * x + 1]) * 0.25;
                }
            }
            lv.push((o, w2, h2));
        }
        Pyr { lv }
    }
}

/// 타일 i와 j(처음 어긋남 o)를 맞춤: 축소 단계에서 넓게 찾고(상관계수) 원래 크기로 좁혀 감. search: 허용 범위 px
fn register(a: &Pyr, b: &Pyr, o: (f64, f64), search: f64) -> Option<(f64, f64, f64)> {
    let (w, h) = (a.lv[0].1, a.lv[0].2);
    // 겹침이 너무 작아지지 않는 가장 작은 단계부터
    let ovw = (w as f64 - o.0.abs()).max(1.0);
    let ovh = (h as f64 - o.1.abs()).max(1.0);
    let mut top = 0;
    while top + 1 < a.lv.len() && top + 1 < b.lv.len() {
        let f = (1usize << (top + 1)) as f64;
        if ovw / f < 12.0 || ovh / f < 12.0 || search / f < 2.0 {
            break;
        }
        top += 1;
    }
    let f = (1usize << top) as f64;
    let (cx, cy) = ((o.0 / f).round() as isize, (o.1 / f).round() as isize);
    let r = (search / f).ceil() as isize;
    let (ia, aw, ah) = (&a.lv[top].0, a.lv[top].1, a.lv[top].2);
    let ib = &b.lv[top].0;
    let minn = ((ovw / f) * (ovh / f) * 0.25).max(32.0) as usize;
    let mut cand: Vec<(f64, isize, isize)> = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            let (c, n) = ncc(ia, ib, aw, ah, cx + dx, cy + dy);
            if n >= minn {
                cand.push((c, cx + dx, cy + dy));
            }
        }
    }
    cand.sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut best: Option<(f64, f64, f64)> = None;
    for &(_, sx, sy) in cand.iter().take(3) {
        // 단계마다 2배로 키우고 ±2 px 안에서 다시 찾음
        let (mut bx, mut by) = (sx, sy);
        let mut bc = -2.0;
        for l in (0..top).rev() {
            let (la, lw, lh) = (&a.lv[l].0, a.lv[l].1, a.lv[l].2);
            let lb = &b.lv[l].0;
            let (px, py) = (bx * 2, by * 2);
            bc = -2.0;
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let (c, n) = ncc(la, lb, lw, lh, px + dx, py + dy);
                    if n >= 32 && c > bc {
                        bc = c;
                        bx = px + dx;
                        by = py + dy;
                    }
                }
            }
        }
        if top == 0 {
            bc = ncc(&a.lv[0].0, &b.lv[0].0, w, h, bx, by).0;
        }
        // 소수점: 상관계수 3점 포물선
        let at = |dx: isize, dy: isize| ncc(&a.lv[0].0, &b.lv[0].0, w, h, bx + dx, by + dy).0;
        let para = |m: f64, z: f64, p: f64| {
            let den = m - 2.0 * z + p;
            if den < -1e-12 {
                (0.5 * (m - p) / den).clamp(-0.5, 0.5)
            } else {
                0.0
            }
        };
        let fx = para(at(-1, 0), bc, at(1, 0));
        let fy = para(at(0, -1), bc, at(0, 1));
        if best.map_or(true, |q| bc > q.2) {
            best = Some((bx as f64 + fx, by as f64 + fy, bc));
        }
    }
    best.filter(|q| (q.0 - o.0).abs() <= search + 1.0 && (q.1 - o.1).abs() <= search + 1.0)
}

/// 최소제곱으로 위치 풀기 (축마다): Σ w(Pj − Pi − d)² + λ Σ (Pi − Ni)²
fn solve(n: usize, pairs: &[Pair], nom: &[(f64, f64)], lam: f64) -> Vec<(f64, f64)> {
    let mut out = vec![(0f64, 0f64); n];
    for axis in 0..2 {
        let mut a = vec![0f64; n * n];
        let mut b = vec![0f64; n];
        for i in 0..n {
            let ni = if axis == 0 { nom[i].0 } else { nom[i].1 };
            a[i * n + i] += lam;
            b[i] += lam * ni;
        }
        for p in pairs.iter().filter(|p| p.ok) {
            let w = p.ncc.max(0.05);
            let dd = if axis == 0 { p.dx } else { p.dy };
            a[p.i * n + p.i] += w;
            a[p.j * n + p.j] += w;
            a[p.i * n + p.j] -= w;
            a[p.j * n + p.i] -= w;
            b[p.j] += w * dd;
            b[p.i] -= w * dd;
        }
        let x = super::chan::solve(&mut a, &mut b, n).unwrap_or_else(|| nom.iter().map(|q| if axis == 0 { q.0 } else { q.1 }).collect());
        for i in 0..n {
            if axis == 0 {
                out[i].0 = x[i];
            } else {
                out[i].1 = x[i];
            }
        }
    }
    out
}

/// 타일 목록: (사진, 타일 번호)
fn tile_list(its: &[Arc<Item>]) -> Result<Vec<(Arc<Item>, usize)>, Error> {
    let v: Vec<(Arc<Item>, usize)> = if its.len() == 1 && its[0].meta.dims.m > 1 { (0..its[0].meta.dims.m).map(|m| (its[0].clone(), m)).collect() } else { its.iter().flat_map(|it| (0..it.meta.dims.m).map(move |m| (it.clone(), m))).collect() };
    if v.len() < 2 {
        return Err(Error::msg("합칠 타일이 2개 이상이어야 함 (타일 스캔 사진 하나 또는 사진 여러 장을 고르세요)"));
    }
    let d0 = v[0].0.meta.dims;
    for (it, _) in &v {
        let d = it.meta.dims;
        if d.x != d0.x || d.y != d0.y || d.z != d0.z || d.c != d0.c || d.t != d0.t {
            return Err(Error::msg("타일 크기(가로·세로·Z·채널·T)가 모두 같아야 함"));
        }
    }
    Ok(v)
}

/// 처음 위치 후보들 (px). 격자 지정이 있으면 하나, 스테이지 좌표면 방향 8가지
fn nominal(its: &[Arc<Item>], tiles: &[(Arc<Item>, usize)], p: &Value) -> Result<Vec<(String, Vec<(f64, f64)>)>, Error> {
    let d = tiles[0].0.meta.dims;
    let n = tiles.len();
    let cols = pu(p, "cols", 0);
    if cols > 0 {
        let ov = (pf(p, "overlap", 10.0) / 100.0).clamp(0.0, 0.9);
        let order = ps(p, "order", "row");
        let rows = n.div_ceil(cols);
        let pos: Vec<(f64, f64)> = (0..n)
            .map(|k| {
                let (mut c, mut r) = match order {
                    "col" | "snakecol" => (k / rows, k % rows),
                    _ => (k % cols, k / cols),
                };
                if order == "snake" && r % 2 == 1 {
                    c = cols - 1 - c;
                }
                if order == "snakecol" && c % 2 == 1 {
                    r = rows - 1 - r;
                }
                (c as f64 * d.x as f64 * (1.0 - ov), r as f64 * d.y as f64 * (1.0 - ov))
            })
            .collect();
        return Ok(vec![("grid".into(), pos)]);
    }
    // 스테이지 좌표
    let it = &its[0];
    let tl = it.meta.tiles.as_ref().filter(|t| t.list.len() == n && its.len() == 1).ok_or_else(|| Error::msg("타일 위치 정보가 없음 — 열 수와 겹침(%)을 입력하세요"))?;
    let (sx, sy) = (it.meta.sx, it.meta.sy);
    if sx <= 0.0 || sy <= 0.0 {
        return Err(Error::msg("화소 크기를 몰라 스테이지 좌표를 쓸 수 없음 — 열 수와 겹침(%)을 입력하세요"));
    }
    let mut out = Vec::new();
    // 파일에 적힌 방향을 먼저
    let mut variants: Vec<(bool, bool, bool)> = vec![(tl.flip_x, tl.flip_y, tl.swap)];
    for fx in [false, true] {
        for fy in [false, true] {
            for sw in [false, true] {
                if !variants.contains(&(fx, fy, sw)) {
                    variants.push((fx, fy, sw));
                }
            }
        }
    }
    let only = ps(p, "orient", "auto") != "auto";
    for (k, &(fx, fy, sw)) in variants.iter().enumerate() {
        if only && k > 0 {
            break;
        }
        let pos: Vec<(f64, f64)> = tl
            .list
            .iter()
            .map(|t| {
                let (a, b) = if sw { (t.y, t.x) } else { (t.x, t.y) };
                ((if fx { -a } else { a }) / sx, (if fy { -b } else { b }) / sy)
            })
            .collect();
        let mx = pos.iter().map(|q| q.0).fold(f64::MAX, f64::min);
        let my = pos.iter().map(|q| q.1).fold(f64::MAX, f64::min);
        out.push((format!("flipX={} flipY={} swapXY={}", fx, fy, sw), pos.iter().map(|q| (q.0 - mx, q.1 - my)).collect()));
    }
    Ok(out)
}

/// 맞춤용 사진: 기준 채널(없으면 합)의 Z 최대 투영, t=0
fn ref_image(ana: &Ana, it: &Item, m: usize, chan: Option<usize>, f: usize) -> Result<Vec<f32>, Error> {
    let d = it.meta.dims;
    let mut acc = vec![0f32; d.plane()];
    for c in 0..d.c {
        if chan.is_some_and(|cc| cc != c) {
            continue;
        }
        let mut mx = vec![f32::MIN; d.plane()];
        for z in 0..d.z {
            let pl = ana.plane(it, P::new(m, 0, z, c))?;
            mx.iter_mut().zip(pl.iter()).for_each(|(a, &b)| *a = a.max(b));
        }
        acc.iter_mut().zip(mx.iter()).for_each(|(a, b)| *a += b);
    }
    if f == 1 {
        return Ok(acc);
    }
    let (w2, h2) = (d.x / f, d.y / f);
    let mut s = vec![0f32; w2 * h2];
    for y in 0..h2 {
        for x in 0..w2 {
            let mut a = 0f32;
            for dy in 0..f {
                for dx in 0..f {
                    a += acc[(y * f + dy) * d.x + x * f + dx];
                }
            }
            s[y * w2 + x] = a / (f * f) as f32;
        }
    }
    Ok(s)
}

/// 이웃 쌍 찾기 + 맞춤
fn pairs_for(refs: &[Pyr], w: usize, h: usize, nom: &[(f64, f64)], search: f64, minr: f64) -> Vec<Pair> {
    let n = nom.len();
    let mut cand = Vec::new();
    for i in 0..n {
        for j in i + 1..n {
            let (ox, oy) = (nom[j].0 - nom[i].0, nom[j].1 - nom[i].1);
            let ow = w as f64 - ox.abs();
            let oh = h as f64 - oy.abs();
            if ow > -search && oh > -search && (ow + search) * (oh + search) > 0.0 && (ow > 8.0 || oh > 8.0) && ow > -search * 0.5 && oh > -search * 0.5 {
                cand.push((i, j, ox, oy));
            }
        }
    }
    use rayon::prelude::*;
    cand.par_iter()
        .map(|&(i, j, ox, oy)| match register(&refs[i], &refs[j], (ox, oy), search) {
            Some((dx, dy, c)) => Pair { i, j, dx, dy, ncc: c, ok: c >= minr },
            None => Pair { i, j, dx: ox, dy: oy, ncc: -1.0, ok: false },
        })
        .collect()
}

pub fn stitch(ana: &Ana, its: &[Arc<Item>], p: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let tiles = tile_list(its)?;
    let n = tiles.len();
    let d = tiles[0].0.meta.dims;
    let (w, h) = (d.x, d.y);
    let chan: Option<usize> = p.get("chan").and_then(|v| v.as_u64()).map(|v| v as usize).filter(|&c| c < d.c);
    let minr = pf(p, "minr", 0.3);
    let refine = pb(p, "refine", true);
    let blend = ps(p, "blend", "linear").to_string();
    let equalize = pb(p, "equalize", false);
    let cands = nominal(its, &tiles, p)?;
    // 1) 맞춤용 사진 (축소 단계 포함)
    let mut refs = Vec::new();
    for (k, (it, m)) in tiles.iter().enumerate() {
        ctx.check()?;
        refs.push(Pyr::new(ref_image(ana, it, *m, chan, 1)?, w, h));
        (ctx.progress)(0.1 * (k + 1) as f64 / n as f64);
    }
    let (rw, rh, f) = (w, h, 1usize);
    // 2) 방향 고르기 (겹침이 가장 잘 맞는 것)
    let search_px = pf(p, "search", 0.0);
    let search = if search_px > 0.0 { search_px / f as f64 } else { (rw.min(rh) as f64 * 0.15).max(8.0) };
    let mut best: Option<(usize, f64, Vec<Pair>)> = None;
    if refine {
        for (ci, (_, nom)) in cands.iter().enumerate() {
            ctx.check()?;
            let nm: Vec<(f64, f64)> = nom.iter().map(|q| (q.0 / f as f64, q.1 / f as f64)).collect();
            let prs = pairs_for(&refs, rw, rh, &nm, search, minr);
            let good: Vec<f64> = prs.iter().map(|q| q.ncc.max(0.0)).collect();
            let score = if good.is_empty() { 0.0 } else { good.iter().sum::<f64>() / good.len() as f64 } * (prs.iter().filter(|q| q.ok).count() as f64).sqrt();
            if best.as_ref().map_or(true, |b| score > b.1 + 1e-9) {
                best = Some((ci, score, prs));
            }
            (ctx.progress)(0.1 + 0.3 * (ci + 1) as f64 / cands.len() as f64);
        }
    }
    let (ci, _, mut prs) = best.unwrap_or((0, 0.0, Vec::new()));
    let nom: Vec<(f64, f64)> = cands[ci].1.clone();
    // 3) 위치 풀기 (잘 안 맞는 쌍 빼고 반복)
    let lam = 1e-3;
    let mut pos = solve(n, &prs, &nom, lam);
    let mut removed = 0;
    loop {
        let worst = prs
            .iter()
            .enumerate()
            .filter(|(_, q)| q.ok)
            .map(|(k, q)| (k, ((pos[q.j].0 - pos[q.i].0 - q.dx).powi(2) + (pos[q.j].1 - pos[q.i].1 - q.dy).powi(2)).sqrt()))
            .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        match worst {
            Some((k, e)) if e > pf(p, "maxerr", 3.0) => {
                prs[k].ok = false;
                removed += 1;
                pos = solve(n, &prs, &nom, lam);
            }
            _ => break,
        }
    }
    let used = prs.iter().filter(|q| q.ok).count();
    let resid: Vec<f64> = prs.iter().filter(|q| q.ok).map(|q| ((pos[q.j].0 - pos[q.i].0 - q.dx).powi(2) + (pos[q.j].1 - pos[q.i].1 - q.dy).powi(2)).sqrt()).collect();
    let mean_res = if resid.is_empty() { 0.0 } else { resid.iter().sum::<f64>() / resid.len() as f64 };
    let mx = pos.iter().map(|q| q.0).fold(f64::MAX, f64::min);
    let my = pos.iter().map(|q| q.1).fold(f64::MAX, f64::min);
    let pos: Vec<(f64, f64)> = pos.iter().map(|q| (q.0 - mx, q.1 - my)).collect();
    let ow = pos.iter().map(|q| q.0 + w as f64).fold(0.0, f64::max).ceil() as usize;
    let oh = pos.iter().map(|q| q.1 + h as f64).fold(0.0, f64::max).ceil() as usize;
    // 4) 밝기 맞추기 (채널마다 타일 배율): 겹친 곳 평균 비율
    let mut gains = vec![vec![1f64; n]; d.c];
    if equalize && used > 0 {
        for (c, g) in gains.iter_mut().enumerate() {
            let im: Vec<Vec<f32>> = tiles.iter().map(|(it, m)| ref_image(ana, it, *m, Some(c), 1)).collect::<Result<_, _>>()?;
            let mut a = vec![0f64; n * n];
            let mut b = vec![0f64; n];
            for i in 0..n {
                a[i * n + i] += 1e-3;
            }
            for q in prs.iter().filter(|q| q.ok) {
                let (ox, oy) = ((pos[q.j].0 - pos[q.i].0).round() as isize, (pos[q.j].1 - pos[q.i].1).round() as isize);
                let (x0, x1, y0, y1) = (ox.max(0), (w as isize + ox).min(w as isize), oy.max(0), (h as isize + oy).min(h as isize));
                let (mut si, mut sj, mut cnt) = (0f64, 0f64, 0f64);
                for y in y0..y1 {
                    for x in x0..x1 {
                        si += im[q.i][y as usize * w + x as usize] as f64;
                        sj += im[q.j][(y - oy) as usize * w + (x - ox) as usize] as f64;
                        cnt += 1.0;
                    }
                }
                if cnt < 16.0 || si <= 0.0 || sj <= 0.0 {
                    continue;
                }
                // log gj − log gi = log(si / sj)
                let r = (si / sj).ln();
                let wq = q.ncc.max(0.05);
                a[q.i * n + q.i] += wq;
                a[q.j * n + q.j] += wq;
                a[q.i * n + q.j] -= wq;
                a[q.j * n + q.i] -= wq;
                b[q.j] += wq * r;
                b[q.i] -= wq * r;
            }
            if let Some(x) = super::chan::solve(&mut a, &mut b, n) {
                let mean = x.iter().sum::<f64>() / n as f64;
                for i in 0..n {
                    g[i] = (x[i] - mean).exp();
                }
            }
        }
    }
    // 5) 합치기
    let it0 = &tiles[0].0;
    let mut meta = derive(it0, "stitch", p);
    meta.dims = Dims::new(ow, oh, d.z, d.c, d.t, 1);
    meta.dtype = super::out_dtype(p, it0.meta.dtype, "same");
    meta.tiles = None;
    if let Some(hh) = meta.hist.last_mut() {
        hh["result"] = json!({"orientation": cands[ci].0, "pairs": prs.len(), "used": used, "removed": removed, "meanResidualPx": mean_res, "positions": pos.iter().map(|q| [q.0, q.1]).collect::<Vec<_>>(), "gains": gains});
    }
    let wr = ana.writer(meta.dims, meta.dtype)?;
    let total = d.z * d.c * d.t;
    let mut k = 0;
    for t in 0..d.t {
        for z in 0..d.z {
            for c in 0..d.c {
                ctx.check()?;
                let mut acc = vec![0f32; ow * oh];
                let mut ws = vec![0f32; ow * oh];
                for (ti, (it, m)) in tiles.iter().enumerate() {
                    let src = ana.plane(it, P::new(*m, t, z, c))?;
                    let g = gains[c][ti] as f32;
                    let (px, py) = pos[ti];
                    let (fx, fy) = (px - px.floor(), py - py.floor());
                    let (bx, by) = (px.floor() as isize, py.floor() as isize);
                    let sub = fx > 1e-3 || fy > 1e-3;
                    use rayon::prelude::*;
                    let rows: Vec<(usize, Vec<(usize, f32, f32)>)> = (0..=h)
                        .into_par_iter()
                        .filter_map(|yy| {
                            let oy = by + yy as isize;
                            if oy < 0 || oy >= oh as isize {
                                return None;
                            }
                            let sy = oy as f64 - py;
                            if sy < -0.5 || sy > h as f64 - 0.5 {
                                return None;
                            }
                            let mut v = Vec::with_capacity(w + 1);
                            for xx in 0..=w {
                                let ox = bx + xx as isize;
                                if ox < 0 || ox >= ow as isize {
                                    continue;
                                }
                                let sx = ox as f64 - px;
                                if sx < -0.5 || sx > w as f64 - 0.5 {
                                    continue;
                                }
                                let val = if sub { sample(&src, w, h, sx.clamp(0.0, (w - 1) as f64), sy.clamp(0.0, (h - 1) as f64), 1, 0.0) } else { src[(sy.round() as usize).min(h - 1) * w + (sx.round() as usize).min(w - 1)] };
                                // 가장자리로 갈수록 약해지는 가중치
                                let ex = (sx + 0.5).min(w as f64 - 0.5 - sx).max(0.0) + 0.5;
                                let ey = (sy + 0.5).min(h as f64 - 0.5 - sy).max(0.0) + 0.5;
                                v.push((ox as usize, val * g, (ex * ey) as f32));
                            }
                            Some((oy as usize, v))
                        })
                        .collect();
                    for (oy, v) in rows {
                        for (ox, val, wt) in v {
                            let i = oy * ow + ox;
                            if blend == "none" {
                                if wt > ws[i] {
                                    ws[i] = wt;
                                    acc[i] = val;
                                }
                            } else {
                                acc[i] += val * wt;
                                ws[i] += wt;
                            }
                        }
                    }
                }
                if blend != "none" {
                    acc.iter_mut().zip(ws.iter()).for_each(|(a, &wv)| if wv > 0.0 { *a /= wv });
                }
                wr.put(P::new(0, t, z, c), &acc)?;
                k += 1;
                (ctx.progress)(0.5 + 0.5 * k as f64 / total as f64);
            }
        }
    }
    ana.finish(wr, meta, &it0.file)
}

/// 타일 배치 정보 (화면 미리보기): 처음 위치 후보 중 파일 방향
pub fn tiles_info(ana: &Ana, a: &Value) -> Result<Value, Error> {
    let ids: Vec<u32> = a.get("ids").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default();
    let its: Vec<Arc<Item>> = ids.iter().map(|&i| ana.get(i)).collect::<Result<_, _>>()?;
    if its.is_empty() {
        return Err(Error::msg("사진 없음"));
    }
    let tiles = tile_list(&its)?;
    let c = nominal(&its, &tiles, a.get("p").unwrap_or(&json!({})))?;
    let d = tiles[0].0.meta.dims;
    Ok(json!({"n": tiles.len(), "w": d.x, "h": d.y, "pos": c[0].1.iter().map(|q| [q.0, q.1]).collect::<Vec<_>>(), "variants": c.len()}))
}
