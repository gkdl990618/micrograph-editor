//! 정량(Quantify): ROI 마스크 · ROI·채널별 측정 · 선 프로파일 · Stack profile · 히스토그램 · Colocalization
//! 좌표: 사진 화소 (i, j)의 가운데는 (i + 0.5, j + 0.5). 화소 가운데가 도형 안에 있으면 ROI에 넣음

use rayon::prelude::*;
use serde_json::{json, Value};

use super::meta::{DType, P};
use super::ops::{pb, pf, ps, pu};
use super::{Ana, Item};
use crate::Error;

#[derive(Clone, Debug)]
pub enum Shape {
    All,
    Rect { x: f64, y: f64, w: f64, h: f64 },
    Ellipse { x: f64, y: f64, w: f64, h: f64 },
    Poly(Vec<(f64, f64)>),
    /// 여러 조각으로 된 ROI (합친 ROI): 조각마다 닫힌 다각형, 마스크는 조각들의 합
    Multi(Vec<Vec<(f64, f64)>>),
    /// 직선(점 2개) · 꺾은선(점 여러 개)
    Line(Vec<(f64, f64)>),
}

impl Shape {
    /// {"type": "rect"|"ellipse", x, y, w, h} · {"type": "poly"|"free", pts} · {"type": "multi", parts: [pts, …]} · {"type": "line", pts: [[x0,y0],[x1,y1]]} · 없음 = 사진 전체
    pub fn parse(v: Option<&Value>) -> Result<Shape, Error> {
        let v = match v {
            None | Some(Value::Null) => return Ok(Shape::All),
            Some(v) => v,
        };
        let t = v.get("type").and_then(|x| x.as_str()).unwrap_or("all");
        let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
        let pts: Vec<(f64, f64)> = v.get("pts").map(pts_of).unwrap_or_default();
        match t {
            "all" => Ok(Shape::All),
            "rect" => Ok(Shape::Rect { x: f("x"), y: f("y"), w: f("w").max(0.0), h: f("h").max(0.0) }),
            "ellipse" => Ok(Shape::Ellipse { x: f("x"), y: f("y"), w: f("w").max(0.0), h: f("h").max(0.0) }),
            "poly" | "free" => {
                if pts.len() >= 3 {
                    Ok(Shape::Poly(pts))
                } else {
                    Err(Error::msg("다각형 ROI의 점이 3개보다 적음"))
                }
            }
            "multi" => {
                let parts: Vec<Vec<(f64, f64)>> = v.get("parts").and_then(|x| x.as_array()).map(|a| a.iter().map(pts_of).filter(|p| p.len() >= 3).collect()).unwrap_or_default();
                if parts.is_empty() {
                    Err(Error::msg("합친 ROI에 조각이 없음"))
                } else {
                    Ok(Shape::Multi(parts))
                }
            }
            "line" | "polyline" => {
                let mut q: Vec<(f64, f64)> = Vec::new();
                for p in pts {
                    if q.last().is_none_or(|l| (l.0 - p.0).abs() > 1e-9 || (l.1 - p.1).abs() > 1e-9) {
                        q.push(p);
                    }
                }
                if q.len() >= 2 {
                    Ok(Shape::Line(if t == "line" { q[..2].to_vec() } else { q }))
                } else {
                    Err(Error::msg("선 ROI의 점이 2개보다 적음"))
                }
            }
            _ => Err(Error::msg(format!("알 수 없는 ROI 모양: {}", t))),
        }
    }
    pub fn is_line(&self) -> bool {
        matches!(self, Shape::Line(_))
    }
    /// 좌표를 1/f로 줄인 모양 (큰 ROI를 줄인 격자에서 다룰 때)
    pub fn scaled(&self, f: f64) -> Shape {
        let sc = |p: &Vec<(f64, f64)>| p.iter().map(|&(x, y)| (x / f, y / f)).collect::<Vec<_>>();
        match self {
            Shape::All => Shape::All,
            Shape::Rect { x, y, w, h } => Shape::Rect { x: x / f, y: y / f, w: w / f, h: h / f },
            Shape::Ellipse { x, y, w, h } => Shape::Ellipse { x: x / f, y: y / f, w: w / f, h: h / f },
            Shape::Poly(p) => Shape::Poly(sc(p)),
            Shape::Multi(ps) => Shape::Multi(ps.iter().map(sc).collect()),
            Shape::Line(p) => Shape::Line(sc(p)),
        }
    }
}

fn pts_of(v: &Value) -> Vec<(f64, f64)> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let p = p.as_array()?;
                    Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// ROI의 둘레 상자(x0, y0, w, h)와 상자 안 화소마다 포함 여부 (full = 상자 전체)
pub struct Mask {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
    pub full: bool,
    pub m: Vec<u8>,
}

impl Mask {
    #[inline]
    pub fn at(&self, i: usize, j: usize) -> bool {
        self.full || self.m[j * self.w + i] != 0
    }
    pub fn count(&self) -> usize {
        if self.full {
            self.w * self.h
        } else {
            self.m.iter().filter(|&&b| b != 0).count()
        }
    }
}

/// 화소 가운데 i + 0.5가 [a, b) 안에 드는 i의 범위 [i0, i1)
fn span(a: f64, b: f64, n: usize) -> (usize, usize) {
    let c = |v: f64| if v.is_finite() { (v - 0.5).ceil().clamp(0.0, n as f64) as usize } else if v > 0.0 { n } else { 0 };
    let (i0, i1) = (c(a), c(b));
    (i0, i1.max(i0))
}

pub fn mask(s: &Shape, iw: usize, ih: usize) -> Mask {
    match s {
        Shape::All | Shape::Line(_) => Mask { x0: 0, y0: 0, w: iw, h: ih, full: true, m: vec![] },
        Shape::Rect { x, y, w, h } => {
            let (i0, i1) = span(*x, x + w, iw);
            let (j0, j1) = span(*y, y + h, ih);
            Mask { x0: i0, y0: j0, w: i1 - i0, h: j1 - j0, full: true, m: vec![] }
        }
        Shape::Ellipse { x, y, w, h } => {
            let (i0, i1) = span(*x, x + w, iw);
            let (j0, j1) = span(*y, y + h, ih);
            let (bw, bh) = (i1 - i0, j1 - j0);
            let (cx, cy, rx, ry) = (x + w / 2.0, y + h / 2.0, (w / 2.0).max(1e-12), (h / 2.0).max(1e-12));
            let mut m = vec![0u8; bw * bh];
            for j in 0..bh {
                let ty = (((j0 + j) as f64 + 0.5 - cy) / ry).powi(2);
                if ty > 1.0 {
                    continue;
                }
                for i in 0..bw {
                    let tx = (((i0 + i) as f64 + 0.5 - cx) / rx).powi(2);
                    if tx + ty <= 1.0 {
                        m[j * bw + i] = 1;
                    }
                }
            }
            Mask { x0: i0, y0: j0, w: bw, h: bh, full: false, m }
        }
        Shape::Poly(pts) => rings_mask(std::slice::from_ref(pts), iw, ih),
        Shape::Multi(ps) => rings_mask(ps, iw, ih),
    }
}

/// 닫힌 다각형 여러 개의 합 (화소 가운데가 어느 한 다각형 안에 들면 넣음)
fn rings_mask(rings: &[Vec<(f64, f64)>], iw: usize, ih: usize) -> Mask {
    let (mut xa, mut xb, mut ya, mut yb) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in rings.iter().flatten() {
        xa = xa.min(x);
        xb = xb.max(x);
        ya = ya.min(y);
        yb = yb.max(y);
    }
    if xa > xb {
        return Mask { x0: 0, y0: 0, w: 0, h: 0, full: false, m: vec![] };
    }
    let (i0, i1) = span(xa, xb + 1.0, iw);
    let (j0, j1) = span(ya, yb + 1.0, ih);
    let (bw, bh) = (i1 - i0, j1 - j0);
    let mut m = vec![0u8; bw * bh];
    let mut xs: Vec<f64> = Vec::new();
    for pts in rings {
        let np = pts.len();
        if np < 3 {
            continue;
        }
        for j in 0..bh {
            let yc = (j0 + j) as f64 + 0.5;
            xs.clear();
            for k in 0..np {
                let (x1, y1) = pts[k];
                let (x2, y2) = pts[(k + 1) % np];
                // 반열린 규칙: 아래쪽 끝은 넣고 위쪽 끝은 뺌 (꼭짓점을 두 번 세지 않음)
                if (y1 <= yc && y2 > yc) || (y2 <= yc && y1 > yc) {
                    xs.push(x1 + (yc - y1) * (x2 - x1) / (y2 - y1));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pr in xs.chunks(2) {
                if pr.len() < 2 {
                    break;
                }
                let (a0, a1) = span(pr[0], pr[1], iw);
                for i in a0.max(i0)..a1.min(i1) {
                    m[j * bw + (i - i0)] = 1;
                }
            }
        }
    }
    Mask { x0: i0, y0: j0, w: bw, h: bh, full: false, m }
}

/// 값 기준: 화면의 min·max를 적용한 값 (a.lv = 채널마다 [min, max] 또는 [min, null], 없으면 원래 값)
/// 값 = min(원래 값, max) − min, min 이하는 0 → 화면에서 검은 곳이 0, 가장 밝은 곳이 max − min
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lv {
    pub lo: f32,
    pub hi: f32,
}

impl Lv {
    #[inline]
    pub fn ap(self, x: f32) -> f32 {
        if x.is_nan() {
            x
        } else {
            (x.min(self.hi) - self.lo).max(0.0)
        }
    }
    pub fn of(a: &Value, c: usize) -> Option<Lv> {
        let v = a.get("lv")?.as_array()?.get(c)?.as_array()?;
        let lo = v.first()?.as_f64()? as f32;
        let hi = v.get(1).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(f32::INFINITY);
        Some(Lv { lo, hi: hi.max(lo) })
    }
}

/// 계산할 값이 정수인지: 정수 형식이고, min·max를 적용했다면 min·max도 정수
fn is_int_lv(it: &Item, lv: Option<Lv>) -> bool {
    is_int(it) && lv.is_none_or(|l| l.lo.fract() == 0.0 && (l.hi.is_infinite() || l.hi.fract() == 0.0))
}

/// 값에 min·max 적용 (없으면 그대로)
fn leveled(raw: &[f32], lv: Option<Lv>) -> Option<Vec<f32>> {
    lv.map(|l| raw.iter().map(|&x| l.ap(x)).collect())
}

/// ROI 안 값 통계 (포화 화소 빼기 선택)
#[derive(Default)]
struct Acc {
    n: usize,
    npx: usize,
    nsat: usize,
    nexcl: usize,
    nnan: usize,
    sum: f64,
    min: f64,
    max: f64,
}

/// raw: 원래 값(포화 판정용), val: 계산에 쓸 값(min·max를 적용했으면)
fn stats_of(raw: &[f32], val: Option<&[f32]>, sat: Option<f32>, excl: bool, integer: bool) -> Value {
    let vals = val.unwrap_or(raw);
    let mut a = Acc { min: f64::INFINITY, max: f64::NEG_INFINITY, ..Default::default() };
    a.npx = vals.len();
    let keep = |r: f32| !r.is_nan() && !(excl && sat.is_some_and(|s| r >= s));
    for (&x, &r) in vals.iter().zip(raw) {
        if x.is_nan() {
            a.nnan += 1;
            continue;
        }
        if let Some(s) = sat {
            if r >= s {
                a.nsat += 1;
                if excl {
                    a.nexcl += 1;
                    continue;
                }
            }
        }
        a.n += 1;
        a.sum += x as f64;
        a.min = a.min.min(x as f64);
        a.max = a.max.max(x as f64);
    }
    if a.n == 0 {
        return json!({"n": 0, "npx": a.npx, "nsat": a.nsat, "nexcl": a.nexcl});
    }
    let mean = a.sum / a.n as f64;
    let mut ss = 0f64;
    for (&x, &r) in vals.iter().zip(raw) {
        if keep(r) {
            let d = x as f64 - mean;
            ss += d * d;
        }
    }
    let sd = if a.n > 1 { (ss / (a.n - 1) as f64).sqrt() } else { 0.0 };
    // 중앙값: 정수 형식은 히스토그램으로 정확히, 실수는 고르기(선택 알고리즘)
    let median = if integer && a.min >= 0.0 && a.max <= 65535.0 {
        let mut h = vec![0u64; 65536];
        for (&x, &r) in vals.iter().zip(raw) {
            if keep(r) {
                h[(x as f64).round().clamp(0.0, 65535.0) as usize] += 1;
            }
        }
        let kth = |k: usize| -> f64 {
            let mut c = 0usize;
            for (v, &cnt) in h.iter().enumerate() {
                c += cnt as usize;
                if c > k {
                    return v as f64;
                }
            }
            65535.0
        };
        if a.n % 2 == 1 {
            kth(a.n / 2)
        } else {
            (kth(a.n / 2 - 1) + kth(a.n / 2)) / 2.0
        }
    } else {
        let mut v: Vec<f32> = vals.iter().zip(raw).filter(|(_, &r)| keep(r)).map(|(&x, _)| x).collect();
        let k = v.len() / 2;
        let cmp = |a: &f32, b: &f32| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal);
        v.select_nth_unstable_by(k, cmp);
        let hi = v[k] as f64;
        if v.len() % 2 == 1 {
            hi
        } else {
            let lo = v[..k].iter().copied().fold(f32::NEG_INFINITY, f32::max) as f64;
            (lo + hi) / 2.0
        }
    };
    json!({"n": a.n, "npx": a.npx, "nsat": a.nsat, "nexcl": a.nexcl, "nnan": a.nnan, "mean": mean, "sd": sd, "min": a.min, "max": a.max, "sum": a.sum, "median": median})
}

fn is_int(it: &Item) -> bool {
    matches!(it.meta.dtype, DType::U8 | DType::U16)
}

/// ROI 안 값만 (둘레 상자를 읽고 마스크로 거름)
fn roi_values(ana: &Ana, it: &Item, p: P, mk: &Mask) -> Result<Vec<f32>, Error> {
    if mk.w == 0 || mk.h == 0 {
        return Ok(vec![]);
    }
    let reg = ana.region(it, p, mk.x0, mk.y0, mk.w, mk.h)?;
    if mk.full {
        return Ok(reg);
    }
    let mut out = Vec::with_capacity(mk.count());
    for j in 0..mk.h {
        for i in 0..mk.w {
            if mk.m[j * mk.w + i] != 0 {
                out.push(reg[j * mk.w + i]);
            }
        }
    }
    Ok(out)
}

/// 선(직선·꺾은선) 위 표본: 1 px 간격(점 수 = round(길이) + 1), 이중선형 보간, 굵기 w px면 그 자리 선분의 수직 방향으로 w개 평균
pub fn line_samples(ana: &Ana, it: &Item, p: P, path: &[(f64, f64)], width: usize, lv: Option<Lv>) -> Result<(Vec<f64>, f64), Error> {
    let d = it.meta.dims;
    let ns = path.len().saturating_sub(1).max(1);
    let seg: Vec<f64> = (0..ns).map(|k| { let (a, b) = (path[k], path[(k + 1).min(path.len() - 1)]); ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt() }).collect();
    let len: f64 = seg.iter().sum();
    let n = (len.round() as usize + 1).max(2);
    let w = width.max(1);
    let half = (w as f64 - 1.0) / 2.0;
    let ext = half + 2.0;
    let (mut xa, mut xb, mut ya, mut yb) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in path {
        xa = xa.min(x);
        xb = xb.max(x);
        ya = ya.min(y);
        yb = yb.max(y);
    }
    let bx0 = (xa - ext).floor().clamp(0.0, (d.x - 1) as f64) as usize;
    let by0 = (ya - ext).floor().clamp(0.0, (d.y - 1) as f64) as usize;
    let bx1 = ((xb + ext).ceil() as isize).clamp(bx0 as isize + 1, d.x as isize) as usize;
    let by1 = ((yb + ext).ceil() as isize).clamp(by0 as isize + 1, d.y as isize) as usize;
    let (bw, bh) = (bx1 - bx0, by1 - by0);
    let mut reg = ana.region(it, p, bx0, by0, bw, bh)?;
    if let Some(l) = lv {
        reg.iter_mut().for_each(|x| *x = l.ap(*x));
    }
    let get = |i: usize, j: usize| -> f64 {
        let ii = i.clamp(bx0, bx1 - 1) - bx0;
        let jj = j.clamp(by0, by1 - 1) - by0;
        reg[jj * bw + ii] as f64
    };
    let samp = |x: f64, y: f64| -> f64 {
        let u = (x - 0.5).clamp(0.0, (d.x - 1) as f64);
        let v = (y - 0.5).clamp(0.0, (d.y - 1) as f64);
        let (i0, j0) = (u.floor() as usize, v.floor() as usize);
        let (i1, j1) = ((i0 + 1).min(d.x - 1), (j0 + 1).min(d.y - 1));
        let (fx, fy) = (u - i0 as f64, v - j0 as f64);
        let a = get(i0, j0) * (1.0 - fx) + get(i1, j0) * fx;
        let b = get(i0, j1) * (1.0 - fx) + get(i1, j1) * fx;
        a * (1.0 - fy) + b * fy
    };
    let mut out = Vec::with_capacity(n);
    let (mut k0, mut acc) = (0usize, 0f64);
    for k in 0..n {
        let s = if k == n - 1 { len } else { k as f64 / (n - 1) as f64 * len };
        while k0 + 1 < ns && acc + seg[k0] < s {
            acc += seg[k0];
            k0 += 1;
        }
        let (a, b) = (path[k0], path[(k0 + 1).min(path.len() - 1)]);
        let sl = seg[k0];
        let t = if sl > 0.0 { ((s - acc) / sl).clamp(0.0, 1.0) } else { 0.0 };
        let (cx, cy) = (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
        let (nx, ny) = if sl > 0.0 { (-(b.1 - a.1) / sl, (b.0 - a.0) / sl) } else { (0.0, 1.0) };
        let mut sum = 0.0;
        for j in 0..w {
            let o = j as f64 - half;
            sum += samp(cx + o * nx, cy + o * ny);
        }
        out.push(sum / w as f64);
    }
    Ok((out, len))
}

/// 선 프로파일 통계 (LAS X Statistics와 같은 항목): 위치는 선 시작부터의 거리
fn line_stats(v: &[f64], len: f64) -> Value {
    let n = v.len();
    let pos = |k: usize| if n > 1 { k as f64 / (n - 1) as f64 * len } else { 0.0 };
    let mean = v.iter().sum::<f64>() / n as f64;
    let var = if n > 1 { v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64 } else { f64::NAN };
    let adev = v.iter().map(|x| (x - mean).abs()).sum::<f64>() / n as f64;
    let (mut imax, mut imin) = (0usize, 0usize);
    for k in 0..n {
        if v[k] > v[imax] {
            imax = k;
        }
        if v[k] < v[imin] {
            imin = k;
        }
    }
    let sw: f64 = v.iter().sum();
    let com = if sw != 0.0 { v.iter().enumerate().map(|(k, x)| pos(k) * x).sum::<f64>() / sw } else { f64::NAN };
    json!({"n": n, "len": len, "mean": mean, "var": var, "sd": var.sqrt(), "adev": adev, "max": v[imax], "posMax": pos(imax), "min": v[imin], "posMin": pos(imin), "com": com})
}

fn chans_of(a: &Value, nc: usize) -> Vec<usize> {
    let v: Vec<usize> = a.get("chans").and_then(|x| x.as_array()).map(|v| v.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).filter(|&c| c < nc).collect()).unwrap_or_default();
    if v.is_empty() {
        (0..nc).collect()
    } else {
        v
    }
}

fn base_p(a: &Value) -> P {
    P { m: pu(a, "m", 0), t: pu(a, "t", 0), z: pu(a, "z", 0), c: 0 }
}

/// min 이하·max 초과 화소 수 (max로 잘린 화소가 많으면 화면에서 알려 줌)
fn clip_counts(o: &mut Value, raw: &[f32], lv: Option<Lv>) {
    if let Some(l) = lv {
        o["nlo"] = json!(raw.iter().filter(|&&x| x <= l.lo).count());
        o["nhi"] = json!(raw.iter().filter(|&&x| x > l.hi).count());
    }
}

/// ROI마다 · 채널마다 측정 → 행 목록
pub fn measure(ana: &Ana, it: &Item, a: &Value) -> Result<Value, Error> {
    let d = it.meta.dims;
    let bp = base_p(a);
    if bp.m >= d.m || bp.t >= d.t || bp.z >= d.z {
        return Err(Error::msg("면 위치가 범위를 벗어남"));
    }
    let rois: Vec<Value> = a.get("rois").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let shapes: Vec<Shape> = if rois.is_empty() { vec![Shape::All] } else { rois.iter().map(|r| Shape::parse(Some(r))).collect::<Result<_, _>>()? };
    let chans = chans_of(a, d.c);
    let excl = pb(a, "excl", false);
    let width = pu(a, "width", 1).max(1);
    let sat = it.meta.sat();
    let pa = if it.meta.sx > 0.0 { it.meta.sx * if it.meta.sy > 0.0 { it.meta.sy } else { it.meta.sx } } else { 0.0 };
    let jobs: Vec<(usize, usize)> = (0..shapes.len()).flat_map(|r| chans.iter().map(move |&c| (r, c))).collect();
    let masks: Vec<Option<Mask>> = shapes.iter().map(|s| if s.is_line() { None } else { Some(mask(s, d.x, d.y)) }).collect();
    let rows: Vec<Result<Value, Error>> = jobs
        .par_iter()
        .map(|&(r, c)| {
            let p = P { c, ..bp };
            let lv = Lv::of(a, c);
            let mut o = if let Shape::Line(ref path) = shapes[r] {
                let (s, len) = line_samples(ana, it, p, path, width, None)?;
                let v: Vec<f32> = s.iter().map(|&x| x as f32).collect();
                let w: Option<Vec<f32>> = match lv {
                    Some(_) => Some(line_samples(ana, it, p, path, width, lv)?.0.iter().map(|&x| x as f32).collect()),
                    None => None,
                };
                let mut o = stats_of(&v, w.as_deref(), sat, excl, false);
                clip_counts(&mut o, &v, lv);
                o["len"] = json!(if it.meta.sx > 0.0 { len * it.meta.sx } else { len });
                o
            } else {
                let mk = masks[r].as_ref().unwrap();
                let v = roi_values(ana, it, p, mk)?;
                let mut o = stats_of(&v, leveled(&v, lv).as_deref(), sat, excl, is_int_lv(it, lv));
                clip_counts(&mut o, &v, lv);
                o["area"] = json!(if pa > 0.0 { v.len() as f64 * pa } else { v.len() as f64 });
                o
            };
            o["roi"] = json!(r);
            o["c"] = json!(c);
            Ok(o)
        })
        .collect();
    let rows: Vec<Value> = rows.into_iter().collect::<Result<_, _>>()?;
    Ok(json!({"rows": rows, "unit": if pa > 0.0 { "µm" } else { "px" }, "sat": sat}))
}

/// 직선 ROI의 선 프로파일 (채널마다)
pub fn profile(ana: &Ana, it: &Item, a: &Value) -> Result<Value, Error> {
    let d = it.meta.dims;
    let sh = Shape::parse(a.get("roi"))?;
    let Shape::Line(path) = sh else {
        return Err(Error::msg("선 프로파일은 선 ROI(직선·꺾은선)가 필요함"));
    };
    let bp = base_p(a);
    let width = pu(a, "width", 1).max(1);
    let mut series = Vec::new();
    let mut len = 0.0;
    for c in chans_of(a, d.c) {
        let (v, l) = line_samples(ana, it, P { c, ..bp }, &path, width, Lv::of(a, c))?;
        len = l;
        let sc = if it.meta.sx > 0.0 { it.meta.sx } else { 1.0 };
        series.push(json!({"c": c, "v": v, "st": line_stats(&v, l * sc)}));
    }
    let n = series.first().and_then(|s| s["v"].as_array().map(|a| a.len())).unwrap_or(2);
    let sc = if it.meta.sx > 0.0 { it.meta.sx } else { 1.0 };
    let x: Vec<f64> = (0..n).map(|k| k as f64 / (n - 1).max(1) as f64 * len * sc).collect();
    Ok(json!({"x": x, "unit": if it.meta.sx > 0.0 { "µm" } else { "px" }, "len": len * sc, "series": series}))
}

/// Z(또는 T)를 따라 ROI 평균
pub fn zprofile(ana: &Ana, it: &Item, a: &Value) -> Result<Value, Error> {
    let d = it.meta.dims;
    let axis = ps(a, "axis", if d.z > 1 { "z" } else { "t" });
    let nk = if axis == "t" { d.t } else { d.z };
    let sh = Shape::parse(a.get("roi"))?;
    let bp = base_p(a);
    let excl = pb(a, "excl", false);
    let width = pu(a, "width", 1).max(1);
    let sat = it.meta.sat();
    let mk = if sh.is_line() { None } else { Some(mask(&sh, d.x, d.y)) };
    let chans = chans_of(a, d.c);
    let mut series = Vec::new();
    for &c in &chans {
        let lv = Lv::of(a, c);
        let r: Vec<Result<(f64, usize), Error>> = (0..nk)
            .into_par_iter()
            .map(|k| {
                let p = if axis == "t" { P { t: k, c, ..bp } } else { P { z: k, c, ..bp } };
                let v: Vec<f32> = match (&sh, &mk) {
                    (Shape::Line(path), _) => line_samples(ana, it, p, path, width, None)?.0.iter().map(|&x| x as f32).collect(),
                    (_, Some(m)) => roi_values(ana, it, p, m)?,
                    _ => vec![],
                };
                let w: Option<Vec<f32>> = match (&sh, lv) {
                    (Shape::Line(path), Some(_)) => Some(line_samples(ana, it, p, path, width, lv)?.0.iter().map(|&x| x as f32).collect()),
                    _ => leveled(&v, lv),
                };
                let (mut s, mut n) = (0f64, 0usize);
                for (&x, &r) in w.as_deref().unwrap_or(&v).iter().zip(&v) {
                    if x.is_nan() || (excl && sat.is_some_and(|q| r >= q)) {
                        continue;
                    }
                    s += x as f64;
                    n += 1;
                }
                Ok((if n > 0 { s / n as f64 } else { f64::NAN }, n))
            })
            .collect();
        let r: Vec<(f64, usize)> = r.into_iter().collect::<Result<_, _>>()?;
        series.push(json!({"c": c, "mean": r.iter().map(|x| if x.0.is_finite() { json!(x.0) } else { json!(null) }).collect::<Vec<_>>(), "n": r.iter().map(|x| x.1).collect::<Vec<_>>()}));
    }
    let (sc, unit) = if axis == "t" {
        if it.meta.dt > 0.0 {
            (it.meta.dt, "s")
        } else {
            (1.0, "T")
        }
    } else if it.meta.sz > 0.0 {
        (it.meta.sz, "µm")
    } else {
        (1.0, "Z")
    };
    let x: Vec<f64> = (0..nk).map(|k| k as f64 * sc).collect();
    Ok(json!({"axis": axis, "x": x, "unit": unit, "series": series}))
}

/// ROI 안 히스토그램 (정수 형식은 0 ~ 포화 값을 정수 폭 구간으로)
pub fn hist(ana: &Ana, it: &Item, a: &Value) -> Result<Value, Error> {
    let d = it.meta.dims;
    let sh = Shape::parse(a.get("roi"))?;
    if sh.is_line() {
        return Err(Error::msg("히스토그램은 닫힌 ROI(사각형·타원·다각형·자유곡선)나 사진 전체로 구함"));
    }
    let bp = base_p(a);
    let excl = pb(a, "excl", false);
    let sat = it.meta.sat();
    let nb = pu(a, "bins", 256).clamp(2, 4096);
    let mk = mask(&sh, d.x, d.y);
    let mut out = Vec::new();
    for c in chans_of(a, d.c) {
        let raw = roi_values(ana, it, P { c, ..bp }, &mk)?;
        let lv = Lv::of(a, c);
        let integer = is_int_lv(it, lv);
        let w = leveled(&raw, lv);
        let v: &[f32] = w.as_deref().unwrap_or(&raw);
        let st = stats_of(&raw, w.as_deref(), sat, excl, integer);
        let keep = |r: f32| !r.is_nan() && !(excl && sat.is_some_and(|s| r >= s));
        let top = sat.map(|s| lv.map(|l| l.ap(s)).unwrap_or(s));
        let (lo, hi, bw) = if let (true, Some(s)) = (integer, top) {
            let top = (s as f64).max(st["max"].as_f64().unwrap_or(0.0));
            let bw = ((top + 1.0) / nb as f64).ceil().max(1.0);
            (0.0, bw * ((top + 1.0) / bw).ceil(), bw)
        } else {
            let lo = st["min"].as_f64().unwrap_or(0.0);
            let mut hi = st["max"].as_f64().unwrap_or(1.0);
            if hi <= lo {
                hi = lo + 1.0;
            }
            (lo, hi, (hi - lo) / nb as f64)
        };
        let nbins = ((hi - lo) / bw).round().max(1.0) as usize;
        let mut cnt = vec![0u64; nbins];
        for (&x, &r) in v.iter().zip(&raw) {
            if keep(r) {
                let k = ((x as f64 - lo) / bw).floor() as isize;
                cnt[k.clamp(0, nbins as isize - 1) as usize] += 1;
            }
        }
        let edges: Vec<f64> = (0..=nbins).map(|k| lo + k as f64 * bw).collect();
        out.push(json!({"c": c, "edges": edges, "counts": cnt, "stats": st}));
    }
    Ok(json!({"chans": out}))
}

/// 두 채널 값 쌍의 피어슨 상관 (값을 평균으로 옮겨 계산 → 큰 값에서도 정확)
fn pearson_sel(xa: &[f32], xb: &[f32], ma: f64, mb: f64, sel: impl Fn(f32, f32) -> bool) -> f64 {
    let (mut n, mut sa, mut sb, mut saa, mut sbb, mut sab) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
    for (&a, &b) in xa.iter().zip(xb) {
        if !sel(a, b) {
            continue;
        }
        let (x, y) = (a as f64 - ma, b as f64 - mb);
        n += 1.0;
        sa += x;
        sb += y;
        saa += x * x;
        sbb += y * y;
        sab += x * y;
    }
    if n < 2.0 {
        return f64::NAN;
    }
    let cov = sab - sa * sb / n;
    let va = saa - sa * sa / n;
    let vb = sbb - sb * sb / n;
    if va <= 0.0 || vb <= 0.0 {
        return f64::NAN;
    }
    cov / (va * vb).sqrt()
}

/// Costes 자동 임계값 (Costes et al. 2004, Fiji Coloc 2와 같은 방식):
/// 직교 회귀선 b = m·a + c 위에서 임계값을 이분 탐색. 임계값보다 낮은 화소(a ≤ Ta 또는 b ≤ Tb)의
/// 피어슨 상관이 0 이하가 되는 가장 높은 임계값을 고름. 기울기 |m| ≤ 1이면 A 채널로, 아니면 B 채널로 걸음
#[allow(clippy::too_many_arguments)]
pub fn costes(xa: &[f32], xb: &[f32], ma: f64, mb: f64, m: f64, c: f64, int_a: bool, int_b: bool) -> Option<(f64, f64, f64)> {
    if !(m.is_finite() && m > 0.0 && c.is_finite()) || xa.len() < 3 {
        return None;
    }
    let step_a = m.abs() <= 1.0;
    let src = if step_a { xa } else { xb };
    let (mut smin, mut smax) = (f64::INFINITY, f64::NEG_INFINITY);
    for &v in src {
        smin = smin.min(v as f64);
        smax = smax.max(v as f64);
    }
    if smax <= smin {
        return None;
    }
    let thr = |t: f64| -> (f64, f64) {
        if step_a {
            (t, m * t + c)
        } else {
            ((t - c) / m, t)
        }
    };
    let f = |t: f64| -> f64 {
        let (ta, tb) = thr(t);
        pearson_sel(xa, xb, ma, mb, |a, b| a as f64 <= ta || b as f64 <= tb)
    };
    // 가장 높은 임계값(거의 모든 화소)에서도 상관이 0 이하이면 찾을 수 없음
    if !(f(smax) > 0.0) {
        return None;
    }
    let integer = if step_a { int_a } else { int_b };
    let (mut lo, mut hi) = (smin, smax);
    if integer {
        (lo, hi) = (lo.floor(), hi.ceil());
        while hi - lo > 1.0 {
            let mid = ((lo + hi) / 2.0).floor();
            if f(mid) > 0.0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
    } else {
        let tol = (smax - smin) * 1e-7;
        for _ in 0..64 {
            if hi - lo <= tol {
                break;
            }
            let mid = 0.5 * (lo + hi);
            if f(mid) > 0.0 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
    }
    let (ta, tb) = thr(lo);
    Some((ta, tb, f(lo)))
}

/// Colocalization: 산점도 · Pearson · Manders M1/M2 · 겹침 계수 · Costes 임계값 · Colocalization rate · 면적
pub fn coloc(ana: &Ana, it: &Item, a: &Value) -> Result<Value, Error> {
    let d = it.meta.dims;
    let (ca, cb) = (pu(a, "ca", 0), pu(a, "cb", 1));
    if ca >= d.c || cb >= d.c {
        return Err(Error::msg("채널 번호가 범위를 벗어남"));
    }
    if ca == cb {
        return Err(Error::msg("서로 다른 두 채널을 고르세요"));
    }
    let sh = Shape::parse(a.get("roi"))?;
    if sh.is_line() {
        return Err(Error::msg("Colocalization은 닫힌 ROI나 사진 전체로 구함"));
    }
    let bp = base_p(a);
    let stack = pb(a, "stack", false) && d.z > 1;
    let excl = pb(a, "excl", true);
    let sat = it.meta.sat();
    let mk = mask(&sh, d.x, d.y);
    let zs: Vec<usize> = if stack { (0..d.z).collect() } else { vec![bp.z.min(d.z - 1)] };
    let (mut xa, mut xb): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
    let (mut nexcl, mut npx) = (0usize, 0usize);
    let (la, lb) = (Lv::of(a, ca), Lv::of(a, cb));
    for &z in &zs {
        let va = roi_values(ana, it, P { z, c: ca, ..bp }, &mk)?;
        let vb = roi_values(ana, it, P { z, c: cb, ..bp }, &mk)?;
        npx += va.len();
        for (&x, &y) in va.iter().zip(&vb) {
            if x.is_nan() || y.is_nan() {
                continue;
            }
            if excl && sat.is_some_and(|s| x >= s || y >= s) {
                nexcl += 1;
                continue;
            }
            xa.push(la.map_or(x, |l| l.ap(x)));
            xb.push(lb.map_or(y, |l| l.ap(y)));
        }
    }
    let n = xa.len();
    if n < 3 {
        return Err(Error::msg("ROI 안에 계산할 화소가 너무 적음"));
    }
    let nf = n as f64;
    let ma = xa.iter().map(|&v| v as f64).sum::<f64>() / nf;
    let mb = xb.iter().map(|&v| v as f64).sum::<f64>() / nf;
    let (mut va, mut vb, mut cov) = (0f64, 0f64, 0f64);
    for (&x, &y) in xa.iter().zip(&xb) {
        let (p, q) = (x as f64 - ma, y as f64 - mb);
        va += p * p;
        vb += q * q;
        cov += p * q;
    }
    let r = if va > 0.0 && vb > 0.0 { cov / (va * vb).sqrt() } else { f64::NAN };
    // 직교(전체 최소제곱) 회귀선 b = m·a + c (두 채널을 똑같이 다룸)
    let (slope, icpt) = if cov.abs() > 0.0 {
        let m = ((vb - va) + ((vb - va).powi(2) + 4.0 * cov * cov).sqrt()) / (2.0 * cov);
        (m, mb - m * ma)
    } else {
        (f64::NAN, f64::NAN)
    };
    let (int_a, int_b) = (is_int_lv(it, la), is_int_lv(it, lb));
    let int = is_int(it);
    let mode = ps(a, "thr", "costes");
    let mut note = String::new();
    let (ta, tb, rbelow) = match mode {
        "manual" => (pf(a, "ta", 0.0), pf(a, "tb", 0.0), f64::NAN),
        "none" => (0.0, 0.0, f64::NAN),
        _ => match costes(&xa, &xb, ma, mb, slope, icpt, int_a, int_b) {
            Some(t) => t,
            None => {
                note = "Costes 임계값을 찾지 못함 (두 채널의 양의 상관이 없음)".into();
                (f64::NAN, f64::NAN, f64::NAN)
            }
        },
    };
    let ok = ta.is_finite() && tb.is_finite();
    let (mut sa, mut sb, mut m1n, mut m2n, mut sab, mut saa, mut sbb) = (0f64, 0f64, 0f64, 0f64, 0f64, 0f64, 0f64);
    let (mut ncol, mut nfg, mut na, mut nb) = (0usize, 0usize, 0usize, 0usize);
    for (&x, &y) in xa.iter().zip(&xb) {
        let (p, q) = (x as f64, y as f64);
        sa += p;
        sb += q;
        sab += p * q;
        saa += p * p;
        sbb += q * q;
        if ok {
            let (ha, hb) = (p > ta, q > tb);
            if hb {
                m1n += p;
                nb += 1;
            }
            if ha {
                m2n += q;
                na += 1;
            }
            if ha && hb {
                ncol += 1;
            }
            if ha || hb {
                nfg += 1;
            }
        }
    }
    let r_above = if ok { pearson_sel(&xa, &xb, ma, mb, |p, q| p as f64 > ta && q as f64 > tb) } else { f64::NAN };
    let nn = |v: f64| if v.is_finite() { json!(v) } else { json!(null) };
    let pa = if it.meta.sx > 0.0 { it.meta.sx * if it.meta.sy > 0.0 { it.meta.sy } else { it.meta.sx } } else { 0.0 };
    let (unit_a, vol) = if stack {
        if pa > 0.0 && it.meta.sz > 0.0 {
            ("µm³", pa * it.meta.sz)
        } else {
            ("voxel", 0.0)
        }
    } else if pa > 0.0 {
        ("µm²", pa)
    } else {
        ("px", 0.0)
    };
    let ar = |k: usize| if vol > 0.0 { k as f64 * vol } else { k as f64 };
    // 산점도 범위: 실제 값의 범위 (정수 형식이고 음수가 없으면 0부터)
    let bins = pu(a, "bins", 256).clamp(16, 1024);
    let rng = |v: &[f32]| -> (f64, f64) {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &x in v {
            lo = lo.min(x as f64);
            hi = hi.max(x as f64);
        }
        let lo = if int && lo >= 0.0 { 0.0 } else { lo };
        (lo, if hi > lo { hi } else { lo + 1.0 })
    };
    let (alo, ahi) = rng(&xa);
    let (blo, bhi) = rng(&xb);
    let mut sc = vec![0u32; bins * bins];
    for (&x, &y) in xa.iter().zip(&xb) {
        let i = (((x as f64 - alo) / (ahi - alo)) * bins as f64).floor().clamp(0.0, (bins - 1) as f64) as usize;
        let j = (((y as f64 - blo) / (bhi - blo)) * bins as f64).floor().clamp(0.0, (bins - 1) as f64) as usize;
        sc[j * bins + i] = sc[j * bins + i].saturating_add(1);
    }
    Ok(json!({
        "n": n, "npx": npx, "nexcl": nexcl, "ca": ca, "cb": cb, "stack": stack, "mode": mode, "note": note,
        "pearson": nn(r), "pearsonAbove": nn(r_above), "pearsonBelow": nn(rbelow),
        "m1": if ok && sa != 0.0 { nn(m1n / sa) } else { json!(null) },
        "m2": if ok && sb != 0.0 { nn(m2n / sb) } else { json!(null) },
        "moc": if saa > 0.0 && sbb > 0.0 { nn(sab / (saa * sbb).sqrt()) } else { json!(null) },
        "ta": nn(ta), "tb": nn(tb), "slope": nn(slope), "intercept": nn(icpt),
        "rate": if ok && nfg > 0 { nn(100.0 * ncol as f64 / nfg as f64) } else { json!(null) },
        "nColoc": ncol, "nFg": nfg, "nA": na, "nB": nb,
        "areaRoi": ar(npx), "areaUsed": ar(n), "areaColoc": ar(ncol), "areaFg": ar(nfg), "areaBg": ar(n - nfg.min(n)), "areaUnit": unit_a,
        "meanA": ma, "meanB": mb,
        "scatter": {"bins": bins, "alo": alo, "ahi": ahi, "blo": blo, "bhi": bhi, "counts": sc}
    }))
}
