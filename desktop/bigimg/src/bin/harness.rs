//! 점검용 서버 (배포용 아님): 데스크톱 앱과 같은 대용량 처리 기능을 HTTP로 열어 둠
//! - 브라우저 점검: 앱 화면(HTML)을 이 서버에서 열고, 앱이 부르는 기능을 /api/… 로 대신 처리
//! - 파이썬 점검: 결과를 받아 원본 화소와 비교
//! 실행: cargo run --release --features harness --bin harness -- <포트> <화면 폴더> <캐시 폴더>


use std::path::{Path, PathBuf};
use std::sync::Arc;

use bigimg::Engine;
use serde_json::{json, Value};
use tiny_http::{Header, Method, Response, Server};

fn ct(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript",
        "css" => "text/css",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let port: u16 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(8790);
    let www = PathBuf::from(args.get(2).cloned().unwrap_or_else(|| ".".into()));
    let cache = PathBuf::from(args.get(3).cloned().unwrap_or_else(|| "/tmp/bigimg-cache".into()));
    let eng = Arc::new(Engine::new(cache.clone()));
    let ana = Arc::new(bigimg::ana::Ana::new(cache));
    let server = Server::http(("127.0.0.1", port)).expect("포트를 열 수 없음");
    eprintln!("harness http://127.0.0.1:{}/", port);
    // 요청마다 따로 처리 (저장 중에도 화면 요청을 받을 수 있게)
    for mut req in server.incoming_requests() {
        let eng = eng.clone();
        let ana = ana.clone();
        let www = www.clone();
        std::thread::spawn(move || {
            let url = req.url().to_string();
            let (path, query) = url.split_once('?').unwrap_or((&url, ""));
            let path = path.to_string();
            let mut body = Vec::new();
            let _ = req.as_reader().read_to_end(&mut body);
            let q: Value = if !query.is_empty() {
                let mut m = serde_json::Map::new();
                for kv in query.split('&') {
                    if let Some((k, v)) = kv.split_once('=') {
                        m.insert(k.to_string(), json!(urldecode(v)));
                    }
                }
                Value::Object(m)
            } else {
                json!({})
            };
            let res = if let Some(cmd) = path.strip_prefix("/api/ana/") {
                let a: Value = serde_json::from_slice(&body).unwrap_or(json!({}));
                match ana.call(cmd, &a, &|_p| {}) {
                    Ok(bigimg::ana::Out::Json(v)) => js(v),
                    Ok(bigimg::ana::Out::Bin(b)) => bin(b),
                    Err(e) => Err((500, e.0)),
                }
            } else if let Some(cmd) = path.strip_prefix("/api/") {
                handle(&eng, cmd, &body, &q)
            } else if req.method() == &Method::Get {
                let p = if path == "/" { "/index.html".to_string() } else { path.clone() };
                let fp = www.join(urldecode(p.trim_start_matches('/')));
                match std::fs::read(&fp) {
                    Ok(b) => Ok((b, ct(&p))),
                    Err(_) => Err((404, "없음".to_string())),
                }
            } else {
                Err((404, "없음".into()))
            };
            let resp = match res {
                Ok((b, t)) => Response::from_data(b).with_header(Header::from_bytes(&b"Content-Type"[..], t.as_bytes()).unwrap()),
                Err((code, msg)) => Response::from_data(msg.into_bytes()).with_status_code(code),
            };
            let _ = req.respond(resp);
        });
    }
}

fn urldecode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

type R = Result<(Vec<u8>, &'static str), (u16, String)>;

fn js(v: Value) -> R {
    Ok((serde_json::to_vec(&v).unwrap(), "application/json"))
}

fn bin(b: Vec<u8>) -> R {
    Ok((b, "application/octet-stream"))
}

fn err(e: impl std::fmt::Display) -> (u16, String) {
    (500, e.to_string())
}

fn handle(eng: &Engine, cmd: &str, body: &[u8], q: &Value) -> R {
    // 일반 명령은 JSON 몸통, export는 이진 몸통(+ 주소의 id·job)
    let a: Value = if cmd == "export" || cmd == "fs_write" { q.clone() } else { serde_json::from_slice(body).unwrap_or(json!({})) };
    let s = |k: &str| a.get(k).and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| Some(v.to_string()))).unwrap_or_default();
    let n = |k: &str| a.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0);
    match cmd {
        "inspect" => eng.inspect(Path::new(&s("path"))).map_err(err).and_then(js),
        "open" => eng.open(Path::new(&s("path"))).map_err(err).and_then(js),
        "prepare" => eng.prepare(n("id") as u32, n("job") as u32, &|_p| {}).map_err(err).and_then(js),
        "overview" => eng.overview(n("id") as u32, n("max") as usize, a.get("gray").and_then(|v| v.as_bool()).unwrap_or(false)).map_err(err).and_then(bin),
        "region" => eng
            .region(n("id") as u32, n("x"), n("y"), n("w"), n("h"), n("ow") as usize, n("oh") as usize, a.get("gray").and_then(|v| v.as_bool()).unwrap_or(false))
            .map_err(err)
            .and_then(bin),
        "render" => {
            let g: bigimg::render::Geom = serde_json::from_value(a.get("geom").cloned().unwrap_or(json!({}))).map_err(err)?;
            let rect: Option<[usize; 4]> = a.get("rect").and_then(|v| serde_json::from_value(v.clone()).ok());
            eng.render_out(n("id") as u32, &g, n("rs"), rect).map_err(err).and_then(bin)
        }
        "export" => eng.export(n("id") as u32, n("job") as u32, body, &|_p| {}).map_err(err).and_then(js),
        "cancel" => {
            eng.cancel(n("job") as u32);
            js(json!({}))
        }
        "close" => {
            eng.close(n("id") as u32);
            js(json!({}))
        }
        "cache_info" => js(eng.cache_info()),
        "cache_clear" => js(eng.cache_clear()),
        // 앱 점검용 파일 기능 (Tauri fs 플러그인 대신)
        "fs_read" => std::fs::read(s("path")).map_err(err).and_then(bin),
        "fs_read_text" => std::fs::read_to_string(s("path")).map_err(err).and_then(|t| js(json!(t))),
        "fs_exists" => js(json!(Path::new(&s("path")).exists())),
        "fs_stat" => std::fs::metadata(s("path")).map_err(err).and_then(|m| js(json!({"size": m.len(), "isFile": m.is_file(), "isDirectory": m.is_dir(), "isSymlink": false}))),
        "fs_read_dir" => std::fs::read_dir(s("path")).map_err(err).and_then(|rd| {
            let v: Vec<_> = rd
                .filter_map(|e| e.ok())
                .map(|e| {
                    let t = e.file_type().ok();
                    json!({"name": e.file_name().to_string_lossy(), "isFile": t.map_or(false, |t| t.is_file()), "isDirectory": t.map_or(false, |t| t.is_dir()), "isSymlink": t.map_or(false, |t| t.is_symlink())})
                })
                .collect();
            js(json!(v))
        }),
        "fs_write" => std::fs::write(s("path"), body).map_err(err).and_then(|_| js(json!({}))),
        _ => Err((404, format!("알 수 없는 명령: {}", cmd))),
    }
}
