//! Leica .lif 읽기
//! 구조: [머리글 0x70 · 0x2A · XML(UTF-16)] [메모리 블록들: 0x70 · 0x2A · 크기 · 0x2A · 블록 이름(UTF-16) · 화소]
//! XML의 Element 나무에서 Data/Image가 있는 것이 사진 하나(시리즈). 화소 위치는 차원·채널의 BytesInc로 계산함
//! (참고: liffile, Bio-Formats LIFReader — 코드는 가져오지 않고 형식만 참고)

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use roxmltree::{Document, Node};

use super::meta::{lut_color, Chan, DType, Dims, Meta, Tile, Tiles};
use super::src::{LifPlanes, Raw};
use crate::io::pread_exact;
use crate::Error;

pub struct LifImage {
    pub path: String,
    pub meta: Meta,
    pub planes: LifPlanes,
}

fn u32le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn utf16(b: &[u8]) -> String {
    let v: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&v)
}

/// 파일 머리글만 보고 .lif인지 확인
pub fn is_lif(path: &Path) -> bool {
    let Ok(f) = File::open(path) else { return false };
    let mut h = [0u8; 9];
    pread_exact(&f, &mut h, 0).is_ok() && u32le(&h) == 0x70 && h[8] == 0x2A
}

pub fn open(path: &Path) -> Result<Vec<LifImage>, Error> {
    let f = File::open(path)?;
    let flen = f.metadata()?.len();
    let mut h = [0u8; 13];
    pread_exact(&f, &mut h, 0).map_err(|_| Error::msg("Leica .lif 파일이 아님"))?;
    if u32le(&h) != 0x70 || h[8] != 0x2A {
        return Err(Error::msg("Leica .lif 파일이 아님"));
    }
    let nch = u32le(&h[9..]) as u64;
    if 13 + nch * 2 > flen {
        return Err(Error::msg(".lif 파일의 설정 정보가 잘림"));
    }
    let mut xb = vec![0u8; (nch * 2) as usize];
    pread_exact(&f, &mut xb, 13)?;
    let xml = utf16(&xb);
    drop(xb);
    let opt = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = Document::parse_with_options(&xml, opt).map_err(|e| Error::msg(format!(".lif 설정 정보(XML)를 읽을 수 없음: {}", e)))?;
    let root = doc.root_element();
    let version: u32 = root.attribute("Version").and_then(|v| v.trim().parse().ok()).unwrap_or(2);

    // 메모리 블록 위치
    let mut blocks: HashMap<String, (u64, u64)> = HashMap::new();
    let mut off = 13 + nch * 2;
    let hl: u64 = if version >= 2 { 22 } else { 18 };
    while off + hl <= flen {
        let mut b = vec![0u8; hl as usize];
        pread_exact(&f, &mut b, off)?;
        if u32le(&b) != 0x70 || b[8] != 0x2A {
            break;
        }
        let (size, i) = if version >= 2 { (u64::from_le_bytes(b[9..17].try_into().unwrap()), 17) } else { (u32le(&b[9..13]) as u64, 13) };
        if b[i] != 0x2A {
            break;
        }
        let sl = u32le(&b[i + 1..i + 5]) as u64;
        let mut nb = vec![0u8; (sl * 2) as usize];
        pread_exact(&f, &mut nb, off + hl)?;
        let data = off + hl + sl * 2;
        blocks.insert(utf16(&nb), (data, size));
        off = data + size;
    }

    let mut out = Vec::new();
    for top in root.children().filter(|n| n.has_tag_name("Element")) {
        // 맨 위 Element(파일 자체)가 사진이면 그것도 포함
        if el_image(top).is_some() {
            push_image(path, top, top.attribute("Name").unwrap_or(""), &blocks, &mut out);
        }
        walk(path, top, "", &blocks, &mut out);
    }
    if out.is_empty() {
        return Err(Error::msg(".lif 안에 열 수 있는 사진이 없음"));
    }
    Ok(out)
}

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(name))
}

fn el_image<'a>(el: Node<'a, 'a>) -> Option<Node<'a, 'a>> {
    child(el, "Data").and_then(|d| child(d, "Image"))
}

fn walk(path: &Path, el: Node, base: &str, blocks: &HashMap<String, (u64, u64)>, out: &mut Vec<LifImage>) {
    let Some(ch) = child(el, "Children") else { return };
    for c in ch.children().filter(|n| n.has_tag_name("Element")) {
        let name = c.attribute("Name").unwrap_or("");
        let p = if base.is_empty() { name.to_string() } else { format!("{}/{}", base, name) };
        if el_image(c).is_some() {
            push_image(path, c, &p, blocks, out);
        }
        walk(path, c, &p, blocks, out);
    }
}

fn fnum(n: Node, a: &str) -> f64 {
    n.attribute(a).and_then(|v| v.trim().replace(',', ".").parse::<f64>().ok()).unwrap_or(0.0)
}

fn inum(n: Node, a: &str) -> i64 {
    n.attribute(a).and_then(|v| v.trim().parse::<f64>().ok()).map(|v| v as i64).unwrap_or(0)
}

/// 단위를 µm(길이) 또는 초(시간)로
fn unit_scale(u: &str) -> f64 {
    match u.trim() {
        "m" => 1e6,
        "mm" => 1e3,
        "um" | "µm" | "\u{3bc}m" | "micron" => 1.0,
        "nm" => 1e-3,
        "s" => 1.0,
        "ms" => 1e-3,
        _ => 1e6,
    }
}

struct DimD {
    id: i64,
    n: usize,
    len: f64,
    unit: String,
    inc: u64,
}

fn push_image(path: &Path, el: Node, ipath: &str, blocks: &HashMap<String, (u64, u64)>, out: &mut Vec<LifImage>) {
    match parse_image(path, el, ipath, blocks) {
        Ok(Some(x)) => out.push(x),
        Ok(None) => {}
        Err(e) => eprintln!("lif: {} 건너뜀: {}", ipath, e.0),
    }
}

fn parse_image(path: &Path, el: Node, ipath: &str, blocks: &HashMap<String, (u64, u64)>) -> Result<Option<LifImage>, Error> {
    let img = el_image(el).unwrap();
    let mem = child(el, "Memory");
    let Some(mem) = mem else { return Ok(None) };
    let size: u64 = mem.attribute("Size").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    if size == 0 {
        return Ok(None);
    }
    let bid = mem.attribute("MemoryBlockID").unwrap_or("");
    let &(base, bsize) = blocks.get(bid).ok_or_else(|| Error::msg("화소 블록을 찾을 수 없음"))?;
    let desc = child(img, "ImageDescription").ok_or_else(|| Error::msg("ImageDescription 없음"))?;

    // 채널: BytesInc 순서
    let mut chs: Vec<Node> = child(desc, "Channels").map(|c| c.children().filter(|n| n.has_tag_name("ChannelDescription")).collect()).unwrap_or_default();
    if chs.is_empty() {
        return Err(Error::msg("채널 정보 없음"));
    }
    chs.sort_by_key(|n| inum(*n, "BytesInc"));
    let res = inum(chs[0], "Resolution").max(1) as u32;
    let dtype_code = inum(chs[0], "DataType");
    let item = if res <= 8 { 1 } else if res <= 16 { 2 } else if res <= 32 { 4 } else { 8 };
    for c in &chs {
        let r = inum(*c, "Resolution").max(1) as u32;
        let it = if r <= 8 { 1 } else if r <= 16 { 2 } else if r <= 32 { 4 } else { 8 };
        if it != item || inum(*c, "DataType") != dtype_code {
            return Err(Error::msg("채널마다 화소 형식이 다른 사진은 지원하지 않음"));
        }
    }
    let (raw, dtype) = match (item, dtype_code) {
        (1, 0) => (Raw::U8, DType::U8),
        (2, 0) => (Raw::U16, DType::U16),
        (4, 0) => (Raw::U32, DType::F32),
        (4, 1) => (Raw::F32, DType::F32),
        _ => return Err(Error::msg(format!("지원하지 않는 화소 형식 ({}바이트)", item))),
    };
    // RGB 카메라(BGR 순서)면 R·G·B 순서로
    let tags: Vec<i64> = chs.iter().map(|c| inum(*c, "ChannelTag")).collect();
    if chs.len() == 3 && tags == [3, 2, 1] {
        chs.reverse();
    }

    // 차원
    let mut dims: Vec<DimD> = Vec::new();
    if let Some(dd) = child(desc, "Dimensions") {
        for d in dd.children().filter(|n| n.has_tag_name("DimensionDescription")) {
            dims.push(DimD {
                id: inum(d, "DimID"),
                n: inum(d, "NumberOfElements").max(1) as usize,
                len: fnum(d, "Length"),
                unit: d.attribute("Unit").unwrap_or("").to_string(),
                inc: inum(d, "BytesInc").max(0) as u64,
            });
        }
    }
    let get = |id: i64| dims.iter().find(|d| d.id == id);
    let dx = get(1).ok_or_else(|| Error::msg("가로(X) 차원이 없는 사진은 지원하지 않음"))?;
    let (nx, ny) = (dx.n, get(2).map_or(1, |d| d.n));
    let nz = get(3).map_or(1, |d| d.n);
    let nm = get(10).map_or(1, |d| d.n);
    let mut t_dims: Vec<(usize, u64)> = Vec::new();
    let mut nt = 1usize;
    // 시간과 그 밖의 축(파장 스캔 등)은 T 하나로 합침
    for d in dims.iter().filter(|d| !matches!(d.id, 1 | 2 | 3 | 10)) {
        if d.n > 1 {
            if d.inc == 0 {
                return Err(Error::msg("차원 정보가 잘못됨 (BytesInc 0)"));
            }
            t_dims.push((d.n, d.inc));
            nt *= d.n;
        }
    }
    for d in &dims {
        if d.n > 1 && d.inc == 0 {
            return Err(Error::msg("차원 정보가 잘못됨 (BytesInc 0)"));
        }
    }
    let inc = [dx.inc.max(item as u64), get(2).map_or(0, |d| d.inc), get(3).map_or(0, |d| d.inc), get(10).map_or(0, |d| d.inc)];
    let chan_off: Vec<u64> = chs.iter().map(|c| inum(*c, "BytesInc").max(0) as u64).collect();
    let d = Dims::new(nx, ny, nz, chs.len(), nt, nm);
    // 블록 크기 확인 (마지막 화소까지 들어 있는지)
    let mut last = (nx as u64 - 1) * inc[0] + (ny as u64 - 1) * inc[1] + (nz as u64 - 1) * inc[2] + (nm as u64 - 1) * inc[3] + item as u64;
    for &(n, i) in &t_dims {
        last += (n as u64 - 1) * i;
    }
    last += chan_off.iter().copied().max().unwrap_or(0);
    if last > bsize {
        return Err(Error::msg("화소 블록 크기가 차원 정보와 맞지 않음"));
    }

    let name = el.attribute("Name").unwrap_or("image").to_string();
    let mut m = Meta::new(&name, d, dtype);
    m.bits = res;
    let step = |dd: Option<&DimD>| dd.map_or(0.0, |d| if d.n > 1 { (d.len / (d.n as f64 - 1.0)).abs() * unit_scale(&d.unit) } else { 0.0 });
    m.sx = step(Some(dx));
    m.sy = step(get(2));
    if m.sy == 0.0 {
        m.sy = m.sx;
    }
    m.sz = step(get(3));
    m.dt = step(get(4));

    // 채널 이름·색
    for (i, c) in chs.iter().enumerate() {
        let ch = &mut m.chans[i];
        let lut = c.attribute("LUTName").unwrap_or("").to_string();
        if let Some(col) = lut_color(&lut) {
            ch.color = col;
        }
        match inum(*c, "ChannelTag") {
            1 => {
                ch.color = [255, 0, 0];
                ch.name = "Red".into();
            }
            2 => {
                ch.color = [0, 255, 0];
                ch.name = "Green".into();
            }
            3 => {
                ch.color = [0, 64, 255];
                ch.name = "Blue".into();
            }
            _ => {}
        }
        for p in c.children().filter(|n| n.has_tag_name("ChannelProperty")) {
            let k = child(p, "Key").and_then(|n| n.text()).unwrap_or("").trim();
            let v = child(p, "Value").and_then(|n| n.text()).unwrap_or("").trim();
            if k == "DyeName" && !v.is_empty() {
                ch.name = v.trim_start_matches("Leica/").to_string();
            }
        }
        ch.hint = lut;
    }

    harvest(img, &mut m);

    // 타일 위치
    for a in img.children().filter(|n| n.has_tag_name("Attachment")) {
        if a.attribute("Name") == Some("TileScanInfo") {
            let flag = |k: &str| a.attribute(k).map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true")).unwrap_or(false);
            let list: Vec<Tile> = a
                .children()
                .filter(|n| n.has_tag_name("Tile"))
                .map(|t| Tile { fx: inum(t, "FieldX"), fy: inum(t, "FieldY"), x: fnum(t, "PosX") * 1e6, y: fnum(t, "PosY") * 1e6, z: fnum(t, "PosZ") * 1e6 })
                .collect();
            if !list.is_empty() {
                m.tiles = Some(Tiles { list, flip_x: flag("FlipX"), flip_y: flag("FlipY"), swap: flag("SwapXY") });
            }
        }
    }
    m.hist.push(serde_json::json!({"op": "open", "p": {"file": path.to_string_lossy(), "series": ipath}}));
    let planes = LifPlanes::new(path, base, d, raw, inc, t_dims, chan_off)?;
    Ok(Some(LifImage { path: ipath.to_string(), meta: m, planes }))
}

/// 하드웨어 설정에서 현미경 종류·대물렌즈·채널 파장 등을 모음 (있는 것만)
fn harvest(img: Node, m: &mut Meta) {
    let mut confocal = false;
    let mut camera = false;
    for n in img.descendants().filter(|n| n.is_element()) {
        let tag = n.tag_name().name();
        if tag == "ATLConfocalSettingDefinition" || tag == "ScannerSetting" {
            confocal = true;
        }
        if tag.contains("Camera") || tag.contains("WideField") {
            camera = true;
        }
        if m.na == 0.0 {
            let v = fnum(n, "NumericalAperture");
            if v > 0.0 {
                m.na = v;
            }
        }
        if m.ri == 0.0 {
            let v = fnum(n, "RefractionIndex");
            if v > 0.9 {
                m.ri = v;
            }
        }
        if m.mag == 0.0 {
            let v = fnum(n, "Magnification");
            if v > 0.0 {
                m.mag = v;
            }
        }
        if m.objective.is_empty() {
            if let Some(v) = n.attribute("ObjectiveName") {
                m.objective = v.trim().to_string();
            }
        }
        if m.system.is_empty() {
            for k in ["SystemTypeName", "MicroscopeModel", "SystemType"] {
                if let Some(v) = n.attribute(k) {
                    if !v.trim().is_empty() {
                        m.system = v.trim().to_string();
                        break;
                    }
                }
            }
        }
        if tag == "FilterSettingRecord" {
            // 예전 LAS AF: 값은 Variant에 있음 (없으면 Data)
            let at = n.attribute("Attribute").unwrap_or("");
            let var = n.attribute("Variant").unwrap_or("").trim();
            let data = var.parse::<f64>().ok().filter(|v| *v > 0.0).or_else(|| n.attribute("Data").and_then(|v| v.trim().parse::<f64>().ok())).unwrap_or(0.0);
            if at == "NumericalAperture" && m.na == 0.0 && data > 0.0 {
                m.na = data;
            } else if at == "RefractionIndex" && m.ri == 0.0 && data > 0.9 {
                m.ri = data;
            } else if at == "Objective" && m.objective.is_empty() && !var.is_empty() {
                m.objective = var.split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
    }
    m.scope = if camera { "widefield".into() } else if confocal { "confocal".into() } else { String::new() };
    let nc = m.chans.len();

    // 광시야(카메라): WideFieldChannelInfo가 채널 순서대로 있음
    let wf: Vec<Node> = img.descendants().filter(|n| n.has_tag_name("WideFieldChannelInfo")).collect();
    if !wf.is_empty() {
        let use_n = if wf.len() >= nc { nc } else { wf.len() };
        for (i, w) in wf.iter().take(use_n).enumerate() {
            let ch: &mut Chan = &mut m.chans[i];
            let mut hint = Vec::new();
            for a in w.attributes() {
                let k = a.name();
                let kl = k.to_ascii_lowercase();
                let v = a.value().trim();
                let num = v.replace(',', ".").parse::<f64>().unwrap_or(0.0);
                if kl.contains("excitation") && num > 200.0 && num < 1200.0 && ch.ex == 0.0 {
                    ch.ex = num;
                } else if kl.contains("emission") && num > 200.0 && num < 1200.0 && ch.em == 0.0 {
                    ch.em = num;
                } else if matches!(k, "FluoCubeName" | "UserDefName" | "ContrastingMethodName" | "LUT" | "Channel" | "ChannelName" | "IlluminationName" | "LightSource") && !v.is_empty() {
                    hint.push(v.to_string());
                }
            }
            if let Some(col) = w.attribute("LUT").and_then(lut_color) {
                ch.color = col;
            }
            if !hint.is_empty() {
                ch.hint = hint.join(" · ");
            }
        }
    }

    // 공초점: 순차 촬영 단계마다 켠 레이저 = 채널 들뜸 파장, 켠 검출기 범위 = 방출 파장
    if confocal && m.chans.iter().all(|c| c.ex == 0.0) {
        let steps: Vec<Node> = img
            .descendants()
            .filter(|n| n.has_tag_name("LDM_Block_Sequential_List"))
            .flat_map(|l| l.children().filter(|c| c.has_tag_name("ATLConfocalSettingDefinition")).collect::<Vec<_>>())
            .collect();
        let mut ex: Vec<f64> = Vec::new();
        let mut em: Vec<f64> = Vec::new();
        for s in &steps {
            // 켠 레이저 중 가장 센 것 (거의 꺼진 선은 무시)
            let lines: Vec<f64> = s
                .descendants()
                .filter(|n| n.has_tag_name("LaserLineSetting"))
                .filter(|n| fnum(*n, "IntensityDev") > 0.0 && fnum(*n, "LaserLine") > 200.0)
                .max_by(|a, b| fnum(*a, "IntensityDev").partial_cmp(&fnum(*b, "IntensityDev")).unwrap_or(std::cmp::Ordering::Equal))
                .map(|n| vec![fnum(n, "LaserLine")])
                .unwrap_or_default();
            let bands: Vec<(f64, f64)> = s
                .descendants()
                .filter(|n| n.has_tag_name("Detector") && n.attribute("IsActive").map(|v| v.trim() == "1").unwrap_or(false))
                .filter_map(|det| {
                    let ch = inum(det, "Channel");
                    s.descendants()
                        .filter(|n| n.has_tag_name("MultiBand") && inum(*n, "Channel") == ch)
                        .map(|mb| (fnum(mb, "LeftWorld"), fnum(mb, "RightWorld")))
                        .find(|&(a, b)| b > a && a > 200.0)
                })
                .collect();
            if lines.len() == 1 {
                ex.push(lines[0]);
            } else {
                ex.push(0.0);
            }
            em.push(if bands.len() == 1 { (bands[0].0 + bands[0].1) / 2.0 } else { 0.0 });
        }
        if ex.len() == nc {
            for i in 0..nc {
                m.chans[i].ex = ex[i];
                m.chans[i].em = em[i];
            }
        }
    }

    // 예전 LAS AF(SP5 등): 분광 검출기 채널마다 염료 이름(Stain)과 범위(Wavelength 왼쪽·오른쪽)
    if m.chans.iter().all(|c| c.em == 0.0) {
        let mut sp: Vec<(String, f64, f64, String)> = Vec::new();
        for n in img.descendants().filter(|n| n.has_tag_name("FilterSettingRecord") && n.attribute("ClassName") == Some("CSpectrophotometerUnit")) {
            let obj = n.attribute("ObjectName").unwrap_or("").to_string();
            let at = n.attribute("Attribute").unwrap_or("");
            let var = n.attribute("Variant").unwrap_or("").trim().to_string();
            let k = match sp.iter().position(|e| e.0 == obj) {
                Some(k) => k,
                None => {
                    sp.push((obj.clone(), 0.0, 0.0, String::new()));
                    sp.len() - 1
                }
            };
            if at == "Wavelength" {
                let v = var.parse::<f64>().unwrap_or(0.0);
                if n.attribute("Data").map(|d| d.trim() == "1").unwrap_or(false) {
                    sp[k].2 = v;
                } else {
                    sp[k].1 = v;
                }
            } else if at == "Stain" {
                sp[k].3 = var;
            }
        }
        let used: Vec<&(String, f64, f64, String)> = sp.iter().filter(|e| !e.3.is_empty()).collect();
        if used.len() == nc {
            for (i, e) in used.iter().enumerate() {
                if m.chans[i].name.starts_with("Ch") {
                    m.chans[i].name = e.3.trim_start_matches("Leica/").to_string();
                }
                if e.2 > e.1 && e.1 > 200.0 {
                    m.chans[i].em = (e.1 + e.2) / 2.0;
                }
            }
        }
    }
}
