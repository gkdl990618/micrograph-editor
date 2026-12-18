//! PNG·JPEG 큰 사진: 머리글 읽기와 줄 단위로 풀기

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use crate::px::{Block, Depth, Px};
use crate::Error;

pub fn png_header(path: &Path) -> Result<(usize, usize, usize, Depth), Error> {
    let mut dec = png::Decoder::new(BufReader::new(File::open(path)?));
    dec.set_transformations(png::Transformations::EXPAND);
    let r = dec.read_info().map_err(|e| Error::msg(format!("PNG를 읽을 수 없음: {}", e)))?;
    let info = r.info();
    let (ct, bd) = r.output_color_type();
    let bands = match ct {
        png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha => 1,
        _ => 3,
    };
    let depth = if bd == png::BitDepth::Sixteen { Depth::U16 } else { Depth::U8 };
    Ok((info.width as usize, info.height as usize, bands, depth))
}

pub fn jpeg_header(path: &Path) -> Result<(usize, usize, usize, Depth), Error> {
    use zune_jpeg::JpegDecoder;
    let data = std::fs::read(path)?;
    let mut d = JpegDecoder::new(&data[..]);
    d.decode_headers().map_err(|e| Error::msg(format!("JPEG를 읽을 수 없음: {:?}", e)))?;
    let (w, h) = d.dimensions().ok_or_else(|| Error::msg("JPEG 크기를 알 수 없음"))?;
    let comps = d.get_input_colorspace().map(|c| c.num_components()).unwrap_or(3);
    Ok((w, h, if comps == 1 { 1 } else { 3 }, Depth::U8))
}

/// 위에서부터 줄 묶음을 차례로 내 주는 것
pub trait RowSource<T: Px> {
    fn next_band(&mut self, n: usize) -> Result<Block<T>, Error>;
}

pub struct PngRows {
    reader: png::Reader<BufReader<File>>,
    w: usize,
    bands: usize,
    in_ch: usize,
    sixteen: bool,
    /// 격행(interlace) PNG는 한 번에 풀어 둠
    whole: Option<(Vec<u8>, usize, usize)>,
}

impl PngRows {
    pub fn new(path: &Path, bands: usize) -> Result<Self, Error> {
        let mut dec = png::Decoder::new(BufReader::new(File::open(path)?));
        dec.set_transformations(png::Transformations::EXPAND);
        let mut reader = dec.read_info().map_err(|e| Error::msg(format!("PNG를 읽을 수 없음: {}", e)))?;
        let (ct, bd) = reader.output_color_type();
        let in_ch = ct.samples();
        let w = reader.info().width as usize;
        let sixteen = bd == png::BitDepth::Sixteen;
        let whole = if reader.info().interlaced {
            let mut buf = vec![0u8; reader.output_buffer_size()];
            let fi = reader.next_frame(&mut buf).map_err(|e| Error::msg(format!("PNG를 풀 수 없음: {}", e)))?;
            Some((buf, fi.line_size, 0))
        } else {
            None
        };
        Ok(PngRows { reader, w, bands, in_ch, sixteen, whole })
    }
}

impl<T: Px> RowSource<T> for PngRows {
    fn next_band(&mut self, n: usize) -> Result<Block<T>, Error> {
        let mut out = Block::<T>::new(self.w, n, self.bands);
        for y in 0..n {
            let row: Vec<u8> = if let Some((buf, ls, pos)) = &mut self.whole {
                if *pos + *ls > buf.len() {
                    break;
                }
                let r = buf[*pos..*pos + *ls].to_vec();
                *pos += *ls;
                r
            } else {
                match self.reader.next_row().map_err(|e| Error::msg(format!("PNG를 풀 수 없음: {}", e)))? {
                    Some(r) => r.data().to_vec(),
                    None => break,
                }
            };
            let dst = out.row_mut(y);
            for x in 0..self.w {
                for b in 0..self.bands {
                    let s = x * self.in_ch + b;
                    dst[x * self.bands + b] = if self.sixteen {
                        // PNG 16-bit는 큰 쪽이 먼저
                        T::from_f(u16::from_be_bytes([row[s * 2], row[s * 2 + 1]]) as f32)
                    } else {
                        T::from_f(row[s] as f32)
                    };
                }
            }
        }
        Ok(out)
    }
}

pub struct MemRows {
    data: Vec<u8>,
    w: usize,
    bands: usize,
    y: usize,
}

impl MemRows {
    /// JPEG를 한 번에 풀어 둠 (JPEG는 줄 단위로 풀 수 없음)
    pub fn jpeg(path: &Path, bands: usize) -> Result<Self, Error> {
        use zune_jpeg::zune_core::colorspace::ColorSpace;
        use zune_jpeg::zune_core::options::DecoderOptions;
        use zune_jpeg::JpegDecoder;
        let data = std::fs::read(path)?;
        let opts = DecoderOptions::default()
            .jpeg_set_out_colorspace(if bands == 1 { ColorSpace::Luma } else { ColorSpace::RGB })
            .set_max_width(1 << 16)
            .set_max_height(1 << 16);
        let mut d = JpegDecoder::new_with_options(&data[..], opts);
        let px = d.decode().map_err(|e| Error::msg(format!("JPEG를 풀 수 없음: {:?}", e)))?;
        let (w, _) = d.dimensions().unwrap();
        Ok(MemRows { data: px, w, bands, y: 0 })
    }
}

impl<T: Px> RowSource<T> for MemRows {
    fn next_band(&mut self, n: usize) -> Result<Block<T>, Error> {
        let mut out = Block::<T>::new(self.w, n, self.bands);
        let rb = self.w * self.bands;
        for y in 0..n {
            let s = (self.y + y) * rb;
            if s + rb > self.data.len() {
                break;
            }
            for (i, v) in out.row_mut(y).iter_mut().enumerate() {
                *v = T::from_f(self.data[s + i] as f32);
            }
        }
        self.y += n;
        Ok(out)
    }
}
