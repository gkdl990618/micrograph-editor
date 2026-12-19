/* ===== 분석(Analysis) 사용 설명서: 분석 창 오른쪽 위 ? 단추 =====
   설명 문장은 화면의 설명(마우스를 올리면 보이는 글)과 같은 문장을 되도록 그대로 씀 → 번역도 같음 */
(() => {
  const C = window.__anaCore; if (!C) return;
  const {el} = C;
  // 항목: t 제목 · step 단계 번호 · p 문단 · ol 차례 · dl [이름, 설명]
  const HELP = [
    {id: 'intro', t: '분석은 무엇을 하나', p: [
      '사진에서 핵·세포·점 같은 객체를 자동으로 찾아 객체마다 개수·크기·모양·세기를 잼.',
      '1~11단계를 위에서부터 차례로 정함. 단계 이름을 누르면 그 단계의 설정이 열리고, 사진 위에 그 단계까지의 결과가 겹쳐 보임 (2단계: 처리한 채널 · 3단계: 임계값 마스크 · 4단계: Binary 결과 · 5단계: 채널 논리 결과 · 6단계부터: 찾은 객체).',
      '설정을 바꾸면 저절로 다시 계산함. 원본 사진은 바뀌지 않음.',
      '2~4단계는 채널마다 따로 정함. 단계 안 위쪽의 채널 단추로 고칠 채널을 고름.',
      '설정은 형광(들뜸 파장·채널 이름)마다 기억함. 같은 형광이 있는 다른 사진을 고르면 같은 설정이 그대로 쓰임.']},
    {id: 'quick', t: '빠른 시작 (예: 핵 수 세기)', ol: [
      '데이터 목록에서 사진을 고르고 분석 탭을 엶.',
      '3 Threshold에서 핵 채널(예: DAPI) 단추를 누르고 방법은 Otsu로 둠. 사진 위 마스크가 핵을 잘 덮는지 봄.',
      '4 Binary에서 Fill holes를 켬. 붙어 있는 핵이 하나로 잡히면 Split touching을 켬.',
      '5 채널 논리에서 채널 A를 핵 채널로 고름.',
      '7 측정 범위·테두리에서 최소 크기를 정해 작은 잡음을 뺌.',
      '10 측정표에서 ‘측정’을 누름. 아래 결과 창에 객체마다 값이 나옴.',
      '여러 사진: 목록에서 Ctrl/⌘으로 함께 고른 뒤 11단계의 ‘고른 사진 모두’ → ‘Excel 리포트’.']},
    {id: 'top', t: '맨 위 단추', dl: [
      ['2D · 3D', '2D는 한 면(또는 Z 투영)에서 분석함. 3D는 Z 면 전체를 한 덩어리로 분석함: 부피·표면적·구형도. Z 면이 하나뿐이면 3D를 고를 수 없음.'],
      ['다시 계산', '지금 단계까지 다시 계산 (설정을 바꾸면 저절로 계산됨)'],
      ['결과 겹쳐 보기', '사진 위에 마스크·객체를 겹쳐 그림'],
      ['진하기 막대', '겹쳐 그린 색의 진하기']]},
    {id: 's1', step: 1, t: '이미지 등록', dl: [
      ['면', 'Z 스택을 2D로 분석할 때 쓸 면: ‘지금 Z 면’은 화면에 보이는 면, ‘Z 최대 투영’은 모든 Z 면에서 화소마다 가장 밝은 값, ‘Z 평균 투영’은 모든 Z 면의 평균.'],
      ['채널 위치 맞추기 (정렬)', '채널 사이 어긋남을 이미지 비교(위상 상관)로 재서 기준 채널에 맞춤. 측정 값도 맞춘 채널로'],
      ['기준 채널', '다른 채널을 이 채널에 맞춤. 찾은 이동량(px)이 아래에 보임.']]},
    {id: 's2', step: 2, t: 'Pre-filter', p: ['객체를 찾기 전에 사진을 다듬는 단계. 객체를 찾는 데만 쓰고, 세기 측정은 원래 값으로 함.'], dl: [
      ['배경 빼기 (Rolling ball, px)', '공 반지름 (px). 0이면 하지 않음. 가장 큰 객체보다 크게'],
      ['부드럽게', '없음 · Gaussian · Median 중에서 고름.'],
      ['Gaussian', 'σ (px)만큼 흐리게: 잡음을 줄임'],
      ['Median', '반지름 (px) 안의 중앙값: 점 잡음에 강함'],
      ['미리 보기 (처리한 채널)', '사진 대신 Pre-filter를 거친 이 채널을 보여 줌']]},
    {id: 's3', step: 3, t: 'Threshold', p: ['신호와 배경을 나누는 값 (채널마다). 처음에는 Otsu로 보고, 약한 객체가 빠지면 Triangle이나 Li를 써 봄.'], dl: [
      ['Otsu', '밝기 분포를 두 무리로 가장 잘 나누는 값'],
      ['Triangle', '배경이 넓고 신호가 적을 때 (형광에 알맞음)'],
      ['Li', '교차 엔트로피 최소: 약한 신호도 넣는 편'],
      ['Yen', '최대 상관 기준'],
      ['IsoData', '두 무리 평균의 가운데 (Ridler–Calvard). 값을 찾지 못하는 사진도 있음 — 그때는 다른 방법을 고름.'],
      ['직접 입력', '값을 직접 넣거나 아래 Histogram을 눌러 정함'],
      ['값', '이 값보다 크면 신호 (어두운 객체면 이 값 이하)'],
      ['어두운 객체 (밝은 바탕)', '명시야처럼 배경보다 어두운 것을 객체로'],
      ['Histogram', '눌러서 임계값을 직접 정함 (방법이 ‘직접 입력’으로 바뀜). 세로축은 log. 세로선이 지금 임계값이고, 아래 숫자는 임계값과 신호 화소 비율(%).']]},
    {id: 's4', step: 4, t: 'Binary', p: ['임계값으로 나눈 마스크를 다듬는 단계. 위에서부터 차례로 적용함: Opening → Closing → Fill holes → Split touching.'], dl: [
      ['Opening (px)', '원 반지름만큼 깎았다 다시 키움: 작은 점·가는 선을 없앰'],
      ['Closing (px)', '원 반지름만큼 키웠다 다시 깎음: 작은 틈을 메움'],
      ['Fill holes', '객체 안의 구멍을 메움 (3D는 면마다)'],
      ['Split touching', '붙은 객체를 거리 지도 + watershed로 나눔 (둥근 핵에 알맞음). 길쭉하거나 모양이 고르지 않은 객체는 잘못 나뉠 수 있음.'],
      ['나누기 민감도 (px)', 'h-maxima 높이: 작을수록 더 잘게 나눔 (보통 0.5~2)']]},
    {id: 's5', step: 5, t: '채널 논리', p: ['객체로 쓸 채널 또는 두 채널의 AND·OR·빼기'], dl: [
      ['하나만', '채널 A의 객체만'],
      ['A AND B', '두 채널 모두 신호인 곳'],
      ['A OR B', '한 채널이라도 신호인 곳'],
      ['A − B', 'A에서 B가 있는 곳을 뺌'],
      ['A XOR B', '한 채널에만 신호인 곳']]},
    {id: 's6', step: 6, t: '수동 편집', p: ['자동으로 찾은 객체를 손으로 고치는 단계. 도구를 누른 뒤 사진 위에서 씀. 다시 누르면 도구가 꺼짐.'], dl: [
      ['지우기', '객체를 눌러 지움'],
      ['자르기', '끌어서 선을 그으면 그 선으로 객체를 나눔'],
      ['더하기', '끌어서 둘러싼 곳을 객체로 더함'],
      ['지우개', '끌어서 둘러싼 곳을 객체에서 뺌'],
      ['마지막 편집 취소 · 편집 모두 지우기', '편집은 사진마다 따로 저장됨. 고른 객체는 Delete로도 지움.']]},
    {id: 's7', step: 7, t: '측정 범위·테두리', dl: [
      ['측정 범위', '정량 탭에서 그린 ROI 안에서만 분석 (임계값도 ROI 안 화소로 계산)'],
      ['테두리에 닿은 객체 빼기', '사진 가장자리나 측정 범위 경계에 닿아 잘린 객체를 뺌'],
      ['맨 위·아래 Z 면에 닿은 것도 빼기', '3D에서 Z 방향으로 잘린 객체도 뺌.'],
      ['최소 크기', '이보다 작은 객체는 뺌'],
      ['최대 크기', '0이면 제한 없음'],
      ['연결', '8방향(3D는 26방향): 대각선으로 닿아도 한 객체. 4방향(3D는 6방향): 변(면)으로 닿아야 한 객체.']]},
    {id: 's8', step: 8, t: 'Reference', p: ['예: 세포(부모) 안의 점(자식). 자식마다 부모 번호, 부모마다 자식 수', '자식 객체는 5단계에서 고른 채널, 부모 객체는 여기서 고른 채널에서 찾음. 예: 5단계 채널 A = GFP 점, 부모 채널 A = DAPI 핵.'], dl: [
      ['부모 채널 A · 논리 · 부모 채널 B', '부모 객체를 찾을 채널 (두 채널의 AND·OR·빼기도 됨)'],
      ['부모 최소 크기', '이보다 작은 부모 객체는 뺌'],
      ['부모 밖 객체 빼기', '어느 부모와도 겹치지 않는 자식 객체를 뺌'],
      ['참고', '부모 채널의 Pre-filter·Threshold·Binary는 2~4단계에서 그 채널을 골라 정함. 자식은 가장 많이 겹친 부모에 속함.']]},
    {id: 's9', step: 9, t: '분류', p: ['크기·원형도·세기 규칙으로 객체 나누기'], dl: [
      ['+ 분류 더하기', '분류를 하나 만듦. 이름과 색을 바꿀 수 있고, 사진 위 객체가 이 색으로 보임.'],
      ['+ 규칙', '항목(면적·원형도·채널별 평균 등)과 최소~최대를 정함. 한 분류의 규칙은 모두 맞아야 함.'],
      ['순서', '위에서부터 규칙을 모두 맞는 첫 분류에 넣음. 맞는 분류가 없으면 ‘미분류’(회색). 빈 칸은 제한 없음.']]},
    {id: 's10', step: 10, t: '측정표', dl: [
      ['세기를 잴 채널', '객체마다 평균·SD·최소·최대·합을 잴 채널'],
      ['측정', '이 사진의 객체마다 모양·세기 측정 (원래 값으로, Pre-filter 전)'],
      ['참고', '세기는 Pre-filter 전 원래 값(정렬했으면 맞춘 채널)으로 잼. 결과는 아래 결과 창에.']]},
    {id: 's11', step: 11, t: '설정 저장·리포트', dl: [
      ['고른 사진 모두', '목록에서 Ctrl/⌘으로 함께 고른 사진마다 같은 설정으로 분석 (채널은 같은 형광끼리 맞춤)'],
      ['Excel 리포트', '모든 분석 결과를 Excel 리포트(.xlsx)로 저장: 사진별 요약 · 객체 · 부모 객체 · 분류 · 설정'],
      ['설정 저장 · 설정 불러오기', '분석 설정을 파일(.json)로 저장 (다른 실험에도 그대로 씀)'],
      ['객체 → ROI', '찾은 객체의 윤곽을 이 사진의 ROI로 만듦 (정량 탭에서 측정·Colocalization)'],
      ['객체 사진 사본', '객체 번호 사진(16-bit)을 목록에 사본으로 추가 (OME-TIFF로 저장 가능)'],
      ['마스크 사본', '객체 마스크(0/255, 8-bit)를 목록에 사본으로 추가']]},
    {id: 'dock', t: '결과 창', p: ['사진 아래 결과 창. 열 이름을 누르면 정렬하고, 줄을 누르면 사진에서 그 객체로 이동함. CSV는 보이는 표, Excel은 모든 결과를 저장함.'], dl: [
      ['객체', '10단계 ‘측정’을 누르거나 9단계 이후로 가면 객체마다 값이 여기에 나옴'],
      ['요약', '객체 수 · 총 면적 · 평균 면적 · SD · 중앙값 · 면적 비율 · 밀도 · 채널별 객체 평균 세기 · 분류별 수'],
      ['면적 비율 (%)', '객체 합 ÷ 측정 범위(사진 전체 또는 ROI) × 100'],
      ['부모 객체', '8단계에서 부모 객체를 켜고 측정하면 부모마다 자식 수가 나옴'],
      ['사진별 요약', '11단계 ‘고른 사진 모두’로 여러 사진을 분석하면 사진마다 요약이 나옴']]},
    {id: 'meas', t: '측정 항목', p: ['단위는 µm(화소 크기를 모르면 px). 세기 값은 원래 화소 값.'], dl: [
      ['면적 · 둘레', '객체의 화소 면적과 바깥 둘레 길이'],
      ['원형도', '4π·면적 ÷ 둘레² (1 = 원, 1을 넘으면 1로)'],
      ['Solidity', '면적 ÷ 볼록 껍질 면적 (오목할수록 작음)'],
      ['Roundness', '4·면적 ÷ (π·장축²)'],
      ['종횡비', '장축 ÷ 단축'],
      ['장축 · 단축', '같은 2차 모멘트 타원의 장축 (scikit-image와 같음)'],
      ['각도', '장축이 가로축과 이루는 각 (반시계, 0–180°)'],
      ['이심률', '0 = 원, 1에 가까울수록 길쭉함'],
      ['Feret 최대', '가장 긴 지름 (볼록 껍질)'],
      ['Feret 최소', '가장 좁은 폭'],
      ['등가 지름', '같은 면적 원의 지름'],
      ['X · Y', '무게중심'],
      ['평균 · SD · 최소 · 최대 · 합', '채널마다 객체 안 화소 값. 합은 세기 합 (RawIntDen)'],
      ['부피 (3D)', '객체의 복셀 부피'],
      ['표면적 (3D)', 'Marching cubes (scikit-image와 같은 방식). 화소 계단 때문에 실제 곡면보다 크게 나오는 편'],
      ['구형도 (3D)', 'π^(1/3)·(6V)^(2/3) ÷ 표면적 (1 = 구). 표면적이 크게 잡혀 작게 나오는 편 — 같은 조건끼리 비교'],
      ['등가 지름 (3D)', '같은 부피 구의 지름'],
      ['Z 두께', '객체가 걸친 Z 면 수']]},
    {id: 'tips', t: '알아 둘 점', ol: [
      '세기를 비교할 사진은 같은 노출·같은 설정으로 찍고, 같은 분석 설정(설정 파일)으로 분석함.',
      '포화된 화소가 많으면 세기 값이 잘림. 촬영할 때 포화를 피함 (표시 설정의 ‘포화 표시’로 확인).',
      '아주 큰 사진에서 Split touching은 메모리를 많이 씀. 측정 범위를 ROI로 줄이면 빠름.',
      '분석 결과(객체 윤곽)는 내보내기 탭에서 그림에 넣을 수 있음.']},
  ];

  const M = el('div', 'modal hide'); M.id = 'sgHelp'; M.setAttribute('role', 'dialog'); M.setAttribute('aria-modal', 'true'); M.setAttribute('aria-labelledby', 'sgHelpT');
  const box = el('div', 'mbox sghelp'), hd = el('div', 'mhead'), h3 = el('h3', '', '분석 사용 설명서'); h3.id = 'sgHelpT';
  const x = el('button', '', '✕'); x.setAttribute('aria-label', '닫기'); hd.append(h3, x);
  const toc = el('div', 'sgtoc'), body = el('div', 'sghbody');
  for (const s of HELP) {
    const b = el('button', '', s.step ? s.step + '. ' : ''); const t = el('span', '', s.t); b.append(t); b.onclick = () => go(s.id); toc.append(b);
    const sec = el('section'); sec.id = 'sgh-' + s.id; const h = el('h4'); if (s.step) h.append(el('b', '', String(s.step))); h.append(el('span', '', s.t)); sec.append(h);
    for (const p of s.p || []) sec.append(el('p', '', p));
    if (s.ol) { const ol = el('ol'); for (const li of s.ol) ol.append(el('li', '', li)); sec.append(ol); }
    if (s.dl) { const dl = el('dl'); for (const [k, v] of s.dl) dl.append(el('dt', '', k), el('dd', '', v)); sec.append(dl); }
    body.append(sec);
  }
  box.append(hd, toc, body); M.append(box); document.body.append(M);
  function go(id) { const s = body.querySelector('#sgh-' + id); if (!s) return; body.querySelectorAll('section').forEach(q => q.classList.toggle('on', q === s)); body.scrollTop = s.offsetTop - body.offsetTop - 4; }
  let back = null;
  function open() { back = document.activeElement; M.classList.remove('hide'); const st = window.__seg && window.__seg.ST && window.__seg.ST.step; if (st) go('s' + st); else body.scrollTop = 0; x.focus(); }
  function close() { M.classList.add('hide'); body.querySelectorAll('section.on').forEach(q => q.classList.remove('on')); if (back && back.focus) back.focus(); }
  x.onclick = close; M.addEventListener('click', e => { if (e.target === M) close(); });
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && !M.classList.contains('hide')) { e.preventDefault(); e.stopImmediatePropagation(); close(); } }, true);
  const btn = C.sec.querySelector('#sgHelpBtn'); if (btn) btn.onclick = open;
  window.__sgHelp = {open, close, go, HELP};
})();
