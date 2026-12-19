//! 분석용 다차원 사진의 정보: 크기(X·Y·Z·C·T·M), 화소 형식, 배율, 채널, 타일 위치, 처리 이력

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 화소 형식 (계산은 모두 f32로 하고, 저장할 때 이 형식으로 바꿈)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DType {
    U8,
    U16,
    F32,
}

impl DType {
    pub fn bytes(self) -> usize {
        match self {
            DType::U8 => 1,
            DType::U16 => 2,
            DType::F32 => 4,
        }
    }
    pub fn max(self) -> f32 {
        match self {
            DType::U8 => 255.0,
            DType::U16 => 65535.0,
            DType::F32 => f32::MAX,
        }
    }
    pub fn parse(s: &str) -> Option<DType> {
        match s {
            "u8" => Some(DType::U8),
            "u16" => Some(DType::U16),
            "f32" => Some(DType::F32),
            _ => None,
        }
    }
    /// 두 형식을 함께 담을 수 있는 형식
    pub fn wider(self, o: DType) -> DType {
        if self == DType::F32 || o == DType::F32 {
            DType::F32
        } else if self == DType::U16 || o == DType::U16 {
            DType::U16
        } else {
            DType::U8
        }
    }
}

/// 크기: 가로·세로·Z·채널·시간·타일(M)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dims {
    pub x: usize,
    pub y: usize,
    pub z: usize,
    pub c: usize,
    pub t: usize,
    pub m: usize,
}

impl Dims {
    pub fn new(x: usize, y: usize, z: usize, c: usize, t: usize, m: usize) -> Dims {
        Dims { x, y, z: z.max(1), c: c.max(1), t: t.max(1), m: m.max(1) }
    }
    pub fn plane(&self) -> usize {
        self.x * self.y
    }
    pub fn planes(&self) -> usize {
        self.z * self.c * self.t * self.m
    }
    /// 면 번호 (저장 순서: M → T → Z → C)
    pub fn idx(&self, p: P) -> usize {
        ((p.m * self.t + p.t) * self.z + p.z) * self.c + p.c
    }
    pub fn at(&self, i: usize) -> P {
        let c = i % self.c;
        let r = i / self.c;
        let z = r % self.z;
        let r = r / self.z;
        P { m: r / self.t, t: r % self.t, z, c }
    }
    pub fn all(&self) -> impl Iterator<Item = P> + '_ {
        (0..self.planes()).map(move |i| self.at(i))
    }
}

/// 면 위치 (타일, 시간, Z, 채널)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct P {
    pub m: usize,
    pub t: usize,
    pub z: usize,
    pub c: usize,
}

impl P {
    pub fn new(m: usize, t: usize, z: usize, c: usize) -> P {
        P { m, t, z, c }
    }
}

/// 채널 정보 (파일에 있던 그대로. 표시 이름·색은 프로그램 화면에서 정함)
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Chan {
    /// 파일에 있던 이름 (염료 이름 등)
    pub name: String,
    /// 파일의 표시 색 (LUT)
    pub color: [u8; 3],
    /// 들뜸·방출 파장 (nm, 0 = 모름)
    pub ex: f64,
    pub em: f64,
    /// 그 밖의 단서 (필터 큐브 이름, LUT 이름 등)
    #[serde(default)]
    pub hint: String,
}

/// 타일 하나의 위치 (스테이지 좌표, µm)
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tile {
    pub fx: i64,
    pub fy: i64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tiles {
    pub list: Vec<Tile>,
    pub flip_x: bool,
    pub flip_y: bool,
    pub swap: bool,
}

/// 사진 정보
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    pub name: String,
    pub dims: Dims,
    pub dtype: DType,
    /// 실제 쓰인 비트 수 (예: 16-bit 칸에 담긴 12-bit 카메라 값). 포화 기준
    pub bits: u32,
    /// 화소 크기 µm (0 = 모름), Z 간격 µm, 시간 간격 s
    pub sx: f64,
    pub sy: f64,
    pub sz: f64,
    pub dt: f64,
    pub chans: Vec<Chan>,
    /// "widefield" | "confocal" | ""
    pub scope: String,
    pub na: f64,
    /// 대물렌즈 담금액 굴절률
    pub ri: f64,
    pub mag: f64,
    pub objective: String,
    pub system: String,
    pub tiles: Option<Tiles>,
    /// 처리 이력 (원본부터 차례로)
    pub hist: Vec<Value>,
}

impl Meta {
    pub fn new(name: &str, dims: Dims, dtype: DType) -> Meta {
        Meta {
            name: name.to_string(),
            dims,
            dtype,
            bits: (dtype.bytes() * 8) as u32,
            sx: 0.0,
            sy: 0.0,
            sz: 0.0,
            dt: 0.0,
            chans: (0..dims.c).map(|i| Chan { name: format!("Ch{}", i + 1), color: default_color(i, dims.c), ..Default::default() }).collect(),
            scope: String::new(),
            na: 0.0,
            ri: 0.0,
            mag: 0.0,
            objective: String::new(),
            system: String::new(),
            tiles: None,
            hist: Vec::new(),
        }
    }
    /// 포화 값 (이 값 이상이면 포화). 실수 형식은 없음
    pub fn sat(&self) -> Option<f32> {
        match self.dtype {
            DType::U8 => Some(255.0),
            DType::U16 => Some(((1u64 << self.bits.clamp(1, 16)) - 1) as f32),
            DType::F32 => None,
        }
    }
    /// 처리 결과의 정보: 이력 한 단계를 더함
    pub fn derive(&self, op: &str, params: &Value) -> Meta {
        let mut m = self.clone();
        m.hist.push(json!({"op": op, "p": params}));
        m
    }
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(json!({}))
    }
}

/// 채널 수에 맞는 기본 색
pub fn default_color(i: usize, n: usize) -> [u8; 3] {
    if n == 1 {
        return [255, 255, 255];
    }
    const C: [[u8; 3]; 7] = [[0, 255, 0], [255, 0, 255], [0, 255, 255], [255, 0, 0], [0, 64, 255], [255, 255, 0], [255, 128, 0]];
    if n == 3 {
        return [[255, 0, 0], [0, 255, 0], [0, 64, 255]][i];
    }
    C[i % C.len()]
}

/// LUT 이름 → 색
pub fn lut_color(name: &str) -> Option<[u8; 3]> {
    let n = name.to_ascii_lowercase();
    Some(match n.as_str() {
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 64, 255],
        "cyan" => [0, 255, 255],
        "magenta" => [255, 0, 255],
        "yellow" => [255, 255, 0],
        "gray" | "grey" | "grays" | "white" => [255, 255, 255],
        "orange" => [255, 128, 0],
        _ => return None,
    })
}
