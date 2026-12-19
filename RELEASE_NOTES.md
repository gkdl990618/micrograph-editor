## 업데이트 내용 (2026-12-20)

### 새 기능: 분석 작업 공간 (데스크톱 앱) — 1단계 Process · 2단계 Quantify
Leica LAS X 대신 쓰는 형광 사진 처리·정량 기능. 화면 위 **분석 / 그림 편집** 단추로 바꿈. 원본은 바꾸지 않고, 처리할 때마다 목록에 사본을 만들고 처리 단계를 기록함.

- **열기**: Leica `.lif`(타일 스캔 포함), OME-TIFF, ImageJ TIFF, 여러 장 TIFF, PNG, JPEG
  - 채널·Z·시간·타일, 화소 크기, Z 간격, 비트 수(12-bit 등), 대물렌즈 NA·굴절률, 광시야/공초점, 타일 스테이지 좌표를 읽음
  - `.lif`를 끌어다 놓으면 자동으로 분석 화면에서 열림
- **채널 이름**: 들뜸 파장(LED 395·438·475·511·555·575·635·730 nm)으로 DAPI·CFP·GFP·YFP·Cy3·TXR·Cy5·Cy7 이름과 색을 자동으로 붙임. 고친 이름은 같은 파장 채널에 다음에도 씀
- **보기**
  - 사진 왼쪽 세로 막대에서 채널마다 최소(아래 손잡이)·최대(위 손잡이)를 끌어 조절 (LAS X와 같은 방식). 두 손잡이 사이를 끌면 범위를 함께 옮김. 감마·자동 범위·막대 범위 맞춤
  - 데이터 목록에서 오른쪽 클릭 → 같은 형광 채널끼리 min·max를 모든 사진(또는 고른 사진)에 똑같이 맞춤
  - 채널별 켜기/끄기·색, 포화 화소 표시·비율, Z·T·타일 슬라이더, 확대/이동, 커서 위치의 µm 좌표와 채널별 값
- **처리 (Process)** — 고른 여러 사진에 한 번에 적용 가능, 처리 단계를 다른 사진에 그대로 다시 쓰기 가능. 처리마다 설명은 마우스를 올리면 보임
  - 복원: Deconvolution(이론 PSF, Richardson–Lucy, 광시야·공초점, 2D/3D, 대물 NA·굴절률은 파일 값을 씀), Clearing(초점 밖 흐림 빼기), Rolling ball(ImageJ 방식 배경 빼기)
  - 투영: Z 투영(최대·평균·최소·합), EDOF
  - 맞추기: 타일 합치기(스테이지 좌표 → 겹친 모양으로 위치 다시 맞춤 → 경계 섞기, 밝기 맞추기 선택), Drift correction, Bleach correction
  - 채널: 고르기·순서 바꾸기, 나누기, 합치기(Merge), 염료 분리(Dye separation)
  - 크기·방향: 자르기(XY·Z·T·타일·채널), 90°·임의 각도 회전, 뒤집기, 크기 바꾸기, Binning
  - 필터·형태학·계산: Gaussian, Median, Mean, Minimum, Maximum, Variance, Unsharp mask, Sobel, LoG, Open·Close·Erode·Dilate·Top-hat·Black-hat, 두 사진/상수 계산기, 화소 형식 바꾸기
- **정량 (Quantify)**
  - ROI: 사각형·타원·다각형·자유곡선·직선. 끌어 옮기기, 손잡이로 크기 바꾸기, 이름 바꾸기, 파일(.json)로 저장·불러오기, 다른 사진에 복사. 필터·복원 등 모양이 그대로인 처리의 사본에는 ROI가 따라감
  - 측정: ROI·채널마다 면적(µm²)·평균·SD·최소·최대·중앙값·합(RawIntDen)·화소 수·포화 화소 수. 포화 화소 제외 선택. 고른 사진 모두 한 번에. 사진·ROI 순 / 채널 순 정렬
  - 선 프로파일(선 굵기 선택), Stack profile(Z 또는 시간), 히스토그램
  - Colocalization: 산점도, Pearson, Manders M1·M2, Overlap coefficient, Costes 자동 임계값(또는 직접 입력), Colocalization rate(LAS X와 같은 식), 겹친·전경 면적(µm², Z 전체는 µm³)
  - 그룹 비교: 사진마다 그룹을 정하면 그룹별 평균·SD·SEM·n. 대조군과 비교하는 검정은 ANOVA + Dunnett 또는 Student's t-test 중 선택, 표기는 ** p < 0.05 · *** p < 0.005 · N.S.
  - 결과는 사진 아래 결과 창의 표·그래프로 보고, CSV 또는 Excel(.xlsx, 결과마다 시트)로 저장
- **내보내기**: OME-TIFF 저장(16·32-bit 유지, 채널 이름·색·배율·대물렌즈·처리 이력 기록, Fiji에서 열림), 보이는 그대로 그림 편집으로 보내기(화소 크기가 함께 넘어가 스케일바가 바로 맞음), 채널별로 보내기, TIFF로 저장
- **작업 파일(.mgproj)**: 분석 목록·ROI·측정표도 함께 저장. 원본은 위치만, 처리한 사본은 작업 파일 옆 `이름_data` 폴더에 OME-TIFF로 저장

### 바뀐 점
- 숨김 폴더(.으로 시작하는 폴더) 안의 파일도 열 수 있음 (macOS·Linux)

### 설치 파일
- Windows: `Micrograph-Editor_Windows_x64-setup.exe`
- macOS (Intel·Apple 실리콘 공용): `Micrograph-Editor_macOS_universal.dmg`

※ 기존 사용자는 새 설치 파일을 받아 덮어쓰기로 설치하면 됨. 작업 파일(.mgproj)은 그대로 열 수 있음.
