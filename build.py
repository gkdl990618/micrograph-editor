#!/usr/bin/env python3
"""src/app.html 하나로 세 가지 버전을 만듭니다.

- docs/index.html     : 홈페이지용 (라이브러리는 docs/vendor, 다운로드 링크는 docs/config.js)
- desktop/dist/index.html : 데스크톱 앱(Tauri)용 (오프라인 라이브러리)
- artifact.html       : Claude 아티팩트용 (CDN 라이브러리)

사용법: python3 build.py
"""
import json
import shutil
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SRC = (ROOT / "src" / "app.html").read_text(encoding="utf-8")

# 번역(src/i18n/언어.json)을 한 파일 안에 넣음. 키는 한국어 원문, 값은 번역.
I18N = {f.stem: json.loads(f.read_text(encoding="utf-8")) for f in sorted((ROOT / "src" / "i18n").glob("*.json"))}
I18N_TAG = "<script>window.I18N = " + json.dumps(I18N, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/") + ";</script>"
BUILD_DATE = datetime.now(timezone(timedelta(hours=9))).strftime("%Y-%m-%d")   # 한국 시간 기준 빌드 날짜

LOCAL_LIBS = '<script src="vendor/pako_inflate.min.js"></script>\n<script src="vendor/UTIF.js"></script>'
CDN_LIBS = ('<script src="https://cdn.jsdelivr.net/npm/pako@2.1.0/dist/pako_inflate.min.js"></script>\n'
            '<script src="https://cdn.jsdelivr.net/npm/utif@3.1.0/UTIF.js"></script>')


# Claude 아티팩트 검색용 설명 (아티팩트에만 넣음)
ART_SEARCH = ('<meta name="claude:search" content="현미경 사진(TEM·SEM 등)에 스케일바를 넣고 자르는 편집기. '
              '사진을 열면 기존 스케일바를 자동으로 찾고 숫자를 읽어 보정하고, 자르기·회전·밝기·도형·레이아웃 후 PNG·TIFF·JPEG로 저장함. '
              '왼쪽 사진 목록, 가운데 설정 탭, 오른쪽 큰 미리보기 화면으로 된 데스크톱 프로그램 형태의 화면. Micrograph scale bar editor.">')


# 분석 작업 공간(.lif 등 다차원 사진 처리)은 데스크톱 앱에만 넣음 (계산은 앱의 Rust 엔진)
ANA_JS = "\n".join((ROOT / "src" / f).read_text(encoding="utf-8") for f in ("ana.js", "anaq.js", "anaa.js", "anah.js"))   # 정량(Quantify)은 anaq.js, 분석(Analysis)은 anaa.js
ANA_CSS = (ROOT / "src" / "ana.css").read_text(encoding="utf-8")


def make(build: str, libs: str, ocr: str = "vendor/ocr/") -> str:
    # Google Fonts는 인터넷이 없으면 시스템 글꼴로 자동 대체됩니다.
    # ocr: 숫자 인식(Tesseract.js) 파일 위치. 빈 문자열이면 CDN에서 불러옵니다.
    desk = build == "desktop"
    return SRC.replace("<!--ANA_CSS-->", ANA_CSS if desk else "").replace("/*ANA_JS*/", ANA_JS if desk else "").replace("<!--LIBS-->", libs).replace("'__BUILD__'", f"'{build}'").replace("'__OCR_BASE__'", f"'{ocr}'").replace("<!--I18N-->", I18N_TAG).replace("'__BUILD_DATE__'", f"'{BUILD_DATE}'")


targets = {
    ROOT / "docs" / "index.html": make("web", '<script src="config.js"></script>\n' + LOCAL_LIBS),
    ROOT / "desktop" / "dist" / "index.html": make("desktop", LOCAL_LIBS),
    ROOT / "artifact.html": make("artifact", CDN_LIBS, "").replace("</title>", "</title>\n" + ART_SEARCH, 1),
}
for path, html in targets.items():
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(html, encoding="utf-8")
    print("wrote", path.relative_to(ROOT))

# 숫자 인식 파일은 docs/vendor/ocr 하나만 관리하고 데스크톱 앱 쪽으로 복사합니다.
src_ocr, dst_ocr = ROOT / "docs" / "vendor" / "ocr", ROOT / "desktop" / "dist" / "vendor" / "ocr"
if src_ocr.exists():
    shutil.copytree(src_ocr, dst_ocr, dirs_exist_ok=True)
    print("copied", dst_ocr.relative_to(ROOT))
