//! 분석(Analysis): 자동 객체 분석 (2D · 3D)
//! 1 입력(사진·면·채널 정렬) → 2 Pre-filter → 3 Threshold → 4 Binary(Fill holes·Split touching) → 5 채널 논리 → 6 수동 편집
//! → 7 측정 범위·테두리 객체 → 8 Reference(부모 객체) → 9 분류 → 10 측정표 (11 설정 저장·Excel 리포트는 화면에서)
//! 같은 설정으로 다시 부르면 저장해 둔 중간 결과를 씀 (단계마다 설정 문자열이 열쇠)
//! 좌표: 화소 (i, j)의 가운데 = (i + 0.5, j + 0.5)

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use rayon::prelude::*;
use serde_json::{json, Value};

use super::meta::{Chan, DType, Dims, P};
use super::ops::filt::{self, Rank};
use super::ops::{fft, pb, pf, ps, pu};
use super::quant::{self, Lv, Shape};
use super::salg::{self, Grid};
use super::{Ana, Ctx, Item};
use crate::Error;

/* ---------- 중간 결과 보관 (최근에 쓴 것부터 남김) ---------- */
pub struct Store {
    m: Mutex<StoreIn>,
}
struct Ent {
    v: Arc<dyn Any + Send + Sync>,
    bytes: usize,
    tick: u64,
}
struct StoreIn {
    map: HashMap<String, Ent>,
    tick: u64,
    bytes: usize,
    budget: usize,
}
impl Store {
    pub fn new(budget: usize) -> Store {
        Store { m: Mutex::new(StoreIn { map: HashMap::new(), tick: 0, bytes: 0, budget }) }
    }
    fn get<T: Any + Send + Sync>(&self, k: &str) -> Option<Arc<T>> {
        let mut s = self.m.lock().unwrap();
        s.tick += 1;
        let t = s.tick;
        let e = s.map.get_mut(k)?;
        e.tick = t;
        e.v.clone().downcast::<T>().ok()
    }
    fn put<T: Any + Send + Sync>(&self, k: String, v: Arc<T>, bytes: usize) {
        let mut s = self.m.lock().unwrap();
        s.tick += 1;
        let t = s.tick;
        if let Some(o) = s.map.insert(k, Ent { v, bytes, tick: t }) {
            s.bytes -= o.bytes;
        }
        s.bytes += bytes;
        while s.bytes > s.budget && s.map.len() > 1 {
            let old = s.map.iter().filter(|(_, e)| e.tick != t).min_by_key(|(_, e)| e.tick).map(|(k, _)| k.clone());
            match old {
                Some(k) => {
                    if let Some(e) = s.map.remove(&k) {
                        s.bytes -= e.bytes;
                    }
                }
                None => break,
            }
        }
    }
    pub fn drop_id(&self, id: u32) {
        let mut s = self.m.lock().unwrap();
        let p = format!("{}:", id);
        let gone: Vec<String> = s.map.keys().filter(|k| k.starts_with(&p)).cloned().collect();
        for k in gone {
            if let Some(e) = s.map.remove(&k) {
                s.bytes -= e.bytes;
            }
        }
    }
}

trait Sz {
    fn sz(&self) -> usize;
}
impl Sz for Vec<f32> {
    fn sz(&self) -> usize {
        self.len() * 4
    }
}
impl Sz for Vec<u8> {
    fn sz(&self) -> usize {
        self.len()
    }
}
impl Sz for (f64, f64) {
    fn sz(&self) -> usize {
        16
    }
}

fn memo<T: Any + Send + Sync + Sz>(st: &Store, k: String, f: impl FnOnce() -> Result<T, Error>) -> Result<Arc<T>, Error> {
    if let Some(v) = st.get::<T>(&k) {
        return Ok(v);
    }
    let v = Arc::new(f()?);
    let b = v.sz();
    st.put(k, v.clone(), b);
    Ok(v)
}

/* ---------- 설정 ---------- */
pub struct Spec {
    id: u32,
    d3: bool,
    z: usize,
    t: usize,
    m: usize,
    nzi: usize,
    proj: String,
    align: bool,
    aref: usize,
    chans: Vec<Value>,
    obj: Value,
    edits: Value,
    frame: Value,
    border: bool,
    zborder: bool,
    smin: f64,
    smax: f64,
    full: bool,
    refp: Value,
    classes: Value,
    mch: Vec<usize>,
    pub g: Grid,
    sx: f64,
    sy: f64,
    sz: f64,
    /// 채널마다 화면 min·max (값 기준이 '화면에 보이는 대로'일 때)
    lv: Vec<Option<Lv>>,
}

impl Spec {
    pub fn new(it: &Item, p: &Value) -> Result<Spec, Error> {
        let d = it.meta.dims;
        let d3 = ps(p, "mode", "2d") == "3d" && d.z > 1;
        let (t, m) = (pu(p, "t", 0).min(d.t - 1), pu(p, "m", 0).min(d.m - 1));
        let z = pu(p, "z", 0).min(d.z - 1);
        let proj = if d.z > 1 && !d3 { ps(p, "proj", "none").to_string() } else { "none".to_string() };
        let nz = if d3 { d.z } else { 1 };
        let sx = if it.meta.sx > 0.0 { it.meta.sx } else { 0.0 };
        let sy = if it.meta.sy > 0.0 { it.meta.sy } else { sx };
        let sz = if it.meta.sz > 0.0 { it.meta.sz } else { sx };
        let al = p.get("align").cloned().unwrap_or(Value::Null);
        let size = p.get("size").cloned().unwrap_or(Value::Null);
        let mut mch: Vec<usize> = p.get("mch").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).filter(|&c| c < d.c).collect()).unwrap_or_default();
        if mch.is_empty() {
            mch = (0..d.c).collect();
        }
        let conn = pu(p, "conn", if d3 { 26 } else { 8 });
        let fr = p.get("frame").cloned().unwrap_or(Value::Null);
        Ok(Spec {
            id: it.id,
            d3,
            z,
            t,
            m,
            nzi: d.z,
            proj,
            align: pb(&al, "on", false) && d.c > 1,
            aref: pu(&al, "ref", 0).min(d.c - 1),
            chans: p.get("chans").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
            obj: p.get("obj").cloned().unwrap_or(json!({"a": 0, "op": "only"})),
            edits: p.get("edits").cloned().unwrap_or(json!([])),
            frame: fr.get("roi").cloned().unwrap_or(Value::Null),
            border: pb(&fr, "border", false),
            zborder: pb(&fr, "zborder", false),
            smin: pf(&size, "min", 0.0).max(0.0),
            smax: pf(&size, "max", 0.0).max(0.0),
            full: conn == 8 || conn == 26,
            refp: p.get("ref").cloned().unwrap_or(json!({"on": false})),
            classes: p.get("classes").cloned().unwrap_or(json!([])),
            mch,
            g: Grid { w: d.x, h: d.y, nz },
            sx,
            sy,
            sz,
            lv: (0..d.c).map(|c| Lv::of(p, c)).collect(),
        })
    }
    fn ch(&self, c: usize) -> Value {
        self.chans.get(c).cloned().unwrap_or(Value::Null)
    }
    fn sub(&self, c: usize, k: &str) -> Value {
        self.ch(c).get(k).cloned().unwrap_or(Value::Null)
    }
    /// 객체를 찾는 데 쓸 min·max. '표시 min' 임계값은 원래 값에서 min보다 밝은 곳을 고르므로 적용하지 않음
    fn lv_seg(&self, c: usize) -> Option<Lv> {
        if ps(&self.sub(c, "thr"), "m", "otsu") == "disp" {
            None
        } else {
            self.lv[c]
        }
    }
    fn kraw(&self, c: usize) -> String {
        if self.d3 {
            format!("{}:in3:{}:{}:{}", self.id, self.t, self.m, c)
        } else if self.proj != "none" {
            format!("{}:inp:{}:{}:{}:{}", self.id, self.proj, self.t, self.m, c)
        } else {
            format!("{}:in:{}:{}:{}:{}", self.id, self.z, self.t, self.m, c)
        }
    }
    fn shifted(&self, c: usize) -> bool {
        self.align && c != self.aref
    }
    fn kin(&self, c: usize, lv: Option<Lv>) -> String {
        let k = match lv {
            Some(l) => format!("{}:lv{}:{}", self.kraw(c), l.lo, l.hi),
            None => self.kraw(c),
        };
        if self.shifted(c) {
            format!("{}:al{}", k, self.aref)
        } else {
            k
        }
    }
    fn kpre(&self, c: usize) -> String {
        format!("{}|pre:{}", self.kin(c, self.lv_seg(c)), self.sub(c, "pre"))
    }
    fn kthr(&self, c: usize) -> String {
        format!("{}|thr:{}|fr:{}", self.kpre(c), self.sub(c, "thr"), self.frame)
    }
    fn kbin(&self, c: usize) -> String {
        format!("{}|bin:{}", self.kthr(c), self.sub(c, "bin"))
    }
    fn kexpr(&self, e: &Value) -> String {
        let (a, op, b) = expr_of(e);
        if op == "only" {
            self.kbin(a)
        } else {
            format!("({})#{}#({})", self.kbin(a), op, self.kbin(b))
        }
    }
    fn ref_on(&self) -> bool {
        pb(&self.refp, "on", false)
    }
    fn need(&self) -> bool {
        self.ref_on() && pb(&self.refp, "need", true)
    }
    fn kpar(&self) -> String {
        format!("{}:par|{}|fr:{}|b:{}{}|s:{}:{}|f:{}", self.id, self.kexpr(&self.refp), self.frame, self.border, self.zborder, pf(&self.refp, "min", 0.0), pf(&self.refp, "max", 0.0), self.full)
    }
    fn kobj(&self) -> String {
        let need = if self.need() { format!("|need|{}", self.kpar()) } else { String::new() };
        format!("{}:obj|{}|ed:{}|fr:{}|b:{}{}|s:{}:{}|f:{}{}", self.id, self.kexpr(&self.obj), self.edits, self.frame, self.border, self.zborder, self.smin, self.smax, self.full, need)
    }
    fn kmeas(&self) -> String {
        let par = if self.ref_on() { self.kpar() } else { String::new() };
        format!("{}:meas|{}|{}|cl:{}|mc:{:?}|lv:{:?}", self.id, self.kobj(), par, self.classes, self.mch, self.lv)
    }
    /// 화소 하나의 넓이·부피 (µm², µm³). 배율을 모르면 1
    fn unit_px(&self) -> f64 {
        if self.sx > 0.0 {
            if self.d3 {
                self.sx * self.sy * self.sz
            } else {
                self.sx * self.sy
            }
        } else {
            1.0
        }
    }
    /// 거리 지도용 화소 간격 비 [1, y/x, z/x]
    fn ratio(&self) -> [f64; 3] {
        if self.sx > 0.0 {
            [1.0, self.sy / self.sx, if self.d3 { self.sz / self.sx } else { 1.0 }]
        } else {
            [1.0, 1.0, 1.0]
        }
    }
}

fn expr_of(e: &Value) -> (usize, String, usize) {
    (pu(e, "a", 0), ps(e, "op", "only").to_string(), pu(e, "b", 1))
}

/* ---------- 1 입력 ---------- */
fn raw_in(ana: &Ana, it: &Item, sp: &Spec, c: usize) -> Result<Arc<Vec<f32>>, Error> {
    let bp = P { m: sp.m, t: sp.t, z: sp.z, c };
    if sp.d3 {
        return memo(&ana.seg, sp.kraw(c), || {
            let pl = sp.g.w * sp.g.h;
            let mut v = vec![0f32; pl * sp.g.nz];
            for z in 0..sp.g.nz {
                let a = ana.plane(it, P { z, ..bp })?;
                v[z * pl..(z + 1) * pl].copy_from_slice(&a);
            }
            Ok(v)
        });
    }
    if sp.proj != "none" {
        return memo(&ana.seg, sp.kraw(c), || {
            let pl = sp.g.w * sp.g.h;
            let mx = sp.proj == "max";
            let mut v = vec![if mx { f32::MIN } else { 0.0 }; pl];
            for z in 0..sp.nzi {
                let a = ana.plane(it, P { z, ..bp })?;
                for (o, &x) in v.iter_mut().zip(a.iter()) {
                    if mx {
                        *o = o.max(x);
                    } else {
                        *o += x;
                    }
                }
            }
            if !mx {
                let k = sp.nzi as f32;
                v.iter_mut().for_each(|x| *x /= k);
            }
            Ok(v)
        });
    }
    ana.plane(it, bp)
}

/// 2D 그림(3D는 최대 투영) — 채널 어긋남을 재는 데 씀
fn flat(sp: &Spec, v: &[f32]) -> Vec<f32> {
    let pl = sp.g.w * sp.g.h;
    if sp.g.nz == 1 {
        return v.to_vec();
    }
    let mut o = v[..pl].to_vec();
    for z in 1..sp.g.nz {
        for (a, &b) in o.iter_mut().zip(&v[z * pl..(z + 1) * pl]) {
            *a = a.max(b);
        }
    }
    o
}

fn shrink(v: &[f32], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
    if f <= 1 {
        return (v.to_vec(), w, h);
    }
    let (sw, sh) = (w / f, h / f);
    let mut o = vec![0f32; sw * sh];
    for y in 0..sh {
        for x in 0..sw {
            let mut s = 0f64;
            for j in 0..f {
                for i in 0..f {
                    s += v[(y * f + j) * w + x * f + i] as f64;
                }
            }
            o[y * sw + x] = (s / (f * f) as f64) as f32;
        }
    }
    (o, sw, sh)
}

/// 채널 c를 기준 채널에 맞추는 이동량 (dx, dy) px: c'(x) = c(x − d)
fn shift_of(ana: &Ana, it: &Item, sp: &Spec, c: usize) -> Result<Arc<(f64, f64)>, Error> {
    memo(&ana.seg, format!("{}:sh{}", sp.kraw(c), sp.aref), || {
        let (w, h) = (sp.g.w, sp.g.h);
        let a = flat(sp, &raw_in(ana, it, sp, sp.aref)?);
        let b = flat(sp, &raw_in(ana, it, sp, c)?);
        let f = (w.max(h)).div_ceil(2048).max(1);
        let (sa, sw, sh) = shrink(&a, w, h, f);
        let (sb, _, _) = shrink(&b, w, h, f);
        if sw < 8 || sh < 8 {
            return Ok((0.0, 0.0));
        }
        let (dx, dy, _) = fft::phase_corr(&sa, &sb, sw, sh, 20);
        Ok((dx * f as f64, dy * f as f64))
    })
}

fn bilinear(s: &[f32], w: usize, h: usize, x: f64, y: f64) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f64);
    let y = y.clamp(0.0, (h - 1) as f64);
    let (i0, j0) = (x.floor() as usize, y.floor() as usize);
    let (i1, j1) = ((i0 + 1).min(w - 1), (j0 + 1).min(h - 1));
    let (fx, fy) = ((x - i0 as f64) as f32, (y - j0 as f64) as f32);
    let a = s[j0 * w + i0] * (1.0 - fx) + s[j0 * w + i1] * fx;
    let b = s[j1 * w + i0] * (1.0 - fx) + s[j1 * w + i1] * fx;
    a * (1.0 - fy) + b * fy
}

/// 화면의 min·max를 적용한 입력 (면마다 적용한 뒤 투영)
fn lv_in(ana: &Ana, it: &Item, sp: &Spec, c: usize, lv: Option<Lv>) -> Result<Arc<Vec<f32>>, Error> {
    let Some(l) = lv else { return raw_in(ana, it, sp, c) };
    let k = format!("{}:lv{}:{}", sp.kraw(c), l.lo, l.hi);
    if sp.proj == "mean" && !sp.d3 {
        return memo(&ana.seg, k, || {
            let mut v = vec![0f32; sp.g.w * sp.g.h];
            for z in 0..sp.nzi {
                let a = ana.plane(it, P { m: sp.m, t: sp.t, z, c })?;
                v.iter_mut().zip(a.iter()).for_each(|(o, &x)| *o += l.ap(x));
            }
            let n = sp.nzi as f32;
            v.iter_mut().for_each(|x| *x /= n);
            Ok(v)
        });
    }
    memo(&ana.seg, k, || Ok(raw_in(ana, it, sp, c)?.iter().map(|&x| l.ap(x)).collect::<Vec<f32>>()))
}

pub fn input(ana: &Ana, it: &Item, sp: &Spec, c: usize, lv: Option<Lv>) -> Result<Arc<Vec<f32>>, Error> {
    if !sp.shifted(c) {
        return lv_in(ana, it, sp, c, lv);
    }
    memo(&ana.seg, sp.kin(c, lv), || {
        let (dx, dy) = *shift_of(ana, it, sp, c)?;
        let src = lv_in(ana, it, sp, c, lv)?;
        let (w, h) = (sp.g.w, sp.g.h);
        let pl = w * h;
        let mut o = vec![0f32; src.len()];
        o.par_chunks_mut(w).enumerate().for_each(|(r, row)| {
            let (z, y) = (r / h, r % h);
            let s = &src[z * pl..(z + 1) * pl];
            for (x, v) in row.iter_mut().enumerate() {
                *v = bilinear(s, w, h, x as f64 - dx, y as f64 - dy);
            }
        });
        Ok(o)
    })
}

/* ---------- 2 Pre-filter: 배경 빼기(Rolling ball) · 부드럽게(Gaussian · Median) ---------- */
fn pre(ana: &Ana, it: &Item, sp: &Spec, c: usize, ctx: &Ctx) -> Result<Arc<Vec<f32>>, Error> {
    let p = sp.sub(c, "pre");
    let bg = pf(&p, "bg", 0.0);
    let sm = ps(&p, "sm", "none").to_string();
    let s = pf(&p, "s", 1.0);
    if bg <= 0.0 && (sm == "none" || s <= 0.0) {
        return input(ana, it, sp, c, sp.lv_seg(c));
    }
    memo(&ana.seg, sp.kpre(c), || {
        let src = input(ana, it, sp, c, sp.lv_seg(c))?;
        let (w, h) = (sp.g.w, sp.g.h);
        let pl = w * h;
        let mut out = vec![0f32; src.len()];
        for z in 0..sp.g.nz {
            ctx.check()?;
            let mut v = src[z * pl..(z + 1) * pl].to_vec();
            if bg > 0.0 {
                let b = filt::rollball_bg(&v, w, h, bg, false, true);
                for (x, &y) in v.iter_mut().zip(&b) {
                    *x = (*x - y).max(0.0);
                }
            }
            if s > 0.0 {
                v = match sm.as_str() {
                    "gauss" => filt::gauss2d(&v, w, h, s),
                    "median" => filt::rank2d(&v, w, h, s.round().max(1.0) as usize, Rank::Median),
                    _ => v,
                };
            }
            out[z * pl..(z + 1) * pl].copy_from_slice(&v);
        }
        Ok(out)
    })
}

/* ---------- 측정 범위 (2D 마스크, 3D는 모든 면에 같게) ---------- */
fn frame_plane(sp: &Spec) -> Result<Option<Vec<u8>>, Error> {
    if sp.frame.is_null() {
        return Ok(None);
    }
    let sh = Shape::parse(Some(&sp.frame))?;
    if matches!(sh, Shape::All) || sh.is_line() {
        return Ok(None);
    }
    let (w, h) = (sp.g.w, sp.g.h);
    let mk = quant::mask(&sh, w, h);
    let mut f = vec![0u8; w * h];
    for j in 0..mk.h {
        for i in 0..mk.w {
            if mk.at(i, j) {
                f[(mk.y0 + j) * w + mk.x0 + i] = 1;
            }
        }
    }
    Ok(Some(f))
}

/* ---------- 3 Threshold ---------- */
pub struct ThrOut {
    pub t: f64,
    pub method: String,
    pub mask: Arc<Vec<u8>>,
    pub fg: usize,
    pub total: usize,
    pub int: bool,
    pub dh: Vec<u64>,
    pub dlo: f64,
    pub dhi: f64,
}
impl Sz for ThrOut {
    fn sz(&self) -> usize {
        self.mask.len() + 4096
    }
}

fn thr_of(ana: &Ana, it: &Item, sp: &Spec, c: usize, ctx: &Ctx) -> Result<Arc<ThrOut>, Error> {
    memo(&ana.seg, sp.kthr(c), || {
        let v = pre(ana, it, sp, c, ctx)?;
        ctx.check()?;
        let tp = sp.sub(c, "thr");
        let method = ps(&tp, "m", "otsu").to_string();
        let dark = pb(&tp, "dark", false);
        let pl = sp.g.w * sp.g.h;
        let fr = frame_plane(sp)?;
        let sel: Vec<f32>;
        let vals: &[f32] = match &fr {
            Some(f) => {
                sel = v.iter().enumerate().filter(|(i, _)| f[i % pl] != 0).map(|(_, &x)| x).collect();
                &sel
            }
            None => &v,
        };
        let int = salg::integral(vals);
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        let mut first = f64::NAN;
        for &x in vals {
            if x.is_finite() {
                if first.is_nan() {
                    first = x as f64;
                }
                lo = lo.min(x as f64);
                hi = hi.max(x as f64);
            }
        }
        if !(hi >= lo) {
            return Err(Error::msg("값이 있는 화소가 없음"));
        }
        let t = if method == "manual" || method == "disp" {
            pf(&tp, "v", (lo + hi) / 2.0)
        } else if lo == hi {
            lo
        } else {
            match method.as_str() {
                "li" => salg::li(vals, int),
                m => {
                    let h = salg::hist_sk(vals, int).ok_or_else(|| Error::msg("값이 있는 화소가 없음"))?;
                    match m {
                        "triangle" => salg::triangle(&h, first),
                        "yen" => salg::yen(&h),
                        "isodata" => salg::isodata(&h).ok_or_else(|| Error::msg("IsoData 임계값을 찾지 못함 (다른 방법을 고르세요)"))?,
                        _ => salg::otsu(&h),
                    }
                }
            }
        };
        let mut mask = vec![0u8; v.len()];
        let mut fg = 0usize;
        for (o, &x) in mask.iter_mut().zip(v.iter()) {
            let on = x.is_finite() && if dark { (x as f64) <= t } else { (x as f64) > t };
            if on {
                *o = 1;
                fg += 1;
            }
        }
        // 화면용 히스토그램 (256칸)
        let mut dh = vec![0u64; 256];
        let span = (hi - lo).max(1e-12);
        for &x in vals {
            if x.is_finite() {
                let k = (((x as f64 - lo) / span) * 256.0) as usize;
                dh[k.min(255)] += 1;
            }
        }
        Ok(ThrOut { t, method, mask: Arc::new(mask), fg, total: v.len(), int, dh, dlo: lo, dhi: hi })
    })
}

/* ---------- 4 Binary ---------- */
fn bin_of(ana: &Ana, it: &Item, sp: &Spec, c: usize, ctx: &Ctx) -> Result<Arc<Vec<u8>>, Error> {
    let th = thr_of(ana, it, sp, c, ctx)?;
    let b = sp.sub(c, "bin");
    let (open, close, fill, split, h) = (pf(&b, "open", 0.0), pf(&b, "close", 0.0), pb(&b, "fill", false), pb(&b, "split", false), pf(&b, "h", 1.0));
    if open <= 0.0 && close <= 0.0 && !fill && !split {
        return Ok(th.mask.clone());
    }
    memo(&ana.seg, sp.kbin(c), || {
        let mut m = (*th.mask).clone();
        let (w, hh) = (sp.g.w, sp.g.h);
        m.par_chunks_mut(w * hh).for_each(|pl| {
            if open > 0.0 {
                salg::erode(pl, w, hh, open);
                salg::dilate(pl, w, hh, open);
            }
            if close > 0.0 {
                salg::dilate(pl, w, hh, close);
                salg::erode(pl, w, hh, close);
            }
            if fill {
                salg::fill_holes(pl, w, hh);
            }
        });
        ctx.check()?;
        if split {
            salg::split(&mut m, sp.g, h.max(0.05), sp.ratio());
        }
        Ok(m)
    })
}

/* ---------- 5 채널 논리 ---------- */
fn expr_mask(ana: &Ana, it: &Item, sp: &Spec, e: &Value, ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let (a, op, b) = expr_of(e);
    let nc = it.meta.dims.c;
    if a >= nc {
        return Err(Error::msg("객체 채널이 없음"));
    }
    let ma = bin_of(ana, it, sp, a, ctx)?;
    if op == "only" || b >= nc {
        return Ok((*ma).clone());
    }
    let mb = bin_of(ana, it, sp, b, ctx)?;
    Ok(ma
        .iter()
        .zip(mb.iter())
        .map(|(&x, &y)| {
            let (x, y) = (x != 0, y != 0);
            (match op.as_str() {
                "and" => x && y,
                "or" => x || y,
                "sub" => x && !y,
                "xor" => x != y,
                _ => x,
            }) as u8
        })
        .collect())
}

/* ---------- 6 수동 편집 ---------- */
fn pts_of(e: &Value) -> Vec<(f64, f64)> {
    e.get("pts").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|p| { let p = p.as_array()?; Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?)) }).collect()).unwrap_or_default()
}

fn apply_edits(m: &mut [u8], sp: &Spec) {
    let (w, h) = (sp.g.w, sp.g.h);
    let pl = w * h;
    let Some(list) = sp.edits.as_array() else { return };
    for e in list {
        let z = if sp.d3 { pu(e, "z", 0).min(sp.g.nz - 1) } else { 0 };
        let off = z * pl;
        match ps(e, "k", "") {
            "del" => {
                let (x, y) = (pf(e, "x", -1.0), pf(e, "y", -1.0));
                if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h {
                    salg::flood_clear(m, sp.g, off + y as usize * w + x as usize, sp.full);
                }
            }
            k @ ("add" | "erase") => {
                let p = pts_of(e);
                if p.len() < 3 {
                    continue;
                }
                let mk = quant::mask(&Shape::Poly(p), w, h);
                let val = (k == "add") as u8;
                for j in 0..mk.h {
                    for i in 0..mk.w {
                        if mk.at(i, j) {
                            m[off + (mk.y0 + j) * w + mk.x0 + i] = val;
                        }
                    }
                }
            }
            "cut" => {
                let p = pts_of(e);
                let r = (pf(e, "w", 1.5) / 2.0).max(0.75);
                for s in p.windows(2) {
                    let ((x0, y0), (x1, y1)) = (s[0], s[1]);
                    let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
                    let n = (len * 4.0).ceil().max(1.0) as usize;
                    for k in 0..=n {
                        let t = k as f64 / n as f64;
                        let (cx, cy) = (x0 + t * (x1 - x0), y0 + t * (y1 - y0));
                        let (i0, i1) = ((cx - r - 0.5).floor().max(0.0) as usize, ((cx + r - 0.5).ceil() as isize).clamp(0, w as isize - 1) as usize);
                        let (j0, j1) = ((cy - r - 0.5).floor().max(0.0) as usize, ((cy + r - 0.5).ceil() as isize).clamp(0, h as isize - 1) as usize);
                        for j in j0..=j1 {
                            for i in i0..=i1 {
                                if (i as f64 + 0.5 - cx).powi(2) + (j as f64 + 0.5 - cy).powi(2) <= r * r {
                                    m[off + j * w + i] = 0;
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/* ---------- 7·8 측정 범위·테두리 · 연결 성분 · 크기 ---------- */
pub struct Lab {
    pub lab: Vec<u32>,
    pub n: u32,
}
impl Sz for Lab {
    fn sz(&self) -> usize {
        self.lab.len() * 4
    }
}

fn finish_labels(sp: &Spec, mut m: Vec<u8>, smin: f64, smax: f64) -> Result<Lab, Error> {
    let fr = frame_plane(sp)?;
    let (w, h, nz) = (sp.g.w, sp.g.h, sp.g.nz);
    let pl = w * h;
    if let Some(f) = &fr {
        for (i, v) in m.iter_mut().enumerate() {
            if f[i % pl] == 0 {
                *v = 0;
            }
        }
    }
    let (mut lab, n) = salg::label(&m, sp.g, sp.full);
    let n1 = n as usize + 1;
    let mut cnt = vec![0u64; n1];
    let mut touch = vec![false; n1];
    for z in 0..nz {
        for y in 0..h {
            for x in 0..w {
                let i = z * pl + y * w + x;
                let l = lab[i] as usize;
                if l == 0 {
                    continue;
                }
                cnt[l] += 1;
                if sp.border && !touch[l] {
                    let mut t = x == 0 || y == 0 || x == w - 1 || y == h - 1 || (sp.zborder && (z == 0 || z == nz - 1));
                    if !t {
                        if let Some(f) = &fr {
                            let k = y * w + x;
                            t = f[k - 1] == 0 || f[k + 1] == 0 || f[k - w] == 0 || f[k + w] == 0;
                        }
                    }
                    if t {
                        touch[l] = true;
                    }
                }
            }
        }
    }
    let up = sp.unit_px();
    // 크기 비교는 반올림 오차만큼 너그럽게 (경계값과 같은 크기는 남김)
    let (lo, hi) = (smin * (1.0 - 1e-9), smax * (1.0 + 1e-9));
    let keep: Vec<bool> = (0..n1).map(|l| l > 0 && !touch[l] && cnt[l] as f64 * up >= lo && (smax <= 0.0 || cnt[l] as f64 * up <= hi)).collect();
    let n2 = salg::relabel(&mut lab, &keep);
    Ok(Lab { lab, n: n2 })
}

fn parents(ana: &Ana, it: &Item, sp: &Spec, ctx: &Ctx) -> Result<Arc<Lab>, Error> {
    memo(&ana.seg, sp.kpar(), || {
        let m = expr_mask(ana, it, sp, &sp.refp, ctx)?;
        finish_labels(sp, m, pf(&sp.refp, "min", 0.0).max(0.0), pf(&sp.refp, "max", 0.0).max(0.0))
    })
}

/// 부모 객체 번호: 자식 화소와 가장 많이 겹친 부모 (같으면 번호가 작은 쪽)
fn parent_of(ob: &Lab, par: &Lab) -> Vec<u32> {
    let mut maps: Vec<HashMap<u32, u32>> = vec![HashMap::new(); ob.n as usize + 1];
    for (&a, &b) in ob.lab.iter().zip(par.lab.iter()) {
        if a != 0 && b != 0 {
            *maps[a as usize].entry(b).or_insert(0) += 1;
        }
    }
    maps.iter().map(|m| m.iter().max_by(|x, y| x.1.cmp(y.1).then(y.0.cmp(x.0))).map(|(&k, _)| k).unwrap_or(0)).collect()
}

pub fn objects(ana: &Ana, it: &Item, sp: &Spec, ctx: &Ctx) -> Result<Arc<Lab>, Error> {
    memo(&ana.seg, sp.kobj(), || {
        let mut m = expr_mask(ana, it, sp, &sp.obj, ctx)?;
        apply_edits(&mut m, sp);
        ctx.check()?;
        let mut lb = finish_labels(sp, m, sp.smin, sp.smax)?;
        if sp.need() {
            let par = parents(ana, it, sp, ctx)?;
            let po = parent_of(&lb, &par);
            let keep: Vec<bool> = (0..=lb.n as usize).map(|l| l > 0 && po[l] != 0).collect();
            lb.n = salg::relabel(&mut lb.lab, &keep);
        }
        Ok(lb)
    })
}

/* ---------- 9·10 측정 · 분류 ---------- */
pub struct Meas {
    pub rows: Vec<Value>,
    pub prows: Vec<Value>,
    pub summary: Value,
    pub cls: Vec<u16>,
    pub parent: Vec<u32>,
    pub ccol: Vec<[u8; 3]>,
}
impl Sz for Meas {
    fn sz(&self) -> usize {
        self.rows.len() * 600 + self.prows.len() * 200 + self.cls.len() * 6 + 1024
    }
}

#[derive(Clone)]
struct Acc {
    n: u64,
    s: [f64; 3],
    ss: [f64; 3],
    sxy: f64,
    lo: [usize; 3],
    hi: [usize; 3],
}
impl Default for Acc {
    fn default() -> Acc {
        Acc { n: 0, s: [0.0; 3], ss: [0.0; 3], sxy: 0.0, lo: [usize::MAX; 3], hi: [0; 3] }
    }
}
#[derive(Clone)]
struct IAcc {
    s: f64,
    s2: f64,
    lo: f64,
    hi: f64,
    /// max로 잘린 화소 수 (값 기준이 화면 min·max일 때)
    top: u64,
}

fn hexcol(s: &str) -> Option<[u8; 3]> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn r6(v: f64) -> Value {
    if v.is_finite() {
        json!((v * 1e6).round() / 1e6)
    } else {
        Value::Null
    }
}

pub fn meas(ana: &Ana, it: &Item, sp: &Spec, ctx: &Ctx) -> Result<Arc<Meas>, Error> {
    memo(&ana.seg, sp.kmeas(), || {
        let ob = objects(ana, it, sp, ctx)?;
        let par = if sp.ref_on() { Some(parents(ana, it, sp, ctx)?) } else { None };
        let n = ob.n as usize;
        let (w, h, nz) = (sp.g.w, sp.g.h, sp.g.nz);
        let pl = w * h;
        let data: Vec<Arc<Vec<f32>>> = sp.mch.iter().map(|&c| input(ana, it, sp, c, sp.lv[c])).collect::<Result<_, _>>()?;
        ctx.check()?;
        let nc = data.len();
        // max보다 밝은 화소를 세려면 원래 값이 필요함
        let raws: Vec<Option<(Arc<Vec<f32>>, f32)>> = sp.mch.iter().map(|&c| sp.lv[c].filter(|l| l.hi.is_finite()).map(|l| input(ana, it, sp, c, None).map(|r| (r, l.hi))).transpose()).collect::<Result<_, _>>()?;
        let mut acc = vec![Acc::default(); n + 1];
        let mut ia = vec![vec![IAcc { s: 0.0, s2: 0.0, lo: f64::INFINITY, hi: f64::NEG_INFINITY, top: 0 }; nc]; n + 1];
        for z in 0..nz {
            for y in 0..h {
                for x in 0..w {
                    let i = z * pl + y * w + x;
                    let l = ob.lab[i] as usize;
                    if l == 0 {
                        continue;
                    }
                    let a = &mut acc[l];
                    a.n += 1;
                    let q = [x as f64, y as f64, z as f64];
                    for k in 0..3 {
                        a.s[k] += q[k];
                        a.ss[k] += q[k] * q[k];
                    }
                    a.sxy += q[0] * q[1];
                    let qi = [x, y, z];
                    for k in 0..3 {
                        a.lo[k] = a.lo[k].min(qi[k]);
                        a.hi[k] = a.hi[k].max(qi[k]);
                    }
                    for (k, d) in data.iter().enumerate() {
                        let v = d[i] as f64;
                        let b = &mut ia[l][k];
                        b.s += v;
                        b.s2 += v * v;
                        b.lo = b.lo.min(v);
                        b.hi = b.hi.max(v);
                        b.top += raws[k].as_ref().is_some_and(|(r, h)| r[i] > *h) as u64;
                    }
                }
            }
        }
        let parent = match &par {
            Some(p) => parent_of(&ob, p),
            None => vec![0; n + 1],
        };
        let cal = sp.sx > 0.0;
        let (lx, ly, lz) = if cal { (sp.sx, sp.sy, sp.sz) } else { (1.0, 1.0, 1.0) };
        let up = sp.unit_px();
        let lab = &ob.lab;
        let rows: Vec<Value> = (1..=n)
            .into_par_iter()
            .map(|l| {
                let a = &acc[l];
                let cnt = a.n as f64;
                let mx = [a.s[0] / cnt, a.s[1] / cnt, a.s[2] / cnt];
                let (bx, by, bz) = (a.lo[0], a.lo[1], a.lo[2]);
                let (bw, bh, bd) = (a.hi[0] - bx + 1, a.hi[1] - by + 1, a.hi[2] - bz + 1);
                let mut r = json!({"id": l, "parent": parent[l], "x": r6((mx[0] + 0.5) * lx), "y": r6((mx[1] + 0.5) * ly), "bx": bx, "by": by, "bw": bw, "bh": bh, "npx": a.n});
                let o = r.as_object_mut().unwrap();
                if sp.d3 {
                    let get = |x: i64, y: i64, z: i64| x >= 0 && y >= 0 && z >= 0 && (x as usize) < w && (y as usize) < h && (z as usize) < nz && lab[(z as usize) * pl + (y as usize) * w + x as usize] == l as u32;
                    let surf = salg::surface(&get, bx as i64, by as i64, bz as i64, bw as i64, bh as i64, bd as i64, [lx, ly, lz]);
                    let vol = cnt * up;
                    o.insert("z".into(), r6((mx[2] + 0.5) * lz));
                    o.insert("bz".into(), json!(bz));
                    o.insert("bd".into(), json!(bd));
                    o.insert("vol".into(), r6(vol));
                    o.insert("surf".into(), r6(surf));
                    o.insert("spher".into(), r6(if surf > 0.0 { std::f64::consts::PI.powf(1.0 / 3.0) * (6.0 * vol).powf(2.0 / 3.0) / surf } else { f64::NAN }));
                    o.insert("eqd".into(), r6((6.0 * vol / std::f64::consts::PI).powf(1.0 / 3.0)));
                } else {
                    let inside = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && lab[(y as usize) * w + x as usize] == l as u32;
                    let per = salg::perimeter(&inside, bx as i64, by as i64, bw as i64, bh as i64);
                    // 볼록 껍질: 줄마다 양 끝 화소의 모서리
                    let mut pts = Vec::new();
                    for y in by..by + bh {
                        let row = &lab[y * w + bx..y * w + bx + bw];
                        if let (Some(i0), Some(i1)) = (row.iter().position(|&v| v == l as u32), row.iter().rposition(|&v| v == l as u32)) {
                            let (x0, x1, yy) = ((bx + i0) as i64, (bx + i1 + 1) as i64, y as i64);
                            pts.extend_from_slice(&[(x0, yy), (x0, yy + 1), (x1, yy), (x1, yy + 1)]);
                        }
                    }
                    let hl = salg::hull(pts);
                    let ha = salg::poly_area(&hl);
                    let (fmax, fmin) = salg::feret(&hl);
                    let cxx = a.ss[0] / cnt - mx[0] * mx[0];
                    let cyy = a.ss[1] / cnt - mx[1] * mx[1];
                    let cxy = a.sxy / cnt - mx[0] * mx[1];
                    let tr = (cxx + cyy) / 2.0;
                    let dd = (((cxx - cyy) / 2.0).powi(2) + cxy * cxy).sqrt();
                    let (l1, l2) = ((tr + dd).max(0.0), (tr - dd).max(0.0));
                    let (major, minor) = (4.0 * l1.sqrt(), 4.0 * l2.sqrt());
                    let th = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
                    let mut ang = (-th).to_degrees();
                    if ang < 0.0 {
                        ang += 180.0;
                    }
                    if ang >= 180.0 {
                        ang -= 180.0;
                    }
                    let area = cnt * up;
                    let perim = per * lx;
                    o.insert("area".into(), r6(area));
                    o.insert("perim".into(), r6(perim));
                    o.insert("circ".into(), r6(if per > 0.0 { (4.0 * std::f64::consts::PI * cnt / (per * per)).min(1.0) } else { f64::NAN }));
                    o.insert("solid".into(), r6(if ha > 0.0 { cnt / ha } else { f64::NAN }));
                    o.insert("major".into(), r6(major * lx));
                    o.insert("minor".into(), r6(minor * lx));
                    o.insert("ar".into(), r6(if minor > 0.0 { major / minor } else { f64::NAN }));
                    o.insert("round".into(), r6(if major > 0.0 { 4.0 * cnt / (std::f64::consts::PI * major * major) } else { f64::NAN }));
                    o.insert("angle".into(), r6(ang));
                    o.insert("ecc".into(), r6(if l1 > 0.0 { (1.0 - l2 / l1).max(0.0).sqrt() } else { 0.0 }));
                    o.insert("feret".into(), r6(fmax * lx));
                    o.insert("feretmin".into(), r6(fmin * lx));
                    o.insert("eqd".into(), r6((4.0 * area / std::f64::consts::PI).sqrt()));
                    o.insert("hull".into(), r6(ha * up));
                }
                for (k, &c) in sp.mch.iter().enumerate() {
                    let b = &ia[l][k];
                    let mean = b.s / cnt;
                    let var = if cnt > 1.0 { ((b.s2 - b.s * b.s / cnt) / (cnt - 1.0)).max(0.0) } else { f64::NAN };
                    o.insert(format!("mean{}", c), r6(mean));
                    o.insert(format!("sd{}", c), r6(var.sqrt()));
                    o.insert(format!("min{}", c), r6(b.lo));
                    o.insert(format!("max{}", c), r6(b.hi));
                    o.insert(format!("sum{}", c), r6(b.s));
                }
                r
            })
            .collect();
        // 분류: 위에서부터 규칙을 모두 맞는 첫 분류 (맞는 것이 없으면 0)
        let cl: Vec<Value> = sp.classes.as_array().cloned().unwrap_or_default();
        let mut cls = vec![0u16; n + 1];
        let mut rows = rows;
        for (k, r) in rows.iter_mut().enumerate() {
            let mut ci = 0u16;
            for (q, c) in cl.iter().enumerate() {
                let ok = c.get("rules").and_then(|v| v.as_array()).map(|rs| {
                    rs.iter().all(|ru| {
                        let f = ps(ru, "f", "");
                        let v = r.get(f).and_then(|x| x.as_f64());
                        let Some(v) = v else { return false };
                        let lo = ru.get("lo").and_then(|x| x.as_f64());
                        let hi = ru.get("hi").and_then(|x| x.as_f64());
                        lo.is_none_or(|lo| v >= lo) && hi.is_none_or(|hi| v <= hi)
                    })
                }).unwrap_or(true);
                if ok {
                    ci = q as u16 + 1;
                    break;
                }
            }
            cls[k + 1] = ci;
            r["cls"] = json!(ci);
        }
        let ccol: Vec<[u8; 3]> = cl.iter().map(|c| hexcol(c.get("col").and_then(|v| v.as_str()).unwrap_or("")).unwrap_or([255, 210, 0])).collect();
        // 부모 객체 표
        let mut prows = Vec::new();
        if let Some(p) = &par {
            let np = p.n as usize;
            let mut pc = vec![0u64; np + 1];
            let mut ps_ = vec![[0f64; 2]; np + 1];
            for (i, &l) in p.lab.iter().enumerate() {
                if l != 0 {
                    let l = l as usize;
                    pc[l] += 1;
                    ps_[l][0] += (i % w) as f64;
                    ps_[l][1] += ((i % pl) / w) as f64;
                }
            }
            let mut kids = vec![0u64; np + 1];
            let mut karea = vec![0f64; np + 1];
            for l in 1..=n {
                let q = parent[l] as usize;
                if q > 0 {
                    kids[q] += 1;
                    karea[q] += acc[l].n as f64 * up;
                }
            }
            for q in 1..=np {
                let a = pc[q] as f64 * up;
                prows.push(json!({"id": q, "area": r6(a), "x": r6((ps_[q][0] / pc[q] as f64 + 0.5) * lx), "y": r6((ps_[q][1] / pc[q] as f64 + 0.5) * ly), "nchild": kids[q], "carea": r6(karea[q]), "cfrac": r6(if a > 0.0 { karea[q] / a * 100.0 } else { f64::NAN })}));
            }
        }
        // 요약
        let key = if sp.d3 { "vol" } else { "area" };
        let sizes: Vec<f64> = rows.iter().filter_map(|r| r.get(key).and_then(|v| v.as_f64())).collect();
        let tot: f64 = sizes.iter().sum();
        let mean = if sizes.is_empty() { f64::NAN } else { tot / sizes.len() as f64 };
        let sd = if sizes.len() > 1 { (sizes.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (sizes.len() - 1) as f64).sqrt() } else { f64::NAN };
        let mut srt = sizes.clone();
        srt.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = if srt.is_empty() { f64::NAN } else if srt.len() % 2 == 1 { srt[srt.len() / 2] } else { (srt[srt.len() / 2 - 1] + srt[srt.len() / 2]) / 2.0 };
        let fr = frame_plane(sp)?;
        let fpx = fr.as_ref().map(|f| f.iter().filter(|&&v| v != 0).count()).unwrap_or(pl) as f64 * nz as f64;
        let fsize = fpx * up;
        let dens_unit = if sp.d3 { 1e9 } else { 1e6 };
        let classes: Vec<Value> = cl.iter().enumerate().map(|(q, c)| {
            let k = (1..=n).filter(|&l| cls[l] == q as u16 + 1).count();
            json!({"name": c.get("name").cloned().unwrap_or(json!("")), "n": k, "pct": r6(if n > 0 { k as f64 / n as f64 * 100.0 } else { f64::NAN })})
        }).collect();
        let none = (1..=n).filter(|&l| cls[l] == 0).count();
        let chs: Vec<Value> = sp.mch.iter().enumerate().map(|(k, &c)| {
            let (s, m, t) = (1..=n).fold((0f64, 0f64, 0u64), |(s, m, t), l| (s + ia[l][k].s, m + acc[l].n as f64, t + ia[l][k].top));
            json!({"c": c, "mean": r6(if m > 0.0 { s / m } else { f64::NAN }), "sum": r6(s), "clip": r6(if m > 0.0 { t as f64 / m } else { 0.0 })})
        }).collect();
        let summary = json!({
            "n": n, "d3": sp.d3, "cal": cal, "total": r6(tot), "mean": r6(mean), "sd": r6(sd), "median": r6(med),
            "frame": r6(fsize), "frac": r6(if fsize > 0.0 { tot / fsize * 100.0 } else { f64::NAN }),
            "dens": r6(if cal && fsize > 0.0 { n as f64 / fsize * dens_unit } else { f64::NAN }),
            "classes": classes, "none": none, "chans": chs,
            "parents": if par.is_some() { json!({"n": prows.len(), "withChild": prows.iter().filter(|r| r["nchild"].as_u64().unwrap_or(0) > 0).count(), "meanChild": r6(if prows.is_empty() { f64::NAN } else { n as f64 / prows.len() as f64 })}) } else { Value::Null },
        });
        Ok(Meas { rows, prows, summary, cls, parent, ccol })
    })
}

/* ---------- 명령: 계산 ---------- */
fn thr_json(t: &ThrOut) -> Value {
    json!({"t": t.t, "method": t.method, "fg": t.fg, "total": t.total, "int": t.int, "hist": t.dh, "lo": t.dlo, "hi": t.dhi})
}

/// stage: "thr" | "bin" | "mask"(채널 논리까지) | "obj" | "meas"
pub fn run(ana: &Ana, it: &Item, a: &Value, ctx: &Ctx) -> Result<Value, Error> {
    let t0 = std::time::Instant::now();
    let p = a.get("p").cloned().unwrap_or(json!({}));
    let sp = Spec::new(it, &p)?;
    let stage = ps(a, "stage", "meas");
    let c = pu(a, "c", 0).min(it.meta.dims.c - 1);
    let mut out = json!({"stage": stage, "d3": sp.d3, "nz": sp.g.nz});
    let mut chs = serde_json::Map::new();
    let mut want: Vec<usize> = vec![c];
    if matches!(stage, "mask" | "obj" | "meas") {
        let (oa, oop, ob) = expr_of(&sp.obj);
        want.push(oa);
        if oop != "only" {
            want.push(ob);
        }
        if sp.ref_on() {
            let (ra, rop, rb) = expr_of(&sp.refp);
            want.push(ra);
            if rop != "only" {
                want.push(rb);
            }
        }
    }
    want.sort_unstable();
    want.dedup();
    for &k in &want {
        if k >= it.meta.dims.c {
            continue;
        }
        let t = thr_of(ana, it, &sp, k, ctx)?;
        let mut j = thr_json(&t);
        if stage != "thr" {
            let b = bin_of(ana, it, &sp, k, ctx)?;
            j["fgBin"] = json!(b.iter().filter(|&&v| v != 0).count());
        }
        chs.insert(k.to_string(), j);
    }
    out["ch"] = Value::Object(chs);
    if sp.align {
        let mut sh = serde_json::Map::new();
        for k in 0..it.meta.dims.c {
            if k != sp.aref {
                let s = shift_of(ana, it, &sp, k)?;
                sh.insert(k.to_string(), json!([s.0, s.1]));
            }
        }
        out["shifts"] = Value::Object(sh);
    }
    if matches!(stage, "obj" | "meas") {
        let ob = objects(ana, it, &sp, ctx)?;
        out["n"] = json!(ob.n);
        if sp.ref_on() {
            out["npar"] = json!(parents(ana, it, &sp, ctx)?.n);
        }
    }
    if stage == "meas" {
        let m = meas(ana, it, &sp, ctx)?;
        let lim = pu(a, "rows", 5000);
        out["rows"] = json!(m.rows.iter().take(lim).collect::<Vec<_>>());
        out["nrows"] = json!(m.rows.len());
        out["prows"] = json!(m.prows.iter().take(lim).collect::<Vec<_>>());
        out["summary"] = m.summary.clone();
        out["unit"] = json!(if sp.sx > 0.0 { "µm" } else { "px" });
    }
    out["ms"] = json!(t0.elapsed().as_millis() as u64);
    Ok(out)
}

/* ---------- 명령: 겹쳐 그리기 (RGBA) ---------- */
fn hue(id: u32) -> [u8; 3] {
    let h = (id as f64 * 0.618_033_988_75).fract() * 6.0;
    let (s, v) = (0.85, 1.0);
    let i = h.floor() as i32;
    let f = h - i as f64;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8]
}

pub fn render(ana: &Ana, it: &Item, a: &Value, ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let p = a.get("p").cloned().unwrap_or(json!({}));
    let sp = Spec::new(it, &p)?;
    let what = ps(a, "what", "obj");
    let c = pu(a, "c", 0).min(it.meta.dims.c - 1);
    let z = if sp.d3 { pu(a, "z", 0).min(sp.g.nz - 1) } else { 0 };
    let r: Vec<f64> = a.get("rect").and_then(|v| v.as_array()).map(|v| v.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
    let (w, h) = (sp.g.w, sp.g.h);
    let rect = if r.len() == 4 { [r[0], r[1], r[2].max(1e-6), r[3].max(1e-6)] } else { [0.0, 0.0, w as f64, h as f64] };
    let (ow, oh) = (pu(a, "ow", 1).max(1), pu(a, "oh", 1).max(1));
    let pl = w * h;
    let off = z * pl;
    let col = a.get("col").and_then(|v| v.as_array()).map(|v| [0, 1, 2].map(|k| v.get(k).and_then(|x| x.as_u64()).unwrap_or(255) as u8)).unwrap_or([255, 60, 60]);
    let fill = pf(a, "fill", 0.32).clamp(0.0, 1.0);
    let line = pb(a, "line", true);
    let mut out = vec![0u8; ow * oh * 4];
    // 출력 화소마다 사진 화소 번호
    let xs: Vec<Option<usize>> = (0..ow).map(|ox| { let x = rect[0] + (ox as f64 + 0.5) * rect[2] / ow as f64; if x >= 0.0 && x < w as f64 { Some(x as usize) } else { None } }).collect();
    let ys: Vec<Option<usize>> = (0..oh).map(|oy| { let y = rect[1] + (oy as f64 + 0.5) * rect[3] / oh as f64; if y >= 0.0 && y < h as f64 { Some(y as usize) } else { None } }).collect();
    let sample = |get: &dyn Fn(usize) -> u32| -> Vec<u32> {
        let mut l = vec![0u32; ow * oh];
        for oy in 0..oh {
            if let Some(y) = ys[oy] {
                for ox in 0..ow {
                    if let Some(x) = xs[ox] {
                        l[oy * ow + ox] = get(y * w + x);
                    }
                }
            }
        }
        l
    };
    if what == "pre" {
        let v = pre(ana, it, &sp, c, ctx)?;
        let (lo, hi) = (pf(a, "lo", 0.0), pf(a, "hi", 1.0));
        let sp_ = (hi - lo).max(1e-12);
        for oy in 0..oh {
            for ox in 0..ow {
                let k = (oy * ow + ox) * 4;
                if let (Some(y), Some(x)) = (ys[oy], xs[ox]) {
                    let t = ((v[off + y * w + x] as f64 - lo) / sp_).clamp(0.0, 1.0);
                    for q in 0..3 {
                        out[k + q] = (col[q] as f64 * t) as u8;
                    }
                    out[k + 3] = 255;
                }
            }
        }
        return Ok(out);
    }
    let edge = |l: &[u32], ox: usize, oy: usize| -> bool {
        let v = l[oy * ow + ox];
        (ox > 0 && l[oy * ow + ox - 1] != v) || (ox + 1 < ow && l[oy * ow + ox + 1] != v) || (oy > 0 && l[(oy - 1) * ow + ox] != v) || (oy + 1 < oh && l[(oy + 1) * ow + ox] != v)
    };
    let put = |out: &mut [u8], k: usize, c: [u8; 3], al: f64| {
        out[k] = c[0];
        out[k + 1] = c[1];
        out[k + 2] = c[2];
        out[k + 3] = (al * 255.0).round() as u8;
    };
    match what {
        "mask" | "bin" | "logic" => {
            let m: Arc<Vec<u8>> = match what {
                "mask" => thr_of(ana, it, &sp, c, ctx)?.mask.clone(),
                "bin" => bin_of(ana, it, &sp, c, ctx)?,
                _ => Arc::new(expr_mask(ana, it, &sp, &sp.obj, ctx)?),
            };
            let l = sample(&|i| m[off + i] as u32);
            for oy in 0..oh {
                for ox in 0..ow {
                    let k = (oy * ow + ox) * 4;
                    if l[oy * ow + ox] != 0 {
                        if line && edge(&l, ox, oy) {
                            put(&mut out, k, col, 1.0);
                        } else {
                            put(&mut out, k, col, fill);
                        }
                    }
                }
            }
        }
        _ => {
            let ob = objects(ana, it, &sp, ctx)?;
            let by = ps(a, "by", "obj");
            let ms = if by == "class" { Some(meas(ana, it, &sp, ctx)?) } else { None };
            let sel = pu(a, "sel", 0) as u32;
            let l = sample(&|i| ob.lab[off + i]);
            let pa = if sp.ref_on() && pb(a, "par", true) { Some(parents(ana, it, &sp, ctx)?) } else { None };
            let pl_ = pa.as_ref().map(|p| sample(&|i| p.lab[off + i]));
            for oy in 0..oh {
                for ox in 0..ow {
                    let k = (oy * ow + ox) * 4;
                    let v = l[oy * ow + ox];
                    if v != 0 {
                        let cc = match &ms {
                            Some(m) => {
                                let q = m.cls[v as usize] as usize;
                                if q == 0 { [200, 200, 200] } else { m.ccol[q - 1] }
                            }
                            None => if by == "one" { col } else { hue(v) },
                        };
                        let e = line && edge(&l, ox, oy);
                        if v == sel {
                            put(&mut out, k, if e { [255, 255, 255] } else { cc }, if e { 1.0 } else { (fill + 0.3).min(0.85) });
                        } else {
                            put(&mut out, k, cc, if e { 1.0 } else { fill });
                        }
                    }
                    if let Some(pp) = &pl_ {
                        if pp[oy * ow + ox] != 0 && edge(pp, ox, oy) {
                            put(&mut out, k, [255, 255, 255], 0.95);
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

/* ---------- 명령: 눌러서 고르기 ---------- */
pub fn pick(ana: &Ana, it: &Item, a: &Value, ctx: &Ctx) -> Result<Value, Error> {
    let p = a.get("p").cloned().unwrap_or(json!({}));
    let sp = Spec::new(it, &p)?;
    let (x, y) = (pf(a, "x", -1.0), pf(a, "y", -1.0));
    let z = if sp.d3 { pu(a, "z", 0).min(sp.g.nz - 1) } else { 0 };
    if x < 0.0 || y < 0.0 || x >= sp.g.w as f64 || y >= sp.g.h as f64 {
        return Ok(json!({"obj": 0}));
    }
    let ob = objects(ana, it, &sp, ctx)?;
    let i = z * sp.g.w * sp.g.h + (y as usize) * sp.g.w + x as usize;
    let l = ob.lab[i];
    let par = if sp.ref_on() { parents(ana, it, &sp, ctx)?.lab[i] } else { 0 };
    Ok(json!({"obj": l, "par": par}))
}

/* ---------- 명령: 객체 윤곽 → ROI ---------- */
fn contours(lab: &[u32], w: usize, h: usize, n: u32, eps: f64, max: usize) -> (Vec<Value>, bool) {
    let mut first = vec![usize::MAX; n as usize + 1];
    for (i, &l) in lab.iter().enumerate() {
        if l != 0 && first[l as usize] == usize::MAX {
            first[l as usize] = i;
        }
    }
    let ids: Vec<u32> = (1..=n).filter(|&l| first[l as usize] != usize::MAX).collect();
    let more = ids.len() > max;
    let out: Vec<Value> = ids
        .par_iter()
        .take(max)
        .filter_map(|&l| {
            let s = first[l as usize];
            let inside = |x: i64, y: i64| x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && lab[y as usize * w + x as usize] == l;
            let pts = salg::trace(&inside, (s % w) as i64, (s / w) as i64);
            let f: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| (x as f64, y as f64)).collect();
            let f = salg::simplify(&f, eps);
            if f.len() < 3 {
                return None;
            }
            Some(json!({"id": l, "pts": f.iter().map(|&(x, y)| json!([x, y])).collect::<Vec<_>>()}))
        })
        .collect();
    (out, more)
}

pub fn rois(ana: &Ana, it: &Item, a: &Value, ctx: &Ctx) -> Result<Value, Error> {
    let p = a.get("p").cloned().unwrap_or(json!({}));
    let sp = Spec::new(it, &p)?;
    let ob = objects(ana, it, &sp, ctx)?;
    let z = if sp.d3 { pu(a, "z", 0).min(sp.g.nz - 1) } else { 0 };
    let pl = sp.g.w * sp.g.h;
    let (rs, more) = contours(&ob.lab[z * pl..(z + 1) * pl], sp.g.w, sp.g.h, ob.n, pf(a, "eps", 0.7), pu(a, "limit", 5000));
    Ok(json!({"rois": rs, "n": ob.n, "more": more}))
}

/// AUTO ROI: 부드럽게(Gaussian σ px) → 임계값 → 구멍 메우기 → 크기로 거름 → 바깥 윤곽
pub fn autoroi(ana: &Ana, it: &Item, a: &Value, ctx: &Ctx) -> Result<Value, Error> {
    let d = it.meta.dims;
    let c = pu(a, "c", 0).min(d.c - 1);
    let s = pf(a, "sm", 2.0);
    let mut chans = vec![Value::Null; d.c];
    chans[c] = json!({
        "pre": {"bg": pf(a, "bg", 0.0), "sm": if s > 0.0 { "gauss" } else { "none" }, "s": s},
        "thr": {"m": ps(a, "method", "otsu"), "v": pf(a, "v", 0.0), "dark": pb(a, "dark", false)},
        "bin": {"fill": pb(a, "fill", true), "open": 0, "close": pf(a, "close", 0.0), "split": pb(a, "split", false), "h": pf(a, "h", 1.0)}
    });
    let p = json!({"mode": "2d", "z": pu(a, "z", 0), "t": pu(a, "t", 0), "m": pu(a, "m", 0), "proj": "none", "chans": chans, "obj": {"a": c, "op": "only"}, "edits": [], "frame": {"roi": Value::Null, "border": pb(a, "border", false)}, "size": {"min": pf(a, "min", 0.0), "max": pf(a, "max", 0.0)}, "conn": 8, "lv": a.get("lv").cloned().unwrap_or(Value::Null)});
    let sp = Spec::new(it, &p)?;
    let ob = objects(ana, it, &sp, ctx)?;
    let th = thr_of(ana, it, &sp, c, ctx)?;
    let (rs, more) = contours(&ob.lab, sp.g.w, sp.g.h, ob.n, pf(a, "eps", 0.7), pu(a, "limit", 2000));
    Ok(json!({"rois": rs, "n": ob.n, "more": more, "t": th.t, "int": th.int}))
}

/// ROI 합치기: 닫힌 ROI 여러 개의 합을 다시 윤곽으로. 맞닿을 만큼 가까운(close px 이내) 틈은 메워 한 조각으로,
/// 멀리 떨어진 것은 조각 여러 개인 ROI(parts)로. 아주 큰 ROI는 줄인 격자에서 다룸 (화소 1600만 개 이하)
pub fn roi_union(it: &Item, a: &Value) -> Result<Value, Error> {
    let d = it.meta.dims;
    let rs: Vec<Value> = a.get("rois").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    if rs.len() < 2 {
        return Err(Error::msg("합칠 ROI가 2개보다 적음"));
    }
    let shapes: Vec<Shape> = rs.iter().map(|r| Shape::parse(Some(r))).collect::<Result<_, _>>()?;
    if shapes.iter().any(|s| matches!(s, Shape::All) || s.is_line()) {
        return Err(Error::msg("닫힌 ROI만 합칠 수 있음 (선 ROI는 안 됨)"));
    }
    // 합의 둘레 상자 (사진 화소)
    let full: Vec<quant::Mask> = shapes.iter().map(|s| quant::mask(s, d.x, d.y)).collect();
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for m in full.iter().filter(|m| m.w > 0 && m.h > 0) {
        x0 = x0.min(m.x0);
        y0 = y0.min(m.y0);
        x1 = x1.max(m.x0 + m.w);
        y1 = y1.max(m.y0 + m.h);
    }
    if x0 >= x1 || y0 >= y1 {
        return Err(Error::msg("ROI가 사진 밖에 있음"));
    }
    drop(full);
    let area = ((x1 - x0) * (y1 - y0)) as f64;
    let f = if area > 16e6 { (area / 16e6).sqrt().ceil() } else { 1.0 };
    let (sw, sh) = (((d.x as f64) / f).ceil() as usize, ((d.y as f64) / f).ceil() as usize);
    let r = (pf(a, "close", 2.0) / f).clamp(0.0, 20.0);
    let pad = r.ceil() as usize + 2;
    let (gx0, gy0) = ((x0 as f64 / f).floor() as usize, (y0 as f64 / f).floor() as usize);
    let (gx1, gy1) = (((x1 as f64) / f).ceil() as usize, ((y1 as f64) / f).ceil() as usize);
    let (w, h) = (gx1 - gx0 + 2 * pad, gy1 - gy0 + 2 * pad);
    let (ox, oy) = (gx0 as i64 - pad as i64, gy0 as i64 - pad as i64);
    // 모양마다 격자 마스크
    let each: Vec<Vec<u8>> = shapes
        .iter()
        .map(|s| {
            let mk = quant::mask(&if f > 1.0 { s.scaled(f) } else { s.clone() }, sw, sh);
            let mut g = vec![0u8; w * h];
            for j in 0..mk.h {
                for i in 0..mk.w {
                    if mk.at(i, j) {
                        let (gx, gy) = ((mk.x0 + i) as i64 - ox, (mk.y0 + j) as i64 - oy);
                        if gx >= 0 && gy >= 0 && (gx as usize) < w && (gy as usize) < h {
                            g[gy as usize * w + gx as usize] = 1;
                        }
                    }
                }
            }
            g
        })
        .collect();
    let mut u = vec![0u8; w * h];
    for g in &each {
        for (x, &b) in u.iter_mut().zip(g) {
            *x |= b;
        }
    }
    // 틈 메우기 (이미 한 조각이면 하지 않음): 닫힘(closing)으로 생긴 화소 중 두 ROI 모두에서 r 안인 곳만 더함 (다른 오목한 곳은 그대로)
    let mut bridged = 0usize;
    if r > 0.0 && salg::label(&u, salg::Grid { w, h, nz: 1 }, true).1 > 1 {
        let mut cl = u.clone();
        salg::dilate(&mut cl, w, h, r);
        salg::erode(&mut cl, w, h, r);
        let mut near = vec![0u8; w * h];
        for g in &each {
            let mut dg = g.clone();
            salg::dilate(&mut dg, w, h, r);
            for (n, &b) in near.iter_mut().zip(&dg) {
                *n = n.saturating_add(b);
            }
        }
        for k in 0..w * h {
            if u[k] == 0 && cl[k] != 0 && near[k] >= 2 {
                u[k] = 1;
                bridged += 1;
            }
        }
    }
    let (lab, n) = salg::label(&u, salg::Grid { w, h, nz: 1 }, true);
    let eps = if f > 1.0 { 0.5 } else { pf(a, "eps", 0.05) };
    let (cs, _) = contours(&lab, w, h, n, eps, 10000);
    let mut parts: Vec<(f64, Vec<(f64, f64)>)> = cs
        .iter()
        .filter_map(|c| {
            let p: Vec<(f64, f64)> = c.get("pts")?.as_array()?.iter().filter_map(|q| Some(((q.get(0)?.as_f64()? + ox as f64) * f, (q.get(1)?.as_f64()? + oy as f64) * f))).collect();
            let mut s2 = 0.0;
            for i in 0..p.len() {
                let (a1, b1) = p[i];
                let (a2, b2) = p[(i + 1) % p.len()];
                s2 += a1 * b2 - a2 * b1;
            }
            Some((s2.abs() / 2.0, p))
        })
        .collect();
    parts.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let px = u.iter().filter(|&&b| b != 0).count() as f64 * f * f;
    Ok(json!({
        "parts": parts.iter().map(|(_, p)| p.iter().map(|&(x, y)| json!([(x * 1000.0).round() / 1000.0, (y * 1000.0).round() / 1000.0])).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "n": parts.len(), "px": px, "bridged": bridged as f64 * f * f, "scale": f
    }))
}

/* ---------- 명령: 객체를 사진 사본으로 (번호 사진 · 마스크) ---------- */
pub fn to_item(ana: &Ana, it: &Item, a: &Value, ctx: &Ctx) -> Result<Arc<Item>, Error> {
    let p = a.get("p").cloned().unwrap_or(json!({}));
    let sp = Spec::new(it, &p)?;
    let ob = objects(ana, it, &sp, ctx)?;
    let kind = ps(a, "kind", "label");
    let bin = kind == "binary";
    let dims = Dims::new(sp.g.w, sp.g.h, sp.g.nz, 1, 1, 1);
    let dtype = if bin { DType::U8 } else if ob.n <= 65535 { DType::U16 } else { DType::F32 };
    let mut meta = it.meta.derive("segmask", &json!({"kind": kind, "n": ob.n}));
    meta.dims = dims;
    meta.dtype = dtype;
    meta.bits = (dtype.bytes() * 8) as u32;
    meta.tiles = None;
    meta.name = format!("{} {}", it.meta.name, if bin { "mask" } else { "objects" });
    meta.chans = vec![Chan { name: if bin { "Mask".into() } else { "Objects".into() }, color: [255, 255, 255], ..Default::default() }];
    let wr = ana.writer(dims, dtype)?;
    let pl = sp.g.w * sp.g.h;
    for z in 0..sp.g.nz {
        let v: Vec<f32> = ob.lab[z * pl..(z + 1) * pl].iter().map(|&l| if bin { if l != 0 { 255.0 } else { 0.0 } } else { l as f32 }).collect();
        wr.put(P { m: 0, t: 0, z, c: 0 }, &v)?;
        (ctx.progress)((z + 1) as f64 / sp.g.nz as f64);
    }
    ana.finish(wr, meta, &it.file)
}
