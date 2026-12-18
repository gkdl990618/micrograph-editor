//! 빠른 읽기 캐시 파일: 512×512 타일을 무손실(비압축)로 차례대로 저장
//! 타일 위치는 계산으로 바로 찾음: (ty × 가로 타일 수 + tx) × 타일 바이트

use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::io::{pread_exact, pwrite_all};
use crate::px::{Block, Depth, Px};
use crate::Error;

pub const TILE: usize = 512;

pub struct TileStore {
    pub path: PathBuf,
    file: File,
    pub w: usize,
    pub h: usize,
    pub bands: usize,
    pub depth: Depth,
    pub ntx: usize,
    pub nty: usize,
    pub tile_bytes: usize,
    /// 캐시 안에서 이 단계를 구분하는 번호 (타일 기억용)
    pub level: usize,
}

impl TileStore {
    pub fn create(path: &Path, w: usize, h: usize, bands: usize, depth: Depth, level: usize) -> Result<Self, Error> {
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?;
        let ntx = w.div_ceil(TILE);
        let nty = h.div_ceil(TILE);
        let tile_bytes = TILE * TILE * bands * depth.bytes();
        file.set_len((ntx * nty * tile_bytes) as u64)?;
        Ok(TileStore { path: path.to_path_buf(), file, w, h, bands, depth, ntx, nty, tile_bytes, level })
    }

    pub fn open(path: &Path, w: usize, h: usize, bands: usize, depth: Depth, level: usize) -> Result<Self, Error> {
        let file = File::open(path)?;
        let ntx = w.div_ceil(TILE);
        let nty = h.div_ceil(TILE);
        let tile_bytes = TILE * TILE * bands * depth.bytes();
        if file.metadata()?.len() != (ntx * nty * tile_bytes) as u64 {
            return Err(Error::msg("캐시 파일 크기가 맞지 않음"));
        }
        Ok(TileStore { path: path.to_path_buf(), file, w, h, bands, depth, ntx, nty, tile_bytes, level })
    }

    /// 타일 한 줄(512줄 묶음)을 씀. rows: 가로 전체, 위에서 nrows줄만 씀
    pub fn write_tile_row<T: Px>(&self, ty: usize, rows: &Block<T>, nrows: usize) -> Result<(), Error> {
        debug_assert_eq!(rows.w, self.w);
        let bpp = self.bands * T::BYTES;
        let mut buf: Vec<u8> = Vec::with_capacity(self.tile_bytes * self.ntx);
        for tx in 0..self.ntx {
            let x0 = tx * TILE;
            let tw = (self.w - x0).min(TILE);
            for y in 0..TILE {
                if y < nrows {
                    let r = &rows.row(y)[x0 * self.bands..(x0 + tw) * self.bands];
                    if T::BYTES == 1 {
                        // u8: 그대로 복사
                        let s = unsafe { std::slice::from_raw_parts(r.as_ptr() as *const u8, r.len()) };
                        buf.extend_from_slice(s);
                    } else {
                        for &v in r {
                            v.write_le(&mut buf);
                        }
                    }
                    buf.resize(buf.len() + (TILE - tw) * bpp, 0);
                } else {
                    buf.resize(buf.len() + TILE * bpp, 0);
                }
            }
        }
        pwrite_all(&self.file, &buf, (ty * self.ntx * self.tile_bytes) as u64)?;
        Ok(())
    }

    pub fn read_tile(&self, tx: usize, ty: usize) -> Result<Vec<u8>, Error> {
        let mut buf = vec![0u8; self.tile_bytes];
        pread_exact(&self.file, &mut buf, ((ty * self.ntx + tx) * self.tile_bytes) as u64)?;
        Ok(buf)
    }

    /// 영역 읽기 (사진 밖은 0)
    pub fn read<T: Px>(&self, x0: i64, y0: i64, w: usize, h: usize, cache: &TileCache) -> Result<Block<T>, Error> {
        let mut out = Block::<T>::new(w, h, self.bands);
        let bx0 = x0.max(0) as usize;
        let by0 = y0.max(0) as usize;
        let bx1 = ((x0 + w as i64).min(self.w as i64)).max(0) as usize;
        let by1 = ((y0 + h as i64).min(self.h as i64)).max(0) as usize;
        if bx1 <= bx0 || by1 <= by0 {
            return Ok(out);
        }
        let b = self.bands;
        for ty in by0 / TILE..=(by1 - 1) / TILE {
            for tx in bx0 / TILE..=(bx1 - 1) / TILE {
                let tile = cache.get(self, tx, ty)?;
                let tx0 = tx * TILE;
                let ty0 = ty * TILE;
                let cx0 = bx0.max(tx0);
                let cx1 = bx1.min(tx0 + TILE);
                let cy0 = by0.max(ty0);
                let cy1 = by1.min(ty0 + TILE);
                for y in cy0..cy1 {
                    let src_off = ((y - ty0) * TILE + (cx0 - tx0)) * b * T::BYTES;
                    let n = (cx1 - cx0) * b;
                    let dst_row = (y as i64 - y0) as usize;
                    let dst_off = (dst_row * w + (cx0 as i64 - x0) as usize) * b;
                    let dst = &mut out.data[dst_off..dst_off + n];
                    let src = &tile[src_off..src_off + n * T::BYTES];
                    if T::BYTES == 1 {
                        let d = unsafe { std::slice::from_raw_parts_mut(dst.as_mut_ptr() as *mut u8, n) };
                        d.copy_from_slice(src);
                    } else {
                        for (i, v) in dst.iter_mut().enumerate() {
                            *v = T::read_le(&src[i * T::BYTES..]);
                        }
                    }
                }
            }
        }
        Ok(out)
    }
}

/// 최근에 읽은 타일을 기억해 둠 (같은 곳을 다시 그릴 때 디스크를 다시 읽지 않게)
pub struct TileCache {
    budget: usize,
    inner: Mutex<(HashMap<(usize, usize, usize), Arc<Vec<u8>>>, VecDeque<(usize, usize, usize)>, usize)>,
}

impl TileCache {
    pub fn new(budget: usize) -> Self {
        TileCache { budget, inner: Mutex::new((HashMap::new(), VecDeque::new(), 0)) }
    }
    pub fn get(&self, s: &TileStore, tx: usize, ty: usize) -> Result<Arc<Vec<u8>>, Error> {
        let key = (s.level, tx, ty);
        {
            let g = self.inner.lock().unwrap();
            if let Some(v) = g.0.get(&key) {
                return Ok(v.clone());
            }
        }
        let v = Arc::new(s.read_tile(tx, ty)?);
        let mut g = self.inner.lock().unwrap();
        if !g.0.contains_key(&key) {
            g.2 += v.len();
            g.0.insert(key, v.clone());
            g.1.push_back(key);
            while g.2 > self.budget {
                if let Some(k) = g.1.pop_front() {
                    if let Some(old) = g.0.remove(&k) {
                        g.2 -= old.len();
                    }
                } else {
                    break;
                }
            }
        }
        Ok(v)
    }
    pub fn clear(&self) {
        let mut g = self.inner.lock().unwrap();
        g.0.clear();
        g.1.clear();
        g.2 = 0;
    }
}
