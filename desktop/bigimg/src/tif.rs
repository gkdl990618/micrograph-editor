//! TIFF 읽기: 태그(크기·저장 방식·메타데이터)와 조각(strip/tile) 단위 읽기
//! - 비압축 조각은 파일에서 바로 읽음 (디코더를 거치지 않음)
//! - 압축 조각은 tiff 크레이트로 풀어 씀 (LZW·Deflate·PackBits·JPEG, 예측기 포함)

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::Mutex;

use tiff::decoder::{Decoder, Limits};
use tiff::tags::Tag;

use crate::io::pread_exact;
use crate::px::Depth;
use crate::Error;

/// 사진 한 장(IFD 하나)의 저장 방식
#[derive(Clone, Debug)]
pub struct Dir {
    pub index: usize,
    pub w: u32,
    pub h: u32,
    pub spp: u16,
    pub bits: u16,
    pub sample_format: u16,
    pub photometric: u16,
    pub planar: u16,
    pub compression: u16,
    pub predictor: u16,
    pub tiled: bool,
    /// 조각 크기: 타일이면 타일 가로·세로, strip이면 (사진 가로, RowsPerStrip)
    pub cw: u32,
    pub ch: u32,
    pub offsets: Vec<u64>,
    pub counts: Vec<u64>,
    pub orientation: u16,
}

impl Dir {
    pub fn depth(&self) -> Option<Depth> {
        match self.bits {
            8 => Some(Depth::U8),
            16 => Some(Depth::U16),
            _ => None,
        }
    }
    /// 화면·저장에 쓰는 띠 수: 회색(+알파) → 1, RGB(+알파/기타) → 3
    pub fn out_bands(&self) -> usize {
        if self.spp >= 3 && self.photometric != 0 && self.photometric != 1 {
            3
        } else {
            1
        }
    }
    pub fn chunks_across(&self) -> u32 {
        if self.tiled {
            self.w.div_ceil(self.cw)
        } else {
            1
        }
    }
    pub fn chunks_down(&self) -> u32 {
        self.h.div_ceil(self.ch)
    }
    /// 한 면(planar가 아니면 전체)의 조각 수
    pub fn chunks_per_plane(&self) -> u32 {
        self.chunks_across() * self.chunks_down()
    }
    /// 바로 읽을 수 있는(비압축) 조각인지
    pub fn raw(&self) -> bool {
        self.compression == 1
    }
    /// 이 프로그램이 처리할 수 있는 형식인지 (안 되면 이유)
    pub fn check(&self) -> Result<(), String> {
        if self.bits != 8 && self.bits != 16 {
            return Err(format!("{}-bit 사진은 지원하지 않음 (8·16-bit만)", self.bits));
        }
        if self.sample_format != 1 {
            return Err("부호 있는 정수·실수 화소 사진은 지원하지 않음".into());
        }
        match self.photometric {
            0 | 1 | 2 | 6 => {}
            3 => return Err("색상표(팔레트) 사진은 지원하지 않음".into()),
            5 => return Err("CMYK 사진은 지원하지 않음".into()),
            p => return Err(format!("색 방식 {} 사진은 지원하지 않음", p)),
        }
        if self.photometric == 6 && (self.compression != 7 || self.bits != 8 || self.planar == 2) {
            return Err("JPEG 압축이 아닌 YCbCr 사진은 지원하지 않음".into());
        }
        if self.w == 0 || self.h == 0 || self.cw == 0 || self.ch == 0 {
            return Err("사진 크기 정보가 잘못됨".into());
        }
        let need = (self.chunks_per_plane() as usize) * if self.planar == 2 { self.spp as usize } else { 1 };
        if self.offsets.len() < need || self.counts.len() < need {
            return Err("조각 위치 정보가 부족함 (손상된 TIFF)".into());
        }
        Ok(())
    }
}

/// 파일 전체 정보 + 배율 관련 태그
#[derive(Clone, Debug, Default)]
pub struct TiffMeta {
    pub desc: String,
    pub software: String,
    pub xres: f64,
    pub yres: f64,
    pub unit: u16,
}

pub struct TiffFile {
    pub big_endian: bool,
    pub dirs: Vec<Dir>,
    /// 가장 큰 사진 (지금 프로그램과 같이 가장 큰 IFD를 씀)
    pub main: usize,
    pub meta: TiffMeta,
}

fn open_decoder(path: &Path) -> Result<Decoder<BufReader<File>>, Error> {
    let f = File::open(path)?;
    Ok(Decoder::new(BufReader::with_capacity(1 << 16, f))
        .map_err(|e| Error::msg(format!("TIFF를 읽을 수 없음: {}", e)))?
        .with_limits(Limits::unlimited()))
}

fn tag_u64(d: &mut Decoder<BufReader<File>>, t: Tag) -> Option<u64> {
    d.find_tag(t).ok().flatten().and_then(|v| v.into_u64().ok())
}

fn tag_vec(d: &mut Decoder<BufReader<File>>, t: Tag) -> Vec<u64> {
    d.find_tag(t).ok().flatten().and_then(|v| v.into_u64_vec().ok()).unwrap_or_default()
}

fn tag_str(d: &mut Decoder<BufReader<File>>, t: Tag) -> String {
    d.find_tag(t).ok().flatten().and_then(|v| v.into_string().ok()).unwrap_or_default()
}

fn tag_f64(d: &mut Decoder<BufReader<File>>, t: Tag) -> f64 {
    d.find_tag(t).ok().flatten().and_then(|v| v.into_f64().ok()).unwrap_or(0.0)
}

impl TiffFile {
    /// TIFF 파일의 모든 IFD를 읽음 (화소는 읽지 않음)
    pub fn open(path: &Path) -> Result<TiffFile, Error> {
        // 머리글: 바이트 순서
        let f = File::open(path)?;
        let mut head = [0u8; 4];
        pread_exact(&f, &mut head, 0)?;
        let big_endian = match &head[..2] {
            b"II" => false,
            b"MM" => true,
            _ => return Err(Error::msg("TIFF 파일이 아님")),
        };
        let mut d = open_decoder(path)?;
        let mut dirs = Vec::new();
        let mut meta = TiffMeta::default();
        let mut index = 0usize;
        loop {
            let (w, h) = d.dimensions().map_err(|e| Error::msg(e.to_string()))?;
            let bits_v = tag_vec(&mut d, Tag::BitsPerSample);
            let bits = bits_v.first().copied().unwrap_or(1) as u16;
            let spp = tag_u64(&mut d, Tag::SamplesPerPixel).unwrap_or(1) as u16;
            let tiled = d.find_tag(Tag::TileWidth).ok().flatten().is_some();
            let (cw, ch, offsets, counts) = if tiled {
                (
                    tag_u64(&mut d, Tag::TileWidth).unwrap_or(0) as u32,
                    tag_u64(&mut d, Tag::TileLength).unwrap_or(0) as u32,
                    tag_vec(&mut d, Tag::TileOffsets),
                    tag_vec(&mut d, Tag::TileByteCounts),
                )
            } else {
                let rps = tag_u64(&mut d, Tag::RowsPerStrip).unwrap_or(h as u64).min(h as u64).max(1) as u32;
                (w, rps, tag_vec(&mut d, Tag::StripOffsets), tag_vec(&mut d, Tag::StripByteCounts))
            };
            let dir = Dir {
                index,
                w,
                h,
                spp,
                bits: if bits_v.iter().all(|&b| b as u16 == bits) { bits } else { 0 },
                sample_format: tag_vec(&mut d, Tag::SampleFormat).first().copied().unwrap_or(1) as u16,
                photometric: tag_u64(&mut d, Tag::PhotometricInterpretation).unwrap_or(1) as u16,
                planar: tag_u64(&mut d, Tag::PlanarConfiguration).unwrap_or(1) as u16,
                compression: tag_u64(&mut d, Tag::Compression).unwrap_or(1) as u16,
                predictor: tag_u64(&mut d, Tag::Predictor).unwrap_or(1) as u16,
                tiled,
                cw,
                ch,
                offsets,
                counts,
                orientation: tag_u64(&mut d, Tag::Orientation).unwrap_or(1) as u16,
            };
            if index == 0 {
                meta.desc = tag_str(&mut d, Tag::ImageDescription);
                meta.software = tag_str(&mut d, Tag::Software);
                meta.xres = tag_f64(&mut d, Tag::XResolution);
                meta.yres = tag_f64(&mut d, Tag::YResolution);
                meta.unit = tag_u64(&mut d, Tag::ResolutionUnit).unwrap_or(2) as u16;
            } else if meta.desc.is_empty() {
                // 지금 프로그램과 같이: 여러 IFD 중 설명 글이 있는 곳에서 PixelSize를 찾음
                meta.desc = tag_str(&mut d, Tag::ImageDescription);
            }
            dirs.push(dir);
            index += 1;
            if !d.more_images() || index > 64 {
                break;
            }
            if d.next_image().is_err() {
                break;
            }
        }
        if dirs.is_empty() {
            return Err(Error::msg("TIFF 안에 사진이 없음"));
        }
        let main = (0..dirs.len()).max_by_key(|&i| dirs[i].w as u64 * dirs[i].h as u64).unwrap();
        Ok(TiffFile { big_endian, dirs, main, meta })
    }
}

/// 조각을 풀어 주는 도구: 비압축은 파일에서 바로, 압축은 디코더(여러 개를 돌려 씀)로
pub struct ChunkReader {
    path: std::path::PathBuf,
    file: File,
    pub dir: Dir,
    big_endian: bool,
    pool: Mutex<Vec<Decoder<BufReader<File>>>>,
}

impl ChunkReader {
    pub fn new(path: &Path, dir: Dir, big_endian: bool) -> Result<Self, Error> {
        Ok(ChunkReader { path: path.to_path_buf(), file: File::open(path)?, dir, big_endian, pool: Mutex::new(Vec::new()) })
    }

    /// 조각 하나의 화소 영역 크기 (가장자리 조각은 작음)
    pub fn chunk_dims(&self, idx: u32) -> (u32, u32) {
        let d = &self.dir;
        let per = d.chunks_per_plane();
        let i = idx % per;
        let (cx, cy) = (i % d.chunks_across(), i / d.chunks_across());
        if d.tiled {
            // 타일은 가장자리도 원래 크기로 저장되지만, 쓸 수 있는 영역만 셈
            ((d.w - cx * d.cw).min(d.cw), (d.h - cy * d.ch).min(d.ch))
        } else {
            (d.w, (d.h - cy * d.ch).min(d.ch))
        }
    }

    /// 조각 하나를 풀어서 (가로 stride = 저장된 조각 가로) 원래 샘플 순서 그대로, u8 또는 u16(시스템 바이트 순서)로 돌려줌
    /// 반환: (바이트, 조각 가로(저장 단위), 조각 세로(데이터))
    pub fn read_chunk(&self, idx: u32) -> Result<(Vec<u8>, u32, u32), Error> {
        let d = &self.dir;
        let samples = if d.planar == 2 { 1 } else { d.spp as usize };
        let bps = (d.bits / 8) as usize;
        let (dw, dh) = self.chunk_dims(idx);
        // 타일은 가장자리도 전체 타일 크기로 저장됨
        let sw = if d.tiled { d.cw } else { dw };
        let sh = if d.tiled { d.ch } else { dh };
        if d.raw() {
            let off = d.offsets[idx as usize];
            let need = sw as usize * sh as usize * samples * bps;
            let avail = d.counts[idx as usize] as usize;
            let mut buf = vec![0u8; need];
            let n = need.min(avail);
            if n > 0 {
                pread_exact(&self.file, &mut buf[..n], off)?;
            }
            if bps == 2 && self.big_endian != cfg!(target_endian = "big") {
                for c in buf.chunks_exact_mut(2) {
                    c.swap(0, 1);
                }
            }
            return Ok((buf, sw, dh));
        }
        // 압축 조각: 디코더로 풀기
        let mut dec = match self.pool.lock().unwrap().pop() {
            Some(x) => x,
            None => {
                let mut x = open_decoder(&self.path)?;
                if self.dir.index > 0 {
                    x.seek_to_image(self.dir.index).map_err(|e| Error::msg(e.to_string()))?;
                }
                x
            }
        };
        let res = (|| -> Result<(Vec<u8>, u32, u32), Error> {
            let lay = dec.image_chunk_buffer_layout(idx).map_err(|e| Error::msg(format!("TIFF 조각을 풀 수 없음: {}", e)))?;
            let mut buf = vec![0u8; lay.len];
            dec.read_chunk_bytes(idx, &mut buf).map_err(|e| Error::msg(format!("TIFF 조각을 풀 수 없음: {}", e)))?;
            let (cw, ch) = dec.chunk_data_dimensions(idx);
            // 디코더는 데이터 영역(cw×ch)만 빽빽하게 채움
            Ok((buf, cw, ch))
        })();
        self.pool.lock().unwrap().push(dec);
        let (buf, cw, ch) = res?;
        let _ = (dw, sh);
        Ok((buf, cw, ch))
    }
}
