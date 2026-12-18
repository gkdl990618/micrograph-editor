//! 사진 한 장: 원본(L0)과 축소 단계(L1, L2, …)에서 원하는 영역을 원래 깊이로 읽음

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use rayon::prelude::*;

use crate::io::pread_exact;
use crate::px::{Block, Depth, Px};
use crate::store::{TileCache, TileStore};
use crate::tif::{ChunkReader, Dir, TiffFile, TiffMeta};
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// 비압축 TIFF: 파일에서 바로 읽음
    Raw,
    /// 타일 TIFF: 타일 단위로 풀어 읽음
    Tiled,
    /// 압축 strip TIFF: 처음 한 번 빠른 읽기 캐시를 만듦
    Strips,
    /// PNG·JPEG: 처음 한 번 풀어서 빠른 읽기 캐시를 만듦
    Other,
}

/// 원본 해상도(L0)를 읽는 방법
pub enum L0 {
    Tiff(ChunkReader),
    Store(TileStore),
    /// 캐시를 만들기 전 (PNG·JPEG)
    None,
}

/// 최근에 푼 TIFF 조각을 기억해 둠
pub struct ChunkCache {
    budget: usize,
    inner: Mutex<(HashMap<u32, Arc<(Vec<u8>, u32, u32)>>, VecDeque<u32>, usize)>,
}

impl ChunkCache {
    pub fn new(budget: usize) -> Self {
        ChunkCache { budget, inner: Mutex::new((HashMap::new(), VecDeque::new(), 0)) }
    }
    pub fn get(&self, rd: &ChunkReader, idx: u32) -> Result<Arc<(Vec<u8>, u32, u32)>, Error> {
        if let Some(v) = self.inner.lock().unwrap().0.get(&idx) {
            return Ok(v.clone());
        }
        let v = Arc::new(rd.read_chunk(idx)?);
        let mut g = self.inner.lock().unwrap();
        if !g.0.contains_key(&idx) && v.0.len() <= self.budget {
            g.2 += v.0.len();
            g.0.insert(idx, v.clone());
            g.1.push_back(idx);
            while g.2 > self.budget {
                match g.1.pop_front() {
                    Some(k) => {
                        if let Some(o) = g.0.remove(&k) {
                            g.2 -= o.0.len();
                        }
                    }
                    None => break,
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

pub struct Source {
    pub path: PathBuf,
    pub w: usize,
    pub h: usize,
    pub bands: usize,
    pub depth: Depth,
    pub kind: Kind,
    /// 흰색이 0인 회색 사진(PhotometricInterpretation = 0): 읽을 때 뒤집어서 보이는 그대로 다룸
    pub invert: bool,
    pub meta: TiffMeta,
    pub file_size: u64,
    pub mtime: u64,
    pub l0: RwLock<L0>,
    pub levels: RwLock<Vec<TileStore>>,
    /// 16-bit 화면 표시 범위 (사진 전체의 최솟값·최댓값, 지금 프로그램과 같음)
    pub lohi: RwLock<(f32, f32)>,
    pub tiles: TileCache,
    pub chunks: ChunkCache,
    /// 원본 TIFF의 저장 방식 (비압축 strip 직접 읽기에 씀)
    pub dir: Option<Dir>,
    pub big_endian: bool,
}

pub fn file_stamp(path: &Path) -> Result<(u64, u64), Error> {
    let m = std::fs::metadata(path)?;
    let mt = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Ok((m.len(), mt))
}

pub fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

impl Source {
    /// 머리글만 읽어 크기·형식을 알아냄 (화소는 읽지 않음)
    pub fn open(path: &Path) -> Result<Source, Error> {
        let (file_size, mtime) = file_stamp(path)?;
        let ext = ext_of(path);
        let mut magic = [0u8; 8];
        {
            let f = std::fs::File::open(path)?;
            pread_exact(&f, &mut magic, 0)?;
        }
        let is_tiff = &magic[..4] == b"II*\0" || &magic[..4] == b"MM\0*" || &magic[..4] == b"II+\0" || &magic[..4] == b"MM\0+";
        if is_tiff {
            let tf = TiffFile::open(path)?;
            let dir = tf.dirs[tf.main].clone();
            dir.check().map_err(Error::msg)?;
            let depth = dir.depth().unwrap();
            let kind = if dir.raw() {
                Kind::Raw
            } else if dir.tiled {
                Kind::Tiled
            } else {
                Kind::Strips
            };
            let bands = dir.out_bands();
            let rd = ChunkReader::new(path, dir.clone(), tf.big_endian)?;
            let (lo, hi) = match depth {
                Depth::U8 => (0.0, 255.0),
                Depth::U16 => (0.0, 65535.0),
            };
            return Ok(Source {
                path: path.to_path_buf(),
                w: dir.w as usize,
                h: dir.h as usize,
                bands,
                depth,
                kind,
                invert: dir.photometric == 0,
                meta: tf.meta,
                file_size,
                mtime,
                l0: RwLock::new(L0::Tiff(rd)),
                levels: RwLock::new(Vec::new()),
                lohi: RwLock::new((lo, hi)),
                tiles: TileCache::new(384 << 20),
                chunks: ChunkCache::new(384 << 20),
                dir: Some(dir),
                big_endian: tf.big_endian,
            });
        }
        // PNG·JPEG: 머리글에서 크기만 읽음
        let (w, h, bands, depth) = if &magic[..8] == b"\x89PNG\r\n\x1a\n" {
            crate::other::png_header(path)?
        } else if magic[0] == 0xFF && magic[1] == 0xD8 {
            crate::other::jpeg_header(path)?
        } else {
            return Err(Error::msg(format!("대용량 처리는 TIFF·PNG·JPEG만 지원함 (.{})", ext)));
        };
        Ok(Source {
            path: path.to_path_buf(),
            w,
            h,
            bands,
            depth,
            kind: Kind::Other,
            invert: false,
            meta: TiffMeta::default(),
            file_size,
            mtime,
            l0: RwLock::new(L0::None),
            levels: RwLock::new(Vec::new()),
            lohi: RwLock::new(match depth {
                Depth::U8 => (0.0, 255.0),
                Depth::U16 => (0.0, 65535.0),
            }),
            tiles: TileCache::new(384 << 20),
            chunks: ChunkCache::new(256 << 20),
            dir: None,
            big_endian: false,
        })
    }

    pub fn n_levels(&self) -> usize {
        1 + self.levels.read().unwrap().len()
    }

    /// 단계 L의 크기
    pub fn level_dims(&self, l: usize) -> (usize, usize) {
        if l == 0 {
            (self.w, self.h)
        } else {
            let g = self.levels.read().unwrap();
            let s = &g[l - 1];
            (s.w, s.h)
        }
    }

    /// 단계 L에서 영역 읽기 (좌표는 그 단계의 화소, 사진 밖은 0)
    pub fn read<T: Px>(&self, l: usize, x0: i64, y0: i64, w: usize, h: usize) -> Result<Block<T>, Error> {
        if l == 0 {
            return self.read_l0(x0, y0, w, h);
        }
        let g = self.levels.read().unwrap();
        g[l - 1].read(x0, y0, w, h, &self.tiles)
    }

    pub fn read_l0<T: Px>(&self, x0: i64, y0: i64, w: usize, h: usize) -> Result<Block<T>, Error> {
        let g = self.l0.read().unwrap();
        match &*g {
            L0::Store(s) => s.read(x0, y0, w, h, &self.tiles),
            L0::Tiff(rd) => self.read_tiff(rd, x0, y0, w, h),
            L0::None => Err(Error::msg("사진을 아직 준비하지 못함")),
        }
    }

    fn read_tiff<T: Px>(&self, rd: &ChunkReader, x0: i64, y0: i64, w: usize, h: usize) -> Result<Block<T>, Error> {
        let d = &rd.dir;
        let mut out = Block::<T>::new(w, h, self.bands);
        let bx0 = x0.max(0) as usize;
        let by0 = y0.max(0) as usize;
        let bx1 = ((x0 + w as i64).min(self.w as i64)).max(0) as usize;
        let by1 = ((y0 + h as i64).min(self.h as i64)).max(0) as usize;
        if bx1 <= bx0 || by1 <= by0 {
            return Ok(out);
        }
        let bands = self.bands;
        let spp = d.spp as usize;
        let bps = T::BYTES;
        let planar = d.planar == 2 && spp > 1;
        let inv = self.invert;
        // 1) 비압축 strip(면 분리 아님): 필요한 줄의 필요한 부분만 파일에서 바로 읽음
        if d.raw() && !d.tiled && !planar {
            let row_bytes = d.w as usize * spp * bps;
            let file = std::fs::File::open(&self.path)?;
            let rows: Vec<usize> = (by0..by1).collect();
            let seg = (bx1 - bx0) * spp * bps;
            let res: Vec<Result<Vec<u8>, Error>> = rows
                .par_chunks(64)
                .map(|chunk| {
                    let mut buf = vec![0u8; seg * chunk.len()];
                    for (k, &y) in chunk.iter().enumerate() {
                        let s = y / d.ch as usize;
                        let off = d.offsets[s] + ((y - s * d.ch as usize) * row_bytes + bx0 * spp * bps) as u64;
                        pread_exact(&file, &mut buf[k * seg..(k + 1) * seg], off)?;
                    }
                    Ok(buf)
                })
                .collect();
            let mut y = by0;
            for r in res {
                let buf = r?;
                for k in 0..buf.len() / seg.max(1) {
                    let src = &buf[k * seg..(k + 1) * seg];
                    let dst_y = (y as i64 - y0) as usize;
                    let dst_off = (dst_y * w + (bx0 as i64 - x0) as usize) * bands;
                    convert_px::<T>(src, &mut out.data[dst_off..dst_off + (bx1 - bx0) * bands], bx1 - bx0, spp, bands, inv, self.big_endian && bps == 2 && !cfg!(target_endian = "big"));
                    y += 1;
                }
            }
            return Ok(out);
        }
        // 2) 조각 단위 (타일, 압축 strip, 면 분리)
        let ca = d.chunks_across() as usize;
        let (cw, ch) = (d.cw as usize, d.ch as usize);
        let per = d.chunks_per_plane() as usize;
        let mut idxs = Vec::new();
        for cy in by0 / ch..=(by1 - 1) / ch {
            for cx in bx0 / cw.min(d.w as usize)..=((bx1 - 1) / if d.tiled { cw } else { d.w as usize }) {
                idxs.push(cy * ca + cx);
            }
        }
        let planes = if planar { bands } else { 1 };
        let mut jobs = Vec::new();
        for &i in &idxs {
            for p in 0..planes {
                jobs.push((i, p, (p * per + i) as u32));
            }
        }
        let decoded: Vec<Result<(usize, usize, Arc<(Vec<u8>, u32, u32)>), Error>> =
            jobs.par_iter().map(|&(i, p, ci)| self.chunks.get(rd, ci).map(|c| (i, p, c))).collect();
        for r in decoded {
            let (i, p, c) = r?;
            let (buf, stride_w, rows) = (&c.0, c.1 as usize, c.2 as usize);
            let (cxi, cyi) = (i % ca, i / ca);
            let tx0 = if d.tiled { cxi * cw } else { 0 };
            let ty0 = cyi * ch;
            let dw = if d.tiled { (d.w as usize - tx0).min(cw) } else { d.w as usize };
            let ox0 = bx0.max(tx0);
            let ox1 = bx1.min(tx0 + dw);
            let oy0 = by0.max(ty0);
            let oy1 = by1.min(ty0 + rows);
            if ox1 <= ox0 || oy1 <= oy0 {
                continue;
            }
            let s_spp = if planar { 1 } else { spp };
            for y in oy0..oy1 {
                let src_off = ((y - ty0) * stride_w + (ox0 - tx0)) * s_spp * bps;
                let src = &buf[src_off..src_off + (ox1 - ox0) * s_spp * bps];
                let dst_y = (y as i64 - y0) as usize;
                let dst_off = (dst_y * w + (ox0 as i64 - x0) as usize) * bands;
                let n = ox1 - ox0;
                if planar {
                    // 면 분리: 이 면(p)의 값을 띠 p에 넣음
                    let dst = &mut out.data[dst_off..dst_off + n * bands];
                    for k in 0..n {
                        let mut v = T::read_le(&src[k * bps..]);
                        if inv {
                            v = T::from_f(T::MAX - v.f());
                        }
                        dst[k * bands + p] = v;
                    }
                } else {
                    convert_px::<T>(src, &mut out.data[dst_off..dst_off + n * bands], n, spp, bands, inv, false);
                }
            }
        }
        // JPEG 압축 YCbCr: 풀린 값은 YCbCr이므로 RGB로 바꿈 (JFIF 식)
        if d.photometric == 6 && bands == 3 && T::BYTES == 1 {
            out.data.par_chunks_mut(3).for_each(|p| {
                let (y, cb, cr) = (p[0].f(), p[1].f() - 128.0, p[2].f() - 128.0);
                p[0] = T::from_f(y + 1.402 * cr);
                p[1] = T::from_f(y - 0.344136 * cb - 0.714136 * cr);
                p[2] = T::from_f(y + 1.772 * cb);
            });
        }
        Ok(out)
    }

    /// 빠른 읽기 캐시를 쓰도록 바꿈
    pub fn set_l0_store(&self, s: TileStore) {
        *self.l0.write().unwrap() = L0::Store(s);
        self.chunks.clear();
    }
}

/// 저장된 화소 바이트(spp개 샘플) → T 띠(bands개). swap: 16-bit 바이트 순서 뒤집기
#[inline]
pub fn convert_px<T: Px>(src: &[u8], dst: &mut [T], n: usize, spp: usize, bands: usize, inv: bool, swap: bool) {
    let bps = T::BYTES;
    if bps == 1 && spp == bands && !inv {
        let d = unsafe { std::slice::from_raw_parts_mut(dst.as_mut_ptr() as *mut u8, n * bands) };
        d.copy_from_slice(&src[..n * bands]);
        return;
    }
    for k in 0..n {
        for b in 0..bands {
            let o = (k * spp + b) * bps;
            let mut v = if swap { T::read_le(&[src[o + 1], src[o]]) } else { T::read_le(&src[o..]) };
            if inv {
                v = T::from_f(T::MAX - v.f());
            }
            dst[k * bands + b] = v;
        }
    }
}
