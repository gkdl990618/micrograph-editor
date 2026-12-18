//! 픽셀 자료형 (8-bit / 16-bit)과 영역 블록, 화면 표시용 변환

/// 한 화소 값의 자료형: u8 또는 u16
pub trait Px: Copy + Default + Send + Sync + PartialOrd + 'static {
    const MAX: f32;
    const BYTES: usize;
    fn f(self) -> f32;
    fn from_f(v: f32) -> Self;
    fn read_le(b: &[u8]) -> Self;
    fn write_le(self, out: &mut Vec<u8>);
}

impl Px for u8 {
    const MAX: f32 = 255.0;
    const BYTES: usize = 1;
    #[inline]
    fn f(self) -> f32 {
        self as f32
    }
    #[inline]
    fn from_f(v: f32) -> Self {
        if v <= 0.0 {
            0
        } else if v >= 255.0 {
            255
        } else {
            (v + 0.5) as u8
        }
    }
    #[inline]
    fn read_le(b: &[u8]) -> Self {
        b[0]
    }
    #[inline]
    fn write_le(self, out: &mut Vec<u8>) {
        out.push(self)
    }
}

impl Px for u16 {
    const MAX: f32 = 65535.0;
    const BYTES: usize = 2;
    #[inline]
    fn f(self) -> f32 {
        self as f32
    }
    #[inline]
    fn from_f(v: f32) -> Self {
        if v <= 0.0 {
            0
        } else if v >= 65535.0 {
            65535
        } else {
            (v + 0.5) as u16
        }
    }
    #[inline]
    fn read_le(b: &[u8]) -> Self {
        u16::from_le_bytes([b[0], b[1]])
    }
    #[inline]
    fn write_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Depth {
    U8,
    U16,
}

impl Depth {
    pub fn bytes(self) -> usize {
        match self {
            Depth::U8 => 1,
            Depth::U16 => 2,
        }
    }
    pub fn bits(self) -> u32 {
        (self.bytes() * 8) as u32
    }
}

/// 사진 일부(또는 전체 줄 묶음)의 화소: 원래 깊이 그대로, 띠(band) 1개(회색) 또는 3개(RGB)
#[derive(Clone, Debug)]
pub struct Block<T: Px> {
    pub w: usize,
    pub h: usize,
    pub bands: usize,
    pub data: Vec<T>,
}

impl<T: Px> Block<T> {
    pub fn new(w: usize, h: usize, bands: usize) -> Self {
        Block { w, h, bands, data: vec![T::default(); w * h * bands] }
    }
    #[inline]
    pub fn row(&self, y: usize) -> &[T] {
        let n = self.w * self.bands;
        &self.data[y * n..(y + 1) * n]
    }
    #[inline]
    pub fn row_mut(&mut self, y: usize) -> &mut [T] {
        let n = self.w * self.bands;
        &mut self.data[y * n..(y + 1) * n]
    }
}

/// 원래 깊이를 모르는 상태로 주고받을 때 쓰는 블록
pub enum AnyBlock {
    U8(Block<u8>),
    U16(Block<u16>),
}

/// 화면 표시용 8-bit 변환: 16-bit는 lo~hi를 0~255로 선형 변환 (지금 프로그램과 같은 식: round((v − lo)·255/max(1, hi − lo)))
#[derive(Clone, Copy, Debug)]
pub struct Disp {
    pub lo: f32,
    pub k: f32,
}

impl Disp {
    pub fn new(depth: Depth, lo: f32, hi: f32) -> Self {
        match depth {
            Depth::U8 => Disp { lo: 0.0, k: 1.0 },
            Depth::U16 => Disp { lo, k: 255.0 / (hi - lo).max(1.0) },
        }
    }
    #[inline]
    pub fn map(&self, v: f32) -> u8 {
        let r = ((v - self.lo) * self.k).round();
        if r <= 0.0 {
            0
        } else if r >= 255.0 {
            255
        } else {
            r as u8
        }
    }
}

/// 블록 → 화면 표시용 RGBA 8-bit
pub fn to_rgba<T: Px>(b: &Block<T>, d: &Disp) -> Vec<u8> {
    let n = b.w * b.h;
    let mut out = vec![255u8; n * 4];
    if b.bands == 1 {
        for (i, v) in b.data.iter().enumerate() {
            let g = d.map(v.f());
            out[i * 4] = g;
            out[i * 4 + 1] = g;
            out[i * 4 + 2] = g;
        }
    } else {
        for i in 0..n {
            out[i * 4] = d.map(b.data[i * 3].f());
            out[i * 4 + 1] = d.map(b.data[i * 3 + 1].f());
            out[i * 4 + 2] = d.map(b.data[i * 3 + 2].f());
        }
    }
    out
}

/// 블록 → 회색값 8-bit (지금 프로그램의 자동 감지와 같은 식: (299R + 587G + 114B) / 1000, 소수점 버림)
pub fn to_gray<T: Px>(b: &Block<T>, d: &Disp) -> Vec<u8> {
    let n = b.w * b.h;
    if b.bands == 1 {
        b.data.iter().map(|v| d.map(v.f())).collect()
    } else {
        (0..n)
            .map(|i| {
                let r = d.map(b.data[i * 3].f()) as u32;
                let g = d.map(b.data[i * 3 + 1].f()) as u32;
                let bb = d.map(b.data[i * 3 + 2].f()) as u32;
                ((r * 299 + g * 587 + bb * 114) / 1000) as u8
            })
            .collect()
    }
}

/// 밝기·대비 (지금 프로그램과 같은 식): v' = (v − 127.5)·2^(대비/50) + 127.5 + 밝기·1.28
/// 16-bit는 화면 표시 범위(lo~hi)로 환산해 같은 결과가 되게 함
#[derive(Clone, Copy, Debug)]
pub struct Adj {
    pub f: f32,
    pub off: f32,
    pub on: bool,
}

impl Adj {
    pub fn new(b: f32, c: f32, depth: Depth, lo: f32, hi: f32) -> Self {
        if b == 0.0 && c == 0.0 {
            return Adj { f: 1.0, off: 0.0, on: false };
        }
        let f = 2f32.powf(c / 50.0);
        match depth {
            Depth::U8 => Adj { f, off: 127.5 * (1.0 - f) + 1.28 * b, on: true },
            Depth::U16 => {
                let span = (hi - lo).max(1.0);
                let c16 = lo + 127.5 * span / 255.0;
                Adj { f, off: c16 * (1.0 - f) + 1.28 * b * span / 255.0, on: true }
            }
        }
    }
    #[inline]
    pub fn apply<T: Px>(&self, v: T) -> T {
        if !self.on {
            return v;
        }
        // 8-bit는 지금 프로그램의 표(Math.round 후 0~255로 자름)와 같은 값
        T::from_f((v.f() * self.f + self.off).round())
    }
}
