#!/usr/bin/env python3
"""src/app.html 하나로 세 가지 버전을 만듭니다.

- docs/index.html     : 홈페이지용 (라이브러리는 docs/vendor, 다운로드 링크는 docs/config.js)
- desktop/dist/index.html : 데스크톱 앱(Tauri)용 (오프라인 라이브러리)
- artifact.html       : Claude 아티팩트용 (CDN 라이브러리)

사용법: python3 build.py
"""
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SRC = (ROOT / "src" / "app.html").read_text(encoding="utf-8")

LOCAL_LIBS = '<script src="vendor/pako_inflate.min.js"></script>\n<script src="vendor/UTIF.js"></script>'
CDN_LIBS = ('<script src="https://cdn.jsdelivr.net/npm/pako@2.1.0/dist/pako_inflate.min.js"></script>\n'
            '<script src="https://cdn.jsdelivr.net/npm/utif@3.1.0/UTIF.js"></script>')


def make(build: str, libs: str) -> str:
    # Google Fonts는 인터넷이 없으면 시스템 글꼴로 자동 대체됩니다.
    return SRC.replace("<!--LIBS-->", libs).replace("'__BUILD__'", f"'{build}'")


targets = {
    ROOT / "docs" / "index.html": make("web", '<script src="config.js"></script>\n' + LOCAL_LIBS),
    ROOT / "desktop" / "dist" / "index.html": make("desktop", LOCAL_LIBS),
    ROOT / "artifact.html": make("artifact", CDN_LIBS),
}
for path, html in targets.items():
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(html, encoding="utf-8")
    print("wrote", path.relative_to(ROOT))
