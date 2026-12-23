# 현미경 사진 편집기

현미경 사진을 분석하고 논문용 그림으로 만드는 프로그램입니다. 작업 공간이 두 개 있습니다.

- **그림 편집**: 기존 스케일바로 보정(nm/px)한 뒤, nm 단위로 자르고 새 스케일바를 넣어 저장합니다. 여러 장을 레이아웃으로 배치할 수 있습니다.
- **분석 (데스크톱 앱, v2.0부터)**: Leica `.lif`·OME-TIFF 등 형광 사진을 열어 처리(Deconvolution, 배경 빼기, 타일 합치기 등), 정량(ROI, Profile, Colocalization, 그룹 비교), 2D·3D 객체 분석을 하고 그림 편집으로 보냅니다.

같은 코드로 세 가지 버전을 만듭니다.

| 폴더 | 내용 |
|---|---|
| `desktop/` | Windows·macOS용 데스크톱 앱 (Tauri, Rust) |
| `docs/` | 홈페이지용 버전 ("프로그램 다운" 버튼 포함) |
| `src/` | 세 버전의 공통 원본 코드 |
| `build.py` | `src/`로 세 버전을 다시 만드는 스크립트 |
| `.github/workflows/build-desktop.yml` | 설치 파일을 자동으로 만드는 설정 |

---

## 1. 데스크톱 앱 설치 파일 만들기 (무료, 처음 한 번만)

Windows용 `.exe`와 macOS용 `.dmg`는 GitHub이 자동으로 만들어 줍니다. 내 컴퓨터에 아무것도 설치할 필요가 없어요.

1. **GitHub 가입**: https://github.com 에서 무료 계정을 만듭니다.
2. **저장소 만들기**: 오른쪽 위 `+` → `New repository`
   - Repository name: `micrograph-editor` (원하는 이름)
   - **Public** 선택 (홈페이지 방문자가 로그인 없이 설치 파일을 받으려면 공개여야 해요)
   - `Create repository`
3. **파일 올리기**: 새 저장소 화면의 `uploading an existing file` 링크를 누르고,
   압축을 푼 폴더 안의 `desktop`, `docs`, `src` 폴더와 `build.py`, `README.md`, `.gitignore`를 끌어다 놓은 뒤 `Commit changes`.
4. **자동 빌드 설정 파일 만들기** (점으로 시작하는 폴더는 끌어다 놓기로 안 올라갈 수 있어서 직접 만듭니다)
   - `Add file` → `Create new file`
   - 파일 이름 칸에 `.github/workflows/build-desktop.yml` 입력
   - 내용 칸에 압축 파일 맨 위에 있는 `자동빌드설정_build-desktop.yml` 파일을 메모장(텍스트 편집기)으로 열어 내용을 그대로 붙여넣기 → `Commit changes`
5. **빌드 확인**: 위쪽 `Actions` 탭 → "데스크톱 앱 빌드"가 실행됩니다. 15~25분 뒤 초록색 체크가 뜨면 완료.
   (자동으로 안 시작되면 왼쪽 "데스크톱 앱 빌드" → `Run workflow`)
6. **설치 파일 받기**: 저장소 오른쪽의 `Releases`에 아래 두 파일이 올라옵니다.
   - `Micrograph-Editor_Windows_x64-setup.exe`
   - `Micrograph-Editor_macOS_universal.dmg` (Intel·Apple 실리콘 Mac 공용)

이후 `desktop/` 안의 파일을 바꿔서 다시 올리면 새 버전이 자동으로 만들어지고, Releases의 "최신 버전"이 바뀝니다.

### 처음 실행할 때 보안 경고

설치 파일에 회사 인증서 서명(유료)이 없어서 처음 한 번 경고가 뜹니다.

- **Windows**: "Windows의 PC 보호" 창 → `추가 정보` → `실행`
- **macOS**: 앱을 처음 열 때 막히면 `시스템 설정` → `개인정보 보호 및 보안` → 아래쪽 `그래도 열기`
  (또는 Finder에서 앱을 Control+클릭 → `열기`)

### 데스크톱 앱에만 있는 기능

- **폴더 열기**: 폴더 안의 이미지를 한 번에 불러옵니다.
- **저장 폴더**: 내보내기 탭에서 고른 폴더에 파일을 바로 저장합니다 (ZIP 아님, 같은 이름이 있으면 `_2`를 붙임).
- **Hitachi `.txt` 메타데이터**: 이미지와 같은 이름의 `.txt`에 `PixelSize`가 있으면 자동으로 읽어서,
  스케일바 측정값과 맞는지 비교하고 스케일 값을 자동 입력합니다.
  (홈페이지 버전에서도 이미지와 `.txt`를 함께 선택하면 같은 기능이 동작합니다.)
- 인터넷 연결 없이 동작합니다.

---

## 2. 홈페이지에 올리기

`docs/` 폴더가 홈페이지 버전입니다. 제목 옆의 **프로그램 다운** 버튼에서 Windows/macOS 설치 파일을 받을 수 있고, 접속한 컴퓨터의 운영체제에 맞는 쪽이 강조됩니다.

1. **다운로드 주소 연결**: `docs/config.js`를 열어 `OWNER`를 GitHub 아이디로, `REPO`를 저장소 이름으로 바꿉니다.
   GitHub에서는 파일을 열고 연필 아이콘으로 바로 고칠 수 있어요.
2. **올리는 방법 (둘 중 하나)**
   - **GitHub Pages (무료)**: 저장소 `Settings` → `Pages` → Source: `Deploy from a branch`, Branch: `main`, 폴더: `/docs` → `Save`.
     몇 분 뒤 `https://아이디.github.io/저장소이름/` 주소로 열립니다.
   - **기존 홈페이지 서버**: `docs` 폴더 안의 파일 전체(`index.html`, `config.js`, `vendor/`)를 원하는 위치에 그대로 올립니다.
     설치 파일을 서버에 직접 올렸다면 `config.js`의 주소를 `downloads/파일이름.exe`처럼 바꾸면 됩니다.

---

## 3. 프로그램을 고칠 때

1. `src/` 안의 파일을 고칩니다 (`app.html`: 그림 편집과 공통 화면, `ana*.js`·`ana.css`: 분석, `i18n/`: 번역). 분석 엔진은 `desktop/bigimg/`(Rust)입니다.
2. `python3 build.py`를 실행하면 `docs/index.html`과 `desktop/dist/index.html`이 함께 바뀝니다.
3. 바뀐 파일을 GitHub에 다시 올리면 홈페이지와 설치 파일이 자동으로 새로 만들어집니다.
   버전은 `2.0.0` → `2.0.1`처럼 끝 번호가 자동으로 올라갑니다. 앞 번호는 `VERSION` 파일에서 바꿉니다.

## 사용한 오픈소스

- [Tauri](https://tauri.app) (MIT/Apache-2.0): 데스크톱 앱 틀
- [UTIF.js](https://github.com/photopea/UTIF.js) (MIT): TIFF 읽기
- [pako](https://github.com/nodeca/pako) (MIT/Zlib): 압축 TIFF 해제
