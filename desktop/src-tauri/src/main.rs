// Windows에서 실행할 때 뒤에 검은 콘솔 창이 뜨지 않게 합니다.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        // 파일 선택 창(이미지·폴더 열기, 저장 폴더 선택)
        .plugin(tauri_plugin_dialog::init())
        // 이미지·메타데이터(.txt) 읽기와 결과 파일 저장
        .plugin(tauri_plugin_fs::init())
        .run(tauri::generate_context!())
        .expect("현미경 사진 편집기를 실행하지 못했습니다");
}
