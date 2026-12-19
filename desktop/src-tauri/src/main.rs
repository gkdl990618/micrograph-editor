// Windows에서 실행할 때 뒤에 검은 콘솔 창이 뜨지 않게 합니다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! 현미경 사진 편집기 데스크톱 앱
//! 화면·편집은 HTML(프로그램 하나)이 하고, 큰 사진의 화소 처리만 여기(bigimg)에서 함

use std::sync::Arc;

use bigimg::render::Geom;
use bigimg::Engine;
use serde_json::{json, Value};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Emitter, Manager, State};

struct Big(Arc<Engine>);
/// 분석(다차원 사진 처리) 엔진
struct AnaS(Arc<bigimg::ana::Ana>);

fn e2s(e: bigimg::Error) -> String {
    e.0
}

/// 무거운 일은 화면이 멈추지 않게 따로 실행
async fn run<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// 진행률 알림 (1% 단위로만 보냄)
fn progress(app: AppHandle, job: u32) -> impl Fn(f64) + Sync {
    let last = std::sync::atomic::AtomicU32::new(u32::MAX);
    move |p: f64| {
        let pc = (p * 100.0).floor() as u32;
        if last.swap(pc, std::sync::atomic::Ordering::Relaxed) != pc {
            let _ = app.emit("big-progress", json!({"job": job, "p": p}));
        }
    }
}

/// 머리글만 읽어 크기·형식 확인 (자동 전환 판단)
#[tauri::command]
async fn big_inspect(st: State<'_, Big>, path: String) -> Result<Value, String> {
    let e = st.0.clone();
    run(move || e.inspect(std::path::Path::new(&path)).map_err(e2s)).await
}

#[tauri::command]
async fn big_open(st: State<'_, Big>, path: String) -> Result<Value, String> {
    let e = st.0.clone();
    run(move || e.open(std::path::Path::new(&path)).map_err(e2s)).await
}

/// 빠른 읽기 캐시 만들기 (처음 한 번)
#[tauri::command]
async fn big_prepare(app: AppHandle, st: State<'_, Big>, id: u32, job: u32) -> Result<Value, String> {
    let e = st.0.clone();
    run(move || e.prepare(id, job, &progress(app, job)).map_err(e2s)).await
}

#[tauri::command]
async fn big_overview(st: State<'_, Big>, id: u32, max: usize, gray: bool) -> Result<Response, String> {
    let e = st.0.clone();
    run(move || e.overview(id, max, gray).map(Response::new).map_err(e2s)).await
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn big_region(st: State<'_, Big>, id: u32, x: f64, y: f64, w: f64, h: f64, ow: usize, oh: usize, gray: bool) -> Result<Response, String> {
    let e = st.0.clone();
    run(move || e.region(id, x, y, w, h, ow, oh, gray).map(Response::new).map_err(e2s)).await
}

#[tauri::command]
async fn big_render(st: State<'_, Big>, id: u32, geom: Geom, rs: f64, rect: Option<[usize; 4]>) -> Result<Response, String> {
    let e = st.0.clone();
    run(move || e.render_out(id, &geom, rs, rect).map(Response::new).map_err(e2s)).await
}

/// 저장: 몸통 = [JSON 길이] + JSON + 스케일바·글씨·도형 조각(RGBA). 머리: x-id, x-job
#[tauri::command]
async fn big_export(app: AppHandle, st: State<'_, Big>, request: Request<'_>) -> Result<Value, String> {
    let body = match request.body() {
        InvokeBody::Raw(b) => b.clone(),
        _ => return Err("저장 요청 형식이 잘못됨".into()),
    };
    let hv = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let (id, job) = (hv("x-id"), hv("x-job"));
    let e = st.0.clone();
    run(move || e.export(id, job, &body, &progress(app, job)).map_err(e2s)).await
}

#[tauri::command]
fn big_cancel(st: State<'_, Big>, job: u32) {
    st.0.cancel(job);
}

#[tauri::command]
fn big_close(st: State<'_, Big>, id: u32) {
    st.0.close(id);
}

#[tauri::command]
fn big_cache_info(st: State<'_, Big>) -> Value {
    st.0.cache_info()
}

#[tauri::command]
async fn big_cache_clear(st: State<'_, Big>) -> Result<Value, String> {
    let e = st.0.clone();
    run(move || Ok(e.cache_clear())).await
}

/// 분석 기능 (JSON 결과): 명령 이름 + 인자. 처리 진행률은 "ana-progress" 이벤트로 보냄
#[tauri::command]
async fn ana_json(app: AppHandle, st: State<'_, AnaS>, cmd: String, args: Value) -> Result<Value, String> {
    let e = st.0.clone();
    let job = args.get("job").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    run(move || {
        let last = std::sync::atomic::AtomicU32::new(u32::MAX);
        let prog = move |p: f64| {
            let pc = (p * 1000.0).floor() as u32;
            if last.swap(pc, std::sync::atomic::Ordering::Relaxed) != pc {
                let _ = app.emit("ana-progress", json!({"job": job, "p": p}));
            }
        };
        match e.call(&cmd, &args, &prog) {
            Ok(bigimg::ana::Out::Json(v)) => Ok(v),
            Ok(bigimg::ana::Out::Bin(_)) => Err("이 명령은 ana_bin으로 불러야 함".into()),
            Err(err) => Err(err.0),
        }
    })
    .await
}

/// 분석 기능 (이진 결과: 화면 그림, 면 값)
#[tauri::command]
async fn ana_bin(st: State<'_, AnaS>, cmd: String, args: Value) -> Result<Response, String> {
    let e = st.0.clone();
    run(move || match e.call(&cmd, &args, &|_p| {}) {
        Ok(bigimg::ana::Out::Bin(b)) => Ok(Response::new(b)),
        Ok(bigimg::ana::Out::Json(v)) => Ok(Response::new(serde_json::to_vec(&v).unwrap_or_default())),
        Err(err) => Err(err.0),
    })
    .await
}

#[tauri::command]
fn ana_cancel(st: State<'_, AnaS>, job: u32) {
    st.0.cancel(job);
}

fn main() {
    tauri::Builder::default()
        // 파일 선택 창(이미지·폴더 열기, 저장 폴더 선택)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // 이미지·메타데이터(.txt) 읽기와 결과 파일 저장
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            // 대용량 사진 빠른 읽기 캐시 위치: 사용자 캐시 폴더 (Windows: AppData\Local, Mac: Library/Caches)
            let root = app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir().join("micrograph-editor")).join("large-cache");
            app.manage(Big(Arc::new(Engine::new(root))));
            // 분석 처리 결과(사본) 임시 파일: 같은 캐시 폴더 아래 analysis (끝난 실행이 남긴 것은 다음 실행 때 지움)
            let aroot = app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir().join("micrograph-editor"));
            app.manage(AnaS(Arc::new(bigimg::ana::Ana::new(aroot))));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            big_inspect,
            big_open,
            big_prepare,
            big_overview,
            big_region,
            big_render,
            big_export,
            big_cancel,
            big_close,
            big_cache_info,
            big_cache_clear,
            ana_json,
            ana_bin,
            ana_cancel
        ])
        .run(tauri::generate_context!())
        .expect("현미경 사진 편집기를 실행하지 못했습니다");
}
