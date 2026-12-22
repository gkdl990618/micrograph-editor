//! 면(plane) 단위 읽기·쓰기
//! - 읽기: .lif(원본 위치에서 바로), 처리 결과(캐시 파일), TIFF(OME/ImageJ/여러 장), PNG·JPEG(메모리)
//! - 계산은 모두 f32. 처리 결과는 세션 캐시 폴더의 파일에 원래 형식(u8/u16/f32)으로 저장
//! - 최근에 읽은 면은 메모리에 기억(LRU)

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::meta::{DType, Dims, P};
use crate::io::{pread_exact, pwrite_all};
use crate::Error;

pub trait PlaneSrc: Send + Sync {
    fn dims(&self) -> Dims;
    /// 면 하나 전체를 f32로 읽음 (out 길이 = 가로×세로)
    fn read(&self, p: P, out: &mut [f32]) -> Result<(), Error>;
    /// 사각 영역만 읽음 (기본: 전체를 읽어 자름)
    fn read_rect(&self, p: P, x0: usize, y0: usize, w: usize, h: usize, out: &mut [f32]) -> Result<(), Error> {
        let d = self.dims();
        let mut full = vec![0f32; d.plane()];
        self.read(p, &mut full)?;
        for y in 0..h {
            let s = (y0 + y) * d.x + x0;
            out[y * w..(y + 1) * w].copy_from_slice(&full[s..s + w]);
        }
        Ok(())
    }
    /// 사각 영역을 파일에서 바로 읽는지 (아니면 read_rect가 매번 면 전체를 읽음)
    fn fast_rect(&self) -> bool {
        false
    }
    /// 파일에서 바로 읽는 방식이면 그 파일 경로 (닫을 때 지울 파일과 구분)
    fn file_path(&self) -> Option<PathBuf> {
        None
    }
}

/// 저장된 값 → f32
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raw {
    U8,
    U16,
    U32,
    I16,
    F32,
}

impl Raw {
    pub fn bytes(self) -> usize {
        match self {
            Raw::U8 => 1,
            Raw::U16 | Raw::I16 => 2,
            Raw::U32 | Raw::F32 => 4,
        }
    }
    #[inline]
    pub fn get(self, b: &[u8], i: usize, swap: bool) -> f32 {
        match self {
            Raw::U8 => b[i] as f32,
            Raw::U16 => {
                let v = [b[i * 2], b[i * 2 + 1]];
                (if swap { u16::from_be_bytes(v) } else { u16::from_le_bytes(v) }) as f32
            }
            Raw::I16 => {
                let v = [b[i * 2], b[i * 2 + 1]];
                (if swap { i16::from_be_bytes(v) } else { i16::from_le_bytes(v) }) as f32
            }
            Raw::U32 => {
                let v = [b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]];
                (if swap { u32::from_be_bytes(v) } else { u32::from_le_bytes(v) }) as f32
            }
            Raw::F32 => {
                let v = [b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]];
                if swap {
                    f32::from_be_bytes(v)
                } else {
                    f32::from_le_bytes(v)
                }
            }
        }
    }
    /// 연속된 값들을 한꺼번에 변환 (간격 stride 바이트)
    pub fn convert(self, b: &[u8], stride: usize, n: usize, swap: bool, out: &mut [f32]) {
        let k = self.bytes();
        if stride == k && !swap {
            match self {
                Raw::U8 => {
                    for i in 0..n {
                        out[i] = b[i] as f32;
                    }
                }
                Raw::U16 => {
                    for (o, c) in out[..n].iter_mut().zip(b.chunks_exact(2)) {
                        *o = u16::from_le_bytes([c[0], c[1]]) as f32;
                    }
                }
                _ => {
                    for i in 0..n {
                        out[i] = self.get(b, i, false);
                    }
                }
            }
            return;
        }
        for i in 0..n {
            let o = i * stride;
            out[i] = self.get(&b[o..o + k], 0, swap);
        }
    }
}

/* ---------- .lif: 메모리 블록 안의 위치를 계산해 바로 읽음 ---------- */
pub struct LifPlanes {
    pub path: PathBuf,
    file: File,
    pub base: u64,
    pub dims: Dims,
    pub raw: Raw,
    pub inc_x: u64,
    pub inc_y: u64,
    pub inc_z: u64,
    pub inc_m: u64,
    /// 시간 축 (여러 축을 합쳐 T로 다룰 때: 안쪽부터 (개수, 간격))
    pub t_dims: Vec<(usize, u64)>,
    pub chan_off: Vec<u64>,
}

impl LifPlanes {
    #[allow(clippy::too_many_arguments)]
    pub fn new(path: &Path, base: u64, dims: Dims, raw: Raw, inc: [u64; 4], t_dims: Vec<(usize, u64)>, chan_off: Vec<u64>) -> Result<Self, Error> {
        Ok(LifPlanes { path: path.to_path_buf(), file: File::open(path)?, base, dims, raw, inc_x: inc[0], inc_y: inc[1], inc_z: inc[2], inc_m: inc[3], t_dims, chan_off })
    }
    fn plane_off(&self, p: P) -> u64 {
        let mut t = p.t;
        let mut off = 0u64;
        for &(n, inc) in &self.t_dims {
            off += (t % n) as u64 * inc;
            t /= n;
        }
        self.base + self.chan_off[p.c] + p.z as u64 * self.inc_z + p.m as u64 * self.inc_m + off
    }
}

impl PlaneSrc for LifPlanes {
    fn dims(&self) -> Dims {
        self.dims
    }
    fn read(&self, p: P, out: &mut [f32]) -> Result<(), Error> {
        let (w, h) = (self.dims.x, self.dims.y);
        self.read_rect(p, 0, 0, w, h, out)
    }
    fn fast_rect(&self) -> bool {
        true
    }
    fn read_rect(&self, p: P, x0: usize, y0: usize, w: usize, h: usize, out: &mut [f32]) -> Result<(), Error> {
        let k = self.raw.bytes() as u64;
        let base = self.plane_off(p) + x0 as u64 * self.inc_x;
        let span = (w as u64 - 1) * self.inc_x + k;
        // 줄이 이어져 있으면 한 번에 읽음
        if self.inc_x == k && self.inc_y == self.dims.x as u64 * k && w == self.dims.x {
            let mut buf = vec![0u8; (w * h) * k as usize];
            pread_exact(&self.file, &mut buf, base + y0 as u64 * self.inc_y)?;
            self.raw.convert(&buf, k as usize, w * h, false, out);
            return Ok(());
        }
        let mut buf = vec![0u8; span as usize];
        for y in 0..h {
            pread_exact(&self.file, &mut buf, base + (y0 + y) as u64 * self.inc_y)?;
            self.raw.convert(&buf, self.inc_x as usize, w, false, &mut out[y * w..(y + 1) * w]);
        }
        Ok(())
    }
    fn file_path(&self) -> Option<PathBuf> {
        Some(self.path.clone())
    }
}

/* ---------- 처리 결과: 캐시 파일 (면마다 이어서 저장) ---------- */
pub struct RawPlanes {
    pub path: PathBuf,
    file: File,
    pub dims: Dims,
    pub dtype: DType,
}

impl RawPlanes {
    fn raw(&self) -> Raw {
        match self.dtype {
            DType::U8 => Raw::U8,
            DType::U16 => Raw::U16,
            DType::F32 => Raw::F32,
        }
    }
}

impl PlaneSrc for RawPlanes {
    fn dims(&self) -> Dims {
        self.dims
    }
    fn read(&self, p: P, out: &mut [f32]) -> Result<(), Error> {
        let k = self.dtype.bytes();
        let n = self.dims.plane();
        let mut buf = vec![0u8; n * k];
        pread_exact(&self.file, &mut buf, (self.dims.idx(p) * n * k) as u64)?;
        self.raw().convert(&buf, k, n, false, out);
        Ok(())
    }
    fn fast_rect(&self) -> bool {
        true
    }
    fn read_rect(&self, p: P, x0: usize, y0: usize, w: usize, h: usize, out: &mut [f32]) -> Result<(), Error> {
        let k = self.dtype.bytes();
        let base = (self.dims.idx(p) * self.dims.plane() * k) as u64;
        let mut buf = vec![0u8; w * k];
        for y in 0..h {
            pread_exact(&self.file, &mut buf, base + (((y0 + y) * self.dims.x + x0) * k) as u64)?;
            self.raw().convert(&buf, k, w, false, &mut out[y * w..(y + 1) * w]);
        }
        Ok(())
    }
}

/// 처리 결과 쓰기: 면을 아무 순서로나 넣을 수 있음 (여러 줄기에서 동시에)
pub struct Writer {
    pub path: PathBuf,
    file: File,
    pub dims: Dims,
    pub dtype: DType,
}

impl Writer {
    pub fn create(path: &Path, dims: Dims, dtype: DType) -> Result<Writer, Error> {
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?;
        let total = (dims.planes() * dims.plane() * dtype.bytes()) as u64;
        file.set_len(total)?;
        Ok(Writer { path: path.to_path_buf(), file, dims, dtype })
    }
    pub fn put(&self, p: P, data: &[f32]) -> Result<(), Error> {
        let n = self.dims.plane();
        debug_assert_eq!(data.len(), n);
        let buf = encode(data, self.dtype);
        pwrite_all(&self.file, &buf, (self.dims.idx(p) * n * self.dtype.bytes()) as u64)?;
        Ok(())
    }
    pub fn finish(self) -> Result<RawPlanes, Error> {
        self.file.sync_data().ok();
        Ok(RawPlanes { file: File::open(&self.path)?, path: self.path, dims: self.dims, dtype: self.dtype })
    }
}

/// f32 → 저장 형식 (반올림, 범위 밖은 자름, NaN → 0)
pub fn encode(data: &[f32], dt: DType) -> Vec<u8> {
    match dt {
        DType::U8 => data.iter().map(|&v| to_int(v, 255.0) as u8).collect(),
        DType::U16 => {
            let mut b = Vec::with_capacity(data.len() * 2);
            for &v in data {
                b.extend_from_slice(&(to_int(v, 65535.0) as u16).to_le_bytes());
            }
            b
        }
        DType::F32 => {
            let mut b = Vec::with_capacity(data.len() * 4);
            for &v in data {
                b.extend_from_slice(&v.to_le_bytes());
            }
            b
        }
    }
}

#[inline]
pub fn to_int(v: f32, max: f32) -> f32 {
    if v.is_nan() || v <= 0.0 {
        0.0
    } else if v >= max {
        max
    } else {
        (v + 0.5).floor()
    }
}

/// 형식에 맞게 값을 맞춤 (정수 형식이면 반올림·자르기)
pub fn quantize(data: &mut [f32], dt: DType) {
    if dt == DType::F32 {
        return;
    }
    let m = dt.max();
    for v in data.iter_mut() {
        *v = to_int(*v, m);
    }
}

/* ---------- 메모리에 든 사진 (PNG·JPEG 등 작은 사진) ---------- */
pub struct MemPlanes {
    pub dims: Dims,
    pub planes: Vec<Vec<f32>>,
}

impl PlaneSrc for MemPlanes {
    fn dims(&self) -> Dims {
        self.dims
    }
    fn read(&self, p: P, out: &mut [f32]) -> Result<(), Error> {
        out.copy_from_slice(&self.planes[self.dims.idx(p)]);
        Ok(())
    }
}

/* ---------- 최근에 읽은 면 기억 ---------- */
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    pub id: u32,
    pub plane: usize,
    pub level: u8,
}

pub struct PlaneCache {
    inner: Mutex<(HashMap<Key, (Arc<Vec<f32>>, u64)>, usize, u64)>,
    pub budget: usize,
}

impl PlaneCache {
    pub fn new(budget: usize) -> Self {
        PlaneCache { inner: Mutex::new((HashMap::new(), 0, 0)), budget }
    }
    pub fn get(&self, k: &Key) -> Option<Arc<Vec<f32>>> {
        let mut g = self.inner.lock().unwrap();
        g.2 += 1;
        let tick = g.2;
        g.0.get_mut(k).map(|e| {
            e.1 = tick;
            e.0.clone()
        })
    }
    pub fn put(&self, k: Key, v: Arc<Vec<f32>>) {
        let bytes = v.len() * 4;
        if bytes > self.budget / 2 {
            return;
        }
        let mut g = self.inner.lock().unwrap();
        g.2 += 1;
        let tick = g.2;
        if let Some(old) = g.0.insert(k, (v, tick)) {
            g.1 -= old.0.len() * 4;
        }
        g.1 += bytes;
        while g.1 > self.budget {
            let Some((&kk, _)) = g.0.iter().min_by_key(|e| e.1 .1) else { break };
            if let Some(e) = g.0.remove(&kk) {
                g.1 -= e.0.len() * 4;
            }
        }
    }
    pub fn drop_id(&self, id: u32) {
        let mut g = self.inner.lock().unwrap();
        let keys: Vec<Key> = g.0.keys().filter(|k| k.id == id).copied().collect();
        for k in keys {
            if let Some(e) = g.0.remove(&k) {
                g.1 -= e.0.len() * 4;
            }
        }
    }
    pub fn clear(&self) {
        let mut g = self.inner.lock().unwrap();
        g.0.clear();
        g.1 = 0;
    }
}
