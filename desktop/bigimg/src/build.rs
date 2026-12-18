//! 처음 열 때 한 번: 원본을 위에서부터 한 번 읽으며
//! - (압축 strip TIFF·PNG·JPEG) 원본 해상도 빠른 읽기 캐시(L0)
//! - 축소 단계 L1(1/2), L2(1/4), … (화면 축소 보기·축소본·저장 미리보기용)
//! - 16-bit 사진의 화면 표시 범위(최솟값·최댓값)
//! 를 만들어 캐시 폴더에 저장함. 두 번째부터는 바로 엶.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::other::{MemRows, PngRows, RowSource};
use crate::px::{Block, Depth, Px};
use crate::source::{Kind, Source};
use crate::store::{TileStore, TILE};
use crate::Error;

const VER: u32 = 1;
/// 캐시 폴더 최대 크기 (넘으면 오래 안 쓴 캐시부터 지움)
pub const CACHE_LIMIT: u64 = 20 << 30;
/// 가장 작은 축소 단계의 긴 변
const MIN_SIDE: usize = 512;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CacheInfo {
    pub ver: u32,
    pub w: usize,
    pub h: usize,
    pub bands: usize,
    pub depth: Depth,
    pub lo: f32,
    pub hi: f32,
    pub has_l0: bool,
    pub levels: Vec<(usize, usize)>,
    pub src: String,
    pub size: u64,
    pub mtime: u64,
}

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn cache_key(src: &Source) -> String {
    let p = fs::canonicalize(&src.path).unwrap_or_else(|_| src.path.clone());
    let mut s = p.to_string_lossy().to_string();
    if cfg!(windows) {
        s = s.to_lowercase();
    }
    format!("{:016x}", fnv(&format!("{}|{}|{}|{}", s, src.file_size, src.mtime, VER)))
}

/// 축소 단계 크기: 1/2씩, 긴 변이 MIN_SIDE 이하가 될 때까지
pub fn level_plan(w: usize, h: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut lw, mut lh) = (w, h);
    while lw.max(lh) > MIN_SIDE {
        lw = lw.div_ceil(2);
        lh = lh.div_ceil(2);
        out.push((lw, lh));
    }
    out
}

fn padded_bytes(w: usize, h: usize, bands: usize, depth: Depth) -> u64 {
    (w.div_ceil(TILE) * h.div_ceil(TILE) * TILE * TILE * bands * depth.bytes()) as u64
}

/// 캐시를 만드는 데 필요한 디스크 크기 (바이트)
pub fn cache_bytes(src: &Source) -> u64 {
    let need_l0 = matches!(src.kind, Kind::Strips | Kind::Other);
    let mut b = if need_l0 { padded_bytes(src.w, src.h, src.bands, src.depth) } else { 0 };
    for (w, h) in level_plan(src.w, src.h) {
        b += padded_bytes(w, h, src.bands, src.depth);
    }
    b
}

fn dir_size(d: &Path) -> u64 {
    fs::read_dir(d)
        .map(|it| it.filter_map(|e| e.ok()).filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum())
        .unwrap_or(0)
}

/// 캐시 폴더가 CACHE_LIMIT를 넘지 않게 오래 안 쓴 것부터 지움 (keep은 지우지 않음)
pub fn prune(root: &Path, extra: u64, keep: &str) {
    let mut ents: Vec<(std::time::SystemTime, u64, PathBuf)> = Vec::new();
    if let Ok(it) = fs::read_dir(root) {
        for e in it.filter_map(|e| e.ok()) {
            let p = e.path();
            if !p.is_dir() || p.file_name().map(|n| n.to_string_lossy() == keep).unwrap_or(false) {
                continue;
            }
            let t = fs::metadata(p.join("info.json")).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            ents.push((t, dir_size(&p), p));
        }
    }
    ents.sort();
    let mut total: u64 = ents.iter().map(|e| e.1).sum::<u64>() + extra;
    for (_, sz, p) in ents {
        if total <= CACHE_LIMIT {
            break;
        }
        if fs::remove_dir_all(&p).is_ok() {
            total -= sz;
        }
    }
}

pub fn cache_total(root: &Path) -> u64 {
    fs::read_dir(root).map(|it| it.filter_map(|e| e.ok()).map(|e| dir_size(&e.path())).sum()).unwrap_or(0)
}

/// 이미 만든 캐시가 있으면 연결 (true), 없으면 false
pub fn attach_existing(src: &Source, root: &Path) -> bool {
    let dir = root.join(cache_key(src));
    let info: CacheInfo = match fs::read_to_string(dir.join("info.json")).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(i) => i,
        None => return false,
    };
    if info.ver != VER || info.w != src.w || info.h != src.h || info.bands != src.bands || info.depth != src.depth || info.size != src.file_size || info.mtime != src.mtime {
        return false;
    }
    let mut levels = Vec::new();
    for (i, &(w, h)) in info.levels.iter().enumerate() {
        match TileStore::open(&dir.join(format!("L{}.raw", i + 1)), w, h, src.bands, src.depth, i + 1) {
            Ok(s) => levels.push(s),
            Err(_) => return false,
        }
    }
    let l0 = if info.has_l0 {
        match TileStore::open(&dir.join("L0.raw"), src.w, src.h, src.bands, src.depth, 0) {
            Ok(s) => Some(s),
            Err(_) => return false,
        }
    } else {
        None
    };
    if let Some(s) = l0 {
        src.set_l0_store(s);
    }
    *src.levels.write().unwrap() = levels;
    *src.lohi.write().unwrap() = (info.lo, info.hi);
    // 최근에 쓴 캐시로 표시
    let _ = fs::write(dir.join("info.json"), serde_json::to_string(&info).unwrap_or_default());
    true
}

struct LevelWriter<T: Px> {
    store: TileStore,
    buf: Block<T>,
    rows: usize,
    ty: usize,
    child: Option<Box<LevelWriter<T>>>,
}

impl<T: Px> LevelWriter<T> {
    fn new(store: TileStore) -> Self {
        let buf = Block::new(store.w, TILE, store.bands);
        LevelWriter { store, buf, rows: 0, ty: 0, child: None }
    }
    fn push(&mut self, src: &Block<T>, nrows: usize) -> Result<(), Error> {
        let mut y = 0;
        while y < nrows {
            let n = (TILE - self.rows).min(nrows - y);
            let rb = src.w * src.bands;
            self.buf.data[self.rows * rb..(self.rows + n) * rb].copy_from_slice(&src.data[y * rb..(y + n) * rb]);
            self.rows += n;
            y += n;
            if self.rows == TILE {
                self.flush()?;
            }
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), Error> {
        if self.rows == 0 {
            return Ok(());
        }
        self.store.write_tile_row(self.ty, &self.buf, self.rows)?;
        if let Some(c) = &mut self.child {
            let (half, hn) = halve(&self.buf, self.rows);
            c.push(&half, hn)?;
        }
        self.ty += 1;
        self.rows = 0;
        Ok(())
    }
    fn finish(&mut self) -> Result<(), Error> {
        self.flush()?;
        if let Some(c) = &mut self.child {
            c.finish()?;
        }
        Ok(())
    }
}

/// 2×2 평균으로 절반 크기 (가장자리 홀수 줄·칸은 있는 값만 평균)
pub fn halve<T: Px>(b: &Block<T>, rows: usize) -> (Block<T>, usize) {
    let w2 = b.w.div_ceil(2);
    let h2 = rows.div_ceil(2);
    let bands = b.bands;
    let mut out = Block::<T>::new(w2, h2, bands);
    out.data.par_chunks_mut(w2 * bands).enumerate().for_each(|(y2, dst)| {
        let r0 = b.row(2 * y2);
        let r1 = b.row((2 * y2 + 1).min(rows - 1));
        for x2 in 0..w2 {
            let x0 = 2 * x2;
            let x1 = (x0 + 1).min(b.w - 1);
            for k in 0..bands {
                let s = r0[x0 * bands + k].f() + r0[x1 * bands + k].f() + r1[x0 * bands + k].f() + r1[x1 * bands + k].f();
                dst[x2 * bands + k] = T::from_f(s * 0.25);
            }
        }
    });
    (out, h2)
}

fn minmax<T: Px>(b: &Block<T>, rows: usize) -> (f32, f32) {
    let n = rows * b.w * b.bands;
    b.data[..n]
        .par_chunks(1 << 16)
        .map(|c| c.iter().fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v.f()), hi.max(v.f()))))
        .reduce(|| (f32::MAX, f32::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)))
}

struct TiffRows<'a> {
    src: &'a Source,
    y: usize,
}

impl<'a, T: Px> RowSource<T> for TiffRows<'a> {
    fn next_band(&mut self, n: usize) -> Result<Block<T>, Error> {
        let b = self.src.read_l0::<T>(0, self.y as i64, self.src.w, n)?;
        self.y += n;
        Ok(b)
    }
}

/// 캐시 만들기 (이미 있으면 연결만). progress(0~1)
pub fn prepare(src: &Source, root: &Path, progress: &(dyn Fn(f64) + Sync), cancel: &AtomicBool) -> Result<bool, Error> {
    if attach_existing(src, root) {
        return Ok(false);
    }
    let key = cache_key(src);
    let dir = root.join(&key);
    let need = cache_bytes(src);
    fs::create_dir_all(root)?;
    prune(root, need, &key);
    let free = fs4::available_space(root).unwrap_or(u64::MAX);
    if free < need + (1 << 30) {
        return Err(Error::msg(format!(
            "디스크 공간 부족: 빠른 읽기 캐시에 {:.1} GB가 필요함 (남은 공간 {:.1} GB)",
            need as f64 / 1e9,
            free as f64 / 1e9
        )));
    }
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    let res = match src.depth {
        Depth::U8 => build::<u8>(src, &dir, progress, cancel),
        Depth::U16 => build::<u16>(src, &dir, progress, cancel),
    };
    if res.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    res.map(|_| true)
}

fn build<T: Px>(src: &Source, dir: &Path, progress: &(dyn Fn(f64) + Sync), cancel: &AtomicBool) -> Result<(), Error> {
    let need_l0 = matches!(src.kind, Kind::Strips | Kind::Other);
    let plan = level_plan(src.w, src.h);
    let l0 = if need_l0 { Some(TileStore::create(&dir.join("L0.raw"), src.w, src.h, src.bands, src.depth, 0)?) } else { None };
    // 단계 사슬: L1 → L2 → …
    let mut chain: Option<Box<LevelWriter<T>>> = None;
    for (i, &(w, h)) in plan.iter().enumerate().rev() {
        let mut lw = LevelWriter::<T>::new(TileStore::create(&dir.join(format!("L{}.raw", i + 1)), w, h, src.bands, src.depth, i + 1)?);
        lw.child = chain.take();
        chain = Some(Box::new(lw));
    }
    let mut rows: Box<dyn RowSource<T>> = match src.kind {
        Kind::Other => {
            let ext = crate::source::ext_of(&src.path);
            if ext == "png" {
                Box::new(PngRows::new(&src.path, src.bands)?)
            } else {
                let est = src.w as u64 * src.h as u64 * src.bands as u64;
                if est > (3u64 << 30) {
                    return Err(Error::msg("JPEG가 너무 큼: 한 번에 풀어야 해서 메모리가 부족함 (TIFF로 바꿔서 열어 주세요)"));
                }
                Box::new(MemRows::jpeg(&src.path, src.bands)?)
            }
        }
        _ => Box::new(TiffRows { src, y: 0 }),
    };
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    let mut y = 0;
    let mut ty = 0;
    while y < src.h {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::msg("취소됨"));
        }
        let n = TILE.min(src.h - y);
        let band = rows.next_band(n)?;
        if src.depth == Depth::U16 {
            let (a, b) = minmax(&band, n);
            lo = lo.min(a);
            hi = hi.max(b);
        }
        if let Some(s) = &l0 {
            s.write_tile_row(ty, &band, n)?;
        }
        if let Some(c) = &mut chain {
            // L1은 원본 줄 묶음을 절반으로 줄여서 넣음
            let (half, hn) = halve(&band, n);
            c.push(&half, hn)?;
        }
        y += n;
        ty += 1;
        progress(y as f64 / src.h as f64);
    }
    if let Some(c) = &mut chain {
        c.finish()?;
    }
    let (lo, hi) = if src.depth == Depth::U16 { (lo, hi) } else { (0.0, 255.0) };
    // 만든 단계 연결
    let mut levels = Vec::new();
    for (i, &(w, h)) in plan.iter().enumerate() {
        levels.push(TileStore::open(&dir.join(format!("L{}.raw", i + 1)), w, h, src.bands, src.depth, i + 1)?);
    }
    *src.levels.write().unwrap() = levels;
    *src.lohi.write().unwrap() = (lo, hi);
    if let Some(s) = l0 {
        drop(s);
        src.set_l0_store(TileStore::open(&dir.join("L0.raw"), src.w, src.h, src.bands, src.depth, 0)?);
    }
    let info = CacheInfo {
        ver: VER,
        w: src.w,
        h: src.h,
        bands: src.bands,
        depth: src.depth,
        lo,
        hi,
        has_l0: need_l0,
        levels: plan,
        src: src.path.to_string_lossy().to_string(),
        size: src.file_size,
        mtime: src.mtime,
    };
    fs::write(dir.join("info.json"), serde_json::to_string(&info).unwrap())?;
    Ok(())
}
