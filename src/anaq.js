/* ===== 정량(Quantify): ROI · 측정 · 선 프로파일 · Stack profile · 히스토그램 · Colocalization · 그룹 비교 · CSV/Excel =====
   계산은 앱의 Rust 엔진(measure·profile·zprofile·hist·coloc·groupstat). 이 파일은 화면(ROI 그리기·표·그래프·저장) */
(() => {
  const C = window.__anaCore; if (!C) return;
  const {AN, aj, el, tip, mkSel, ctxMenu, nf, nv, errMsg, node, curN} = C;
  const $q = s => C.sec.querySelector(s);
  const PAL = ['#ffd400', '#00e5ff', '#ff4fd8', '#7cff4f', '#ff8a00', '#5b8cff', '#ff5757', '#c7ff3d'];
  const TYPE = {rect: '사각형', ellipse: '타원', poly: '다각형', free: '자유곡선', line: '직선', all: '사진 전체'};
  const MARK = p => p == null || !isFinite(p) ? '-' : p < 0.005 ? '***' : p < 0.05 ? '**' : 'N.S.';
  const pfmt = p => p == null || !isFinite(p) ? '-' : p < 1e-4 ? p.toExponential(2) : (+p.toPrecision(3)).toString();
  const Q = {tool: 'sel', selRoi: null, drawing: null, drag: null, uid: 1, meas: [], coloc: [], prof: null, zprof: null, hist: null, scat: null, group: null, dt: 'meas', sort: 'roi', sortCol: null, sortDir: 1, open: true, h: 300, hover: null};
  try { Q.h = Math.max(160, Math.min(900, +localStorage.getItem('ana.dockh') || 300)); Q.open = localStorage.getItem('ana.dockopen') !== '0'; } catch (e) {}

  /* ---------- 화면 ---------- */
  const ICO = {
    sel: '<svg viewBox="0 0 24 24"><path d="M5 3l14 8-6.5 1.5L16 20l-2.6 1.2-3.4-7.4L5 18z"/></svg>',
    rect: '<svg viewBox="0 0 24 24"><rect x="4" y="6" width="16" height="12" rx="1"/></svg>',
    ellipse: '<svg viewBox="0 0 24 24"><ellipse cx="12" cy="12" rx="8.5" ry="6.5"/></svg>',
    poly: '<svg viewBox="0 0 24 24"><path d="M5 17l3-11 7 2 4 8-8 4z"/></svg>',
    free: '<svg viewBox="0 0 24 24"><path d="M4 15c2-6 5-9 8-7s1 6 4 6 3-5 4-7"/></svg>',
    line: '<svg viewBox="0 0 24 24"><path d="M4 19L20 5"/><circle cx="4" cy="19" r="1.8"/></svg>',
  };
  const TOOLTIP = {sel: '선택·이동: ROI를 눌러 고르고 끌어 옮김. 고른 ROI의 손잡이로 크기를 바꿈. 빈 곳을 끌면 사진을 옮김. Delete: 지우기', rect: '사각형 (Shift: 정사각형)', ellipse: '타원 (Shift: 원)', poly: '다각형: 눌러서 꼭짓점 추가, 첫 점을 누르거나 더블클릭·Enter로 닫기, Backspace: 마지막 점 빼기, Esc: 취소', free: '자유곡선: 누른 채로 그림', line: '직선: 선 프로파일용 (Shift: 0°·45°·90°)'};
  const pane = $q('#aQuant');
  pane.innerHTML = `
    <div class="qsec"><h4>ROI</h4>
      <div class="qtools" id="qTools" role="toolbar" aria-label="ROI 도구"></div>
      <div class="qrois" id="qRois"></div>
      <div class="btns"><button id="qCopy" data-tip="이 사진의 ROI를 목록에서 함께 고른 사진에 똑같이 넣음 (고른 사진에 있던 ROI는 바뀜)">고른 사진에 복사</button><button id="qSaveR" data-tip="이 사진의 ROI를 파일(.json)로 저장">저장</button><button id="qLoadR" data-tip="ROI 파일(.json)을 이 사진에 불러옴">불러오기</button><button id="qClearR" data-tip="이 사진의 ROI를 모두 지움">모두 지우기</button></div>
    </div>
    <div class="qsec"><h4>측정</h4>
      <label class="chk" data-tip="포화 화소(형식의 최댓값, 예: 12-bit 4095)를 측정에서 뺌. 뺀 화소 수는 표에 남음"><input type="checkbox" id="qExcl"> 포화 화소 제외</label>
      <div class="btns"><button class="go" id="qMeas" data-tip="ROI마다·채널마다 면적·평균·SD·최소·최대·중앙값·합을 구함. ROI가 없으면 사진 전체. 지금 보이는 Z·T·타일 면">측정</button><button id="qMeasAll" data-tip="목록에서 고른 사진마다 그 사진의 ROI로 측정 (ROI가 없는 사진은 사진 전체)">고른 사진 모두</button></div>
    </div>
    <div class="qsec"><h4>프로파일 · 히스토그램</h4>
      <div class="row"><label data-tip="직선 ROI의 굵기: 수직 방향으로 이만큼 평균">선 굵기 (px)</label><input type="number" id="qWidth" min="1" max="200" step="1" value="1"></div>
      <div class="row" id="qAxisRow"><label>Stack 축</label><select id="qAxis"><option value="z">Z</option><option value="t">시간</option></select></div>
      <div class="row"><label data-tip="히스토그램 구간 수 (정수 형식은 정수 폭으로 맞춤)">구간 수</label><input type="number" id="qBins" min="2" max="4096" step="1" value="256"></div>
      <div class="btns"><button id="qProf" data-tip="고른 직선 ROI(없으면 첫 직선 ROI)를 따라 채널마다 값">선 프로파일</button><button id="qZprof" data-tip="고른 ROI(없으면 사진 전체)의 평균을 Z 또는 시간을 따라">Stack profile</button><button id="qHist" data-tip="고른 ROI(없으면 사진 전체)의 채널별 히스토그램">히스토그램</button></div>
    </div>
    <div class="qsec"><h4>Colocalization</h4>
      <div class="row"><label>채널 A</label><select id="qCa" data-noi18n></select></div>
      <div class="row"><label>채널 B</label><select id="qCb" data-noi18n></select></div>
      <div class="row"><label data-tip="Manders M1·M2와 Colocalization rate에 쓰는 임계값">임계값</label><div id="qThrBox"></div></div>
      <div class="row hide" id="qThrMan"><label>A · B 값</label><div class="pair"><input type="number" id="qTa" step="any" placeholder="A" data-tip="채널 A 임계값: 이 값보다 크면 신호"><input type="number" id="qTb" step="any" placeholder="B" data-tip="채널 B 임계값: 이 값보다 크면 신호"></div></div>
      <div class="row" id="qRangeRow"><label>범위</label><div id="qRangeBox"></div></div>
      <label class="chk" data-tip="두 채널 중 하나라도 포화된 화소는 빼고 계산 (권장)"><input type="checkbox" id="qCExcl" checked> 포화 화소 제외</label>
      <div class="btns"><button class="go" id="qColoc" data-tip="ROI마다(없으면 사진 전체) Pearson·Manders M1/M2·Overlap coefficient·Colocalization rate·면적을 구하고 산점도를 그림">계산</button><button id="qColocAll" data-tip="목록에서 고른 사진마다 계산 (채널은 같은 형광끼리 맞춤)">고른 사진 모두</button></div>
    </div>
    <div class="qsec"><h4>그룹 비교</h4>
      <div class="row"><label>자료</label><div id="qGsrcBox"></div></div>
      <div class="row"><label>값</label><div id="qGmetBox"></div></div>
      <div class="row" id="qGchRow"><label>채널</label><select id="qGch" data-noi18n></select></div>
      <div class="row"><label data-tip="특정 이름의 ROI만 쓸 때 (예: 배경 ROI 빼기)">ROI</label><select id="qGroi" data-noi18n></select></div>
      <div class="row"><label>n 단위</label><div id="qGunitBox"></div></div>
      <div class="row"><label>검정</label><div id="qGtestBox"></div></div>
      <div class="row"><label data-tip="다른 그룹을 모두 이 그룹과 비교함 (기본: 목록에서 먼저 나오는 그룹)">대조군</label><select id="qGctl" data-noi18n></select></div>
      <div class="btns"><button class="go" id="qGroup">그룹 비교</button></div>
      <p class="note">그룹은 왼쪽 정보 칸의 ‘그룹’에서 정함. 표기: ** p &lt; 0.05 · *** p &lt; 0.005 · N.S. 유의하지 않음</p>
    </div>`;
  const tools = $q('#qTools');
  for (const k of ['sel', 'rect', 'ellipse', 'poly', 'free', 'line']) { const b = el('button', 'qt-' + k); b.dataset.tool = k; b.innerHTML = ICO[k]; b.setAttribute('aria-label', TYPE[k] || '선택·이동'); tip(b, TOOLTIP[k]); b.onclick = () => setTool(k); tools.append(b); }
  const thrSel = mkSel([['costes', 'Costes 자동', 'Costes et al. (2004)처럼 두 채널 임계값을 자동으로 정함 (Fiji Coloc 2와 같은 방식): 임계값보다 낮은 화소끼리의 상관이 0이 되는 곳'], ['manual', '직접 입력', '채널마다 임계값을 직접 넣음'], ['none', '없음', '임계값 0: 값이 0보다 크면 신호로 봄']], 'costes', v => $q('#qThrMan').classList.toggle('hide', v !== 'manual'));
  $q('#qThrBox').append(thrSel);
  const rangeSel = mkSel([['plane', '지금 면', '지금 보이는 Z 면만'], ['stack', 'Z 전체', '모든 Z 면의 화소를 함께 계산 (면적 대신 부피 µm³)']], 'plane'); $q('#qRangeBox').append(rangeSel);
  const MET = {meas: [['mean', '평균'], ['median', '중앙값'], ['sum', '합', 'RawIntDen: ROI 안 값의 합'], ['area', '면적', '단위 µm² (화소 크기를 모르면 px)'], ['sd', 'SD'], ['max', '최대'], ['min', '최소'], ['len', '길이', '직선 ROI의 길이']], coloc: [['pearson', 'Pearson'], ['m1', 'M1', 'Manders M1: A 신호 중 B가 있는 곳의 비율'], ['m2', 'M2', 'Manders M2: B 신호 중 A가 있는 곳의 비율'], ['moc', 'Overlap coefficient', 'Manders overlap coefficient'], ['rate', 'Colocalization rate (%)', '겹친 면적 ÷ 전경 면적 × 100 (LAS X와 같은 식)'], ['areaColoc', '겹친 면적']]};
  let gsrc = 'meas', gmetSel = null;
  const gsrcSel = mkSel([['meas', '측정', '측정 표의 값'], ['coloc', 'Colocalization', 'Colocalization 표의 값']], 'meas', v => { gsrc = v; renderGroupForm(); }); $q('#qGsrcBox').append(gsrcSel);
  const gunitSel = mkSel([['img', '사진', '사진마다 ROI 값을 평균해 값 하나로 셈'], ['roi', 'ROI', 'ROI 하나를 값 하나로 셈 (예: 세포마다 ROI)']], 'img'); $q('#qGunitBox').append(gunitSel);
  const gtestSel = mkSel([['dunnett', 'ANOVA + Dunnett', '일원 분산분석 뒤 Dunnett 다중 비교로 그룹마다 대조군과 비교 (양측)'], ['ttest', "Student's t-test", '그룹마다 대조군과 1:1로 비교 (양측, 등분산, 다중 비교 보정 없음)']], 'dunnett'); $q('#qGtestBox').append(gtestSel);

  // 결과 창 (사진 아래)
  const dock = $q('#aDock');
  dock.innerHTML = `<div class="dkgrip" id="dkGrip" data-tip="끌어서 높이 바꾸기"></div>
    <div class="dkh"><div class="dktabs" role="tablist"><button data-dt="meas">측정</button><button data-dt="prof">선 프로파일</button><button data-dt="zprof">Stack profile</button><button data-dt="hist">히스토그램</button><button data-dt="coloc">Colocalization</button><button data-dt="group">그룹 비교</button></div>
    <span class="sp"></span><span id="dkOpts"></span><button id="dkCsv" data-tip="이 표를 CSV로 저장">CSV</button><button id="dkXlsx" data-tip="모든 결과를 시트별로 Excel(.xlsx) 파일 하나에 저장">Excel</button><button id="dkClear" data-tip="이 결과 지우기">지우기</button><button id="dkMin" aria-label="결과 창 접기" data-tip="결과 창 접기·펴기">▾</button></div>
    <div class="dkb" id="dkB"></div>`;
  dock.style.setProperty('--dkh', Q.h + 'px');

  /* ---------- ROI 기본 ---------- */
  const ensure = n => { if (!n.rois) n.rois = []; for (const r of n.rois) if (!r.uid) r.uid = Q.uid++; if (!n.roiSeq) n.roiSeq = n.rois.length; return n.rois; };
  const roiJson = r => r.type === 'rect' || r.type === 'ellipse' ? {type: r.type, x: r.x, y: r.y, w: r.w, h: r.h} : {type: r.type, pts: r.pts};
  const clone = r => JSON.parse(JSON.stringify(r));
  const r2 = v => Math.round(v * 100) / 100;
  function bbox(r) { if (r.pts) { let a = Infinity, b = Infinity, c = -Infinity, d = -Infinity; for (const [x, y] of r.pts) { a = Math.min(a, x); b = Math.min(b, y); c = Math.max(c, x); d = Math.max(d, y); } return {x0: a, y0: b, x1: c, y1: d}; } return {x0: r.x, y0: r.y, x1: r.x + r.w, y1: r.y + r.h}; }
  const polyArea = p => { let s = 0; for (let i = 0; i < p.length; i++) { const [x1, y1] = p[i], [x2, y2] = p[(i + 1) % p.length]; s += x1 * y2 - x2 * y1; } return Math.abs(s) / 2; };
  const geomArea = r => r.type === 'rect' ? r.w * r.h : r.type === 'ellipse' ? Math.PI * r.w * r.h / 4 : r.type === 'line' ? 0 : polyArea(r.pts);
  const lineLen = r => r.type === 'line' ? Math.hypot(r.pts[1][0] - r.pts[0][0], r.pts[1][1] - r.pts[0][1]) : 0;
  function sizeTxt(r, n) {
    const s = n.meta.sx > 0 ? n.meta.sx : 0;
    if (r.type === 'line') return s ? nf(lineLen(r) * s, 3) + ' µm' : nf(lineLen(r), 3) + ' px';
    return s ? nf(geomArea(r) * s * (n.meta.sy || s), 3) + ' µm²' : nf(geomArea(r), 3) + ' px²';
  }
  const selRoi = n => n && n.rois ? n.rois.find(r => r.uid === Q.selRoi) || null : null;
  function addRoi(n, type, geo) { ensure(n); n.roiSeq = (n.roiSeq || 0) + 1; const r = {uid: Q.uid++, name: 'ROI ' + n.roiSeq, type, col: PAL[(n.roiSeq - 1) % PAL.length], ...geo}; n.rois.push(r); Q.selRoi = r.uid; changed(); return r; }
  function delRoi(n, uid) { n.rois = n.rois.filter(r => r.uid !== uid); if (Q.selRoi === uid) Q.selRoi = null; changed(); }
  function renameRoi(r) { const v = prompt(tr('ROI 이름'), r.name); if (v && v.trim()) { r.name = v.trim(); changed(); } }
  function changed() { renderRois(); C.renderTree(); C.repaint(); }
  function setSel(uid) { Q.selRoi = uid; renderRois(); C.repaint(); }
  function setTool(k) { Q.tool = k; Q.drawing = null; tools.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.tool === k ? 'true' : 'false')); cursor(); C.repaint(); }
  function cursor() { C.wrapA.classList.toggle('qdraw', C.atab() === 'quant' && Q.tool !== 'sel'); }
  // 자유곡선 점 줄이기 (Ramer–Douglas–Peucker, 0.3 px)
  function simplify(p, eps = 0.3) {
    if (p.length < 4) return p.map(([x, y]) => [r2(x), r2(y)]);
    const keep = new Uint8Array(p.length); keep[0] = keep[p.length - 1] = 1; const st = [[0, p.length - 1]];
    while (st.length) { const [a, b] = st.pop(); let md = 0, mi = -1; const [x1, y1] = p[a], [x2, y2] = p[b], L = Math.hypot(x2 - x1, y2 - y1) || 1e-9;
      for (let i = a + 1; i < b; i++) { const d = Math.abs((x2 - x1) * (y1 - p[i][1]) - (x1 - p[i][0]) * (y2 - y1)) / L; if (d > md) { md = d; mi = i; } }
      if (md > eps && mi > 0) { keep[mi] = 1; st.push([a, mi], [mi, b]); } }
    return p.filter((_, i) => keep[i]).map(([x, y]) => [r2(x), r2(y)]);
  }

  /* ---------- 그리기 (사진 위) ---------- */
  function rpath(g, M, r) {
    g.beginPath();
    if (r.type === 'rect') g.rect(M.x(r.x), M.y(r.y), r.w * M.s, r.h * M.s);
    else if (r.type === 'ellipse') g.ellipse(M.x(r.x + r.w / 2), M.y(r.y + r.h / 2), Math.abs(r.w / 2 * M.s), Math.abs(r.h / 2 * M.s), 0, 0, 2 * Math.PI);
    else { r.pts.forEach(([x, y], i) => i ? g.lineTo(M.x(x), M.y(y)) : g.moveTo(M.x(x), M.y(y))); if (r.type !== 'line' && !r.open) g.closePath(); }
  }
  function handles(r) {
    if (r.type === 'rect' || r.type === 'ellipse') { const b = bbox(r); return [[b.x0, b.y0], [b.x1, b.y0], [b.x1, b.y1], [b.x0, b.y1]]; }
    if (r.type === 'line' || r.type === 'poly') return r.pts;
    return [];
  }
  function overlay(g, M) {
    const n = curN(); if (!n) return; ensure(n); const d = M.dpr;
    g.save(); g.lineJoin = 'round';
    for (const r of n.rois) {
      const sel = r.uid === Q.selRoi;
      rpath(g, M, r); g.strokeStyle = 'rgba(0,0,0,.65)'; g.lineWidth = 3.4 * d; g.stroke(); g.strokeStyle = r.col; g.lineWidth = (sel ? 2.2 : 1.4) * d; g.stroke();
      if (sel && r.type !== 'line') { g.globalAlpha = 0.14; g.fillStyle = r.col; g.fill(); g.globalAlpha = 1; }
      if (r.type === 'line') { const [x, y] = r.pts[0]; g.beginPath(); g.arc(M.x(x), M.y(y), 3.2 * d, 0, 2 * Math.PI); g.fillStyle = r.col; g.fill(); }
      const b = bbox(r), lx = M.x(r.type === 'line' ? r.pts[0][0] : b.x0), ly = M.y(r.type === 'line' ? r.pts[0][1] : b.y0) - 5 * d;
      g.font = (sel ? '600 ' : '') + (11.5 * d) + 'px system-ui,sans-serif'; const tw = g.measureText(r.name).width;
      g.fillStyle = 'rgba(0,0,0,.6)'; g.fillRect(lx - 2 * d, ly - 12 * d, tw + 4 * d, 15 * d); g.fillStyle = r.col; g.fillText(r.name, lx, ly);
      if (sel && C.atab() === 'quant') for (const [x, y] of handles(r)) { g.fillStyle = '#fff'; g.strokeStyle = '#111'; g.lineWidth = 1.2 * d; g.fillRect(M.x(x) - 4 * d, M.y(y) - 4 * d, 8 * d, 8 * d); g.strokeRect(M.x(x) - 4 * d, M.y(y) - 4 * d, 8 * d, 8 * d); }
    }
    const dr = Q.drawing;
    if (dr) {
      let r = null;
      if (dr.type === 'poly' || dr.type === 'free') r = {type: dr.type, pts: dr.pts, open: dr.type === 'poly'};
      else if (dr.type === 'line') r = {type: 'line', pts: [[dr.x0, dr.y0], [dr.x1, dr.y1]]};
      else r = {type: dr.type, x: Math.min(dr.x0, dr.x1), y: Math.min(dr.y0, dr.y1), w: Math.abs(dr.x1 - dr.x0), h: Math.abs(dr.y1 - dr.y0)};
      rpath(g, M, r); g.setLineDash([5 * d, 4 * d]); g.strokeStyle = '#000'; g.lineWidth = 3 * d; g.stroke(); g.strokeStyle = '#fff'; g.lineWidth = 1.5 * d; g.stroke(); g.setLineDash([]);
      if (dr.type === 'poly') { const [x, y] = dr.pts[0]; g.beginPath(); g.arc(M.x(x), M.y(y), 5 * d, 0, 2 * Math.PI); g.strokeStyle = '#fff'; g.stroke(); }
    }
    g.restore();
  }
  /* ---------- 마우스 ---------- */
  const tol = px => px / AN.v.s;
  function inPoly(p, x, y) { let c = false; for (let i = 0, j = p.length - 1; i < p.length; j = i++) { const [xi, yi] = p[i], [xj, yj] = p[j]; if ((yi > y) !== (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi) c = !c; } return c; }
  function segD(px, py, [x1, y1], [x2, y2]) { const dx = x2 - x1, dy = y2 - y1, L = dx * dx + dy * dy; let t = L ? ((px - x1) * dx + (py - y1) * dy) / L : 0; t = Math.max(0, Math.min(1, t)); return Math.hypot(px - x1 - t * dx, py - y1 - t * dy); }
  function hitRoi(n, x, y, tl) {
    for (let k = n.rois.length - 1; k >= 0; k--) {
      const r = n.rois[k];
      if (r.type === 'rect') { if (x >= r.x - tl && x <= r.x + r.w + tl && y >= r.y - tl && y <= r.y + r.h + tl) return r; }
      else if (r.type === 'ellipse') { const rx = r.w / 2 + tl, ry = r.h / 2 + tl; if (((x - r.x - r.w / 2) / rx) ** 2 + ((y - r.y - r.h / 2) / ry) ** 2 <= 1) return r; }
      else if (r.type === 'line') { if (segD(x, y, r.pts[0], r.pts[1]) <= tl) return r; }
      else if (inPoly(r.pts, x, y) || r.pts.some((p, i) => segD(x, y, p, r.pts[(i + 1) % r.pts.length]) <= tl)) return r;
    }
    return null;
  }
  const hitHandle = (r, x, y, tl) => { const hs = handles(r); for (let i = 0; i < hs.length; i++) if (Math.abs(hs[i][0] - x) <= tl && Math.abs(hs[i][1] - y) <= tl) return i; return null; };
  function snapLine(x0, y0, x1, y1) { const a = Math.atan2(y1 - y0, x1 - x0), L = Math.hypot(x1 - x0, y1 - y0), s = Math.round(a / (Math.PI / 4)) * Math.PI / 4; return [x0 + L * Math.cos(s), y0 + L * Math.sin(s)]; }
  function applyDrag(x, y, shift) {
    const D = Q.drag, r = D.r, o = D.orig, dx = x - D.x0, dy = y - D.y0;
    if (D.kind === 'move') { if (r.pts) r.pts = o.pts.map(([a, b]) => [r2(a + dx), r2(b + dy)]); else { r.x = Math.round(o.x + dx); r.y = Math.round(o.y + dy); } return; }
    if (r.type === 'rect' || r.type === 'ellipse') {
      const b = bbox(o), fix = [[b.x1, b.y1], [b.x0, b.y1], [b.x0, b.y0], [b.x1, b.y0]][D.h]; let nx = x, ny = y;
      if (shift) { const s = Math.max(Math.abs(nx - fix[0]), Math.abs(ny - fix[1])); nx = fix[0] + Math.sign(nx - fix[0] || 1) * s; ny = fix[1] + Math.sign(ny - fix[1] || 1) * s; }
      const x0 = Math.round(Math.min(fix[0], nx)), y0 = Math.round(Math.min(fix[1], ny)), x1 = Math.round(Math.max(fix[0], nx)), y1 = Math.round(Math.max(fix[1], ny));
      r.x = x0; r.y = y0; r.w = Math.max(1, x1 - x0); r.h = Math.max(1, y1 - y0); return;
    }
    let p = [x, y]; if (r.type === 'line' && shift) { const q = o.pts[1 - D.h]; p = snapLine(q[0], q[1], x, y); }
    r.pts = o.pts.map((q, i) => i === D.h ? [r2(p[0]), r2(p[1])] : q);
  }
  function finishPoly() {
    const d = Q.drawing; if (!d || d.type !== 'poly') return; const p = d.pts.slice(0, -1);
    const uniq = p.filter((q, i) => i === 0 || Math.hypot(q[0] - p[i - 1][0], q[1] - p[i - 1][1]) > 1e-6);
    Q.drawing = null; if (uniq.length >= 3 && polyArea(uniq) > 0.5) addRoi(curN(), 'poly', {pts: uniq.map(([x, y]) => [r2(x), r2(y)])}); else C.repaint();
  }
  const H = {
    down(e, x, y) {
      const n = curN(); if (!n) return false; ensure(n); if (e.button !== 0) return false;
      if (Q.tool === 'sel') {
        const s = selRoi(n); if (s) { const h = hitHandle(s, x, y, tol(7)); if (h != null) { Q.drag = {kind: 'h', h, r: s, x0: x, y0: y, orig: clone(s)}; return true; } }
        const hit = hitRoi(n, x, y, tol(5)); if (hit) { setSel(hit.uid); Q.drag = {kind: 'move', r: hit, x0: x, y0: y, orig: clone(hit)}; return true; }
        if (Q.selRoi) setSel(null); return false;
      }
      if (Q.tool === 'poly') {
        if (!Q.drawing) Q.drawing = {type: 'poly', pts: [[x, y], [x, y]]};
        else { const p = Q.drawing.pts, f = p[0]; if (p.length > 3 && Math.hypot(x - f[0], y - f[1]) * AN.v.s < 9) { finishPoly(); return true; } p[p.length - 1] = [x, y]; p.push([x, y]); }
        C.repaint(); return true;
      }
      Q.drawing = {type: Q.tool, x0: x, y0: y, x1: x, y1: y, pts: Q.tool === 'free' ? [[x, y]] : null}; return true;
    },
    move(e, x, y) {
      const n = curN(); if (!n) return false;
      if (Q.drag) { applyDrag(x, y, e.shiftKey); C.repaint(); return true; }
      const d = Q.drawing;
      if (d) {
        if (d.type === 'poly') d.pts[d.pts.length - 1] = [x, y];
        else if (d.type === 'free') { const l = d.pts[d.pts.length - 1]; if (Math.hypot(x - l[0], y - l[1]) * AN.v.s >= 2) d.pts.push([x, y]); }
        else if (d.type === 'line') { [d.x1, d.y1] = e.shiftKey ? snapLine(d.x0, d.y0, x, y) : [x, y]; }
        else { d.x1 = x; d.y1 = y; if (e.shiftKey) { const s = Math.max(Math.abs(x - d.x0), Math.abs(y - d.y0)); d.x1 = d.x0 + Math.sign(x - d.x0 || 1) * s; d.y1 = d.y0 + Math.sign(y - d.y0 || 1) * s; } }
        C.repaint(); return true;
      }
      if (Q.tool === 'sel') { ensure(n); const s = selRoi(n); C.wrapA.dataset.qc = s && hitHandle(s, x, y, tol(7)) != null ? 'h' : hitRoi(n, x, y, tol(5)) ? 'm' : ''; }
      return false;
    },
    up(e, x, y) {
      if (Q.drag) { Q.drag = null; changed(); return true; }
      const d = Q.drawing; if (!d || d.type === 'poly') return !!d;
      Q.drawing = null; const n = curN(), s = AN.v.s;
      if (d.type === 'free') { if (d.pts.length >= 3 && polyArea(d.pts) * s * s >= 16) addRoi(n, 'free', {pts: simplify(d.pts)}); else C.repaint(); }
      else if (d.type === 'line') { if (Math.hypot(d.x1 - d.x0, d.y1 - d.y0) * s >= 3) addRoi(n, 'line', {pts: [[r2(d.x0), r2(d.y0)], [r2(d.x1), r2(d.y1)]]}); else C.repaint(); }
      else { const x0 = Math.round(Math.min(d.x0, d.x1)), y0 = Math.round(Math.min(d.y0, d.y1)), x1 = Math.round(Math.max(d.x0, d.x1)), y1 = Math.round(Math.max(d.y0, d.y1)); if ((x1 - x0) * s >= 3 && (y1 - y0) * s >= 3) addRoi(n, d.type, {x: x0, y: y0, w: x1 - x0, h: y1 - y0}); else C.repaint(); }
      return true;
    },
    dbl(e, x, y) {
      if (Q.drawing && Q.drawing.type === 'poly') { Q.drawing.pts.pop(); finishPoly(); return true; }
      const n = curN(); if (Q.tool === 'sel' && n) { const r = hitRoi(n, x, y, tol(5)); if (r) { renameRoi(r); return true; } }
      return false;
    },
    key(e) {
      const n = curN(); if (!n) return false;
      if (e.key === 'Escape') { if (Q.drawing) { Q.drawing = null; C.repaint(); return true; } if (Q.tool !== 'sel') { setTool('sel'); return true; } if (Q.selRoi) { setSel(null); return true; } return false; }
      if (e.key === 'Enter' && Q.drawing && Q.drawing.type === 'poly') { finishPoly(); return true; }
      if (e.key === 'Backspace' && Q.drawing && Q.drawing.type === 'poly') { const p = Q.drawing.pts; if (p.length > 2) p.splice(p.length - 2, 1); else Q.drawing = null; C.repaint(); return true; }
      if ((e.key === 'Delete' || e.key === 'Backspace') && Q.selRoi && !Q.drawing) { delRoi(n, Q.selRoi); return true; }
      return false;
    },
    ctx(e, x, y) {
      const n = curN(); if (!n) return false; ensure(n); const r = hitRoi(n, x, y, tol(5)); if (!r) return false;
      setSel(r.uid);
      ctxMenu(e.clientX, e.clientY, [
        {label: '이름 바꾸기', on: () => renameRoi(r)},
        {label: '측정', on: () => measure([n.id])},
        r.type === 'line' ? {label: '선 프로파일', on: () => profile()} : {label: '히스토그램', on: () => histo()},
        r.type !== 'line' && {label: 'Stack profile', on: () => zprofile(), disabled: n.meta.dims.z < 2 && n.meta.dims.t < 2},
        r.type !== 'line' && {label: 'Colocalization', on: () => colocRun([n.id], r), disabled: n.meta.dims.c < 2},
        '-', {label: '이 ROI 지우기', on: () => delRoi(n, r.uid)},
      ]);
      return true;
    },
  };

  /* ---------- ROI 목록 ---------- */
  function renderRois() {
    const box = $q('#qRois'); box.textContent = ''; const n = curN();
    if (!n) return; ensure(n);
    if (!n.rois.length) { box.append(el('p', 'note', 'ROI 없음 — 측정·히스토그램·Colocalization은 사진 전체로 함')); return; }
    for (const r of n.rois) {
      const row = el('div', 'qroi' + (r.uid === Q.selRoi ? ' on' : '')); row.dataset.uid = r.uid;
      const sw = el('i', 'sw'); sw.style.background = r.col;
      const nm = el('span', 'nm', r.name); nm.setAttribute('data-noi18n', ''); tip(nm, '더블클릭: 이름 바꾸기');
      const ty = el('span', 'ty', TYPE[r.type]); const sz = el('span', 'sz', sizeTxt(r, n)); sz.setAttribute('data-noi18n', '');
      const x = el('button', 'x', '×'); tip(x, '이 ROI 지우기'); x.setAttribute('aria-label', '이 ROI 지우기');
      x.onclick = e => { e.stopPropagation(); delRoi(n, r.uid); };
      row.onclick = () => setSel(r.uid === Q.selRoi ? null : r.uid); row.ondblclick = () => renameRoi(r);
      row.append(sw, nm, ty, sz, x); box.append(row);
    }
  }
  $q('#qClearR').onclick = () => { const n = curN(); if (!n || !n.rois.length) return; n.rois = []; n.roiSeq = 0; Q.selRoi = null; changed(); };
  $q('#qCopy').onclick = () => {
    const n = curN(); if (!n) return; const others = C.selIds().filter(i => i !== n.id);
    if (!others.length) return toast('목록에서 ROI를 넣을 사진을 Ctrl/⌘으로 함께 고르세요');
    if (!n.rois.length) return toast('이 사진에 ROI가 없음');
    for (const id of others) { const x = node(id); x.rois = n.rois.map(r => ({...clone(r), uid: Q.uid++})); x.roiSeq = n.roiSeq; }
    C.renderTree(); toast('ROI를 복사함 (사진: ' + others.length + ', ROI: ' + n.rois.length + ')');
  };
  $q('#qSaveR').onclick = async () => {
    const n = curN(); if (!n || !n.rois.length) return toast('저장할 ROI가 없음');
    const p = await T.dialog.save({title: tr('ROI 저장'), defaultPath: joinP(outDir || lastDir || '', C.safeName(n.name) + '_ROI.json'), filters: [{name: 'ROI (JSON)', extensions: ['json']}]}); if (!p) return;
    const d = n.meta.dims, out = {format: 'micrograph-editor-roi', version: 1, image: n.name, width: d.x, height: d.y, pixelSize: n.meta.sx || 0, rois: n.rois.map(r => ({name: r.name, color: r.col, ...roiJson(r)}))};
    try { await T.fs.writeFile(p, new TextEncoder().encode(JSON.stringify(out, null, 1))); toast('ROI 저장함 (' + n.rois.length + '개): ' + p); } catch (e) { toast(errMsg(e)); }
  };
  async function loadRoiFiles(ps) {
    const n = curN(); if (!n) { toast('먼저 사진을 고르세요'); return; } ensure(n); let k = 0;
    for (const p of ps) {
      try {
        const j = JSON.parse(await T.fs.readTextFile(p)); const list = Array.isArray(j) ? j : j.rois;
        if (!Array.isArray(list)) throw new Error(tr('ROI 파일이 아님'));
        const names = new Set(n.rois.map(r => r.name));
        for (const q of list) {
          if (!q || !TYPE[q.type] || q.type === 'all') continue; const geo = q.pts ? {pts: q.pts.map(([x, y]) => [+x, +y])} : {x: +q.x, y: +q.y, w: +q.w, h: +q.h};
          let nm = String(q.name || 'ROI'), s = 2; while (names.has(nm)) nm = (q.name || 'ROI') + ' (' + s++ + ')'; names.add(nm);
          n.roiSeq = (n.roiSeq || 0) + 1; n.rois.push({uid: Q.uid++, name: nm, type: q.type, col: /^#[0-9a-f]{6}$/i.test(q.color || '') ? q.color : PAL[(n.roiSeq - 1) % PAL.length], ...geo}); k++;
        }
      } catch (e) { toast(nameOf(p) + ': ' + errMsg(e)); }
    }
    changed(); if (k) toast('ROI 불러옴: ' + k + '개');
  }
  $q('#qLoadR').onclick = async () => { const r = await T.dialog.open({multiple: true, title: tr('ROI 불러오기'), defaultPath: lastDir || undefined, filters: [{name: 'ROI (JSON)', extensions: ['json']}]}); if (r) loadRoiFiles(Array.isArray(r) ? r : [r]); };

  /* ---------- 측정 ---------- */
  const plane = n => { const d = n.meta.dims; return {z: Math.min(AN.pos.z, d.z - 1), t: Math.min(AN.pos.t, d.t - 1), m: Math.min(AN.pos.m, d.m - 1)}; };
  const planeTxt = (n, p) => { const d = n.meta.dims, a = []; if (d.z > 1) a.push('Z ' + (p.z + 1)); if (d.t > 1) a.push('T ' + (p.t + 1)); if (d.m > 1) a.push(tr('타일') + ' ' + (p.m + 1)); return a.join(' · ') || '-'; };
  const width = () => Math.max(1, Math.round(+$q('#qWidth').value || 1));
  let qbusy = false;
  async function guard(label, f) {
    if (qbusy || AN.busy) return; qbusy = true; C.msg(label); C.sec.classList.add('qbusy');
    try { await f(); } catch (e) { toast(errMsg(e)); } finally { qbusy = false; C.msg(''); C.sec.classList.remove('qbusy'); }
  }
  function measure(ids) {
    return guard(tr('측정 중…'), async () => {
      const excl = $q('#qExcl').checked; let rows = 0;
      for (const id of ids) {
        const n = node(id); if (!n) continue; ensure(n); const p = plane(n), rs = n.rois;
        const r = await aj('measure', {id, rois: rs.map(roiJson), ...p, excl, width: width()});
        for (const o of r.rows) {
          const roi = rs[o.roi], nm = roi ? roi.name : '전체', key = [id, nm, o.c, p.z, p.t, p.m].join('|');
          const row = {key, img: id, imgName: C.fullName(n), group: n.group, roi: nm, type: roi ? roi.type : 'all', c: o.c, ch: n.disp.ch[o.c].name, plane: planeTxt(n, p), area: o.area ?? null, len: o.len ?? null, mean: o.mean ?? null, sd: o.sd ?? null, min: o.min ?? null, max: o.max ?? null, median: o.median ?? null, sum: o.sum ?? null, npx: o.npx, n: o.n, nsat: o.nsat, nexcl: o.nexcl, unit: r.unit, excl};
          const i = Q.meas.findIndex(x => x.key === key); if (i >= 0) Q.meas[i] = row; else Q.meas.push(row); rows++;
        }
      }
      showDock('meas'); toast('측정함 (사진: ' + ids.length + ', 행: ' + rows + ')');
    });
  }
  $q('#qMeas').onclick = () => { const n = curN(); if (n) measure([n.id]); };
  $q('#qMeasAll').onclick = () => { const ids = C.selIds(); if (ids.length < 2) return toast('목록에서 측정할 사진을 Ctrl/⌘으로 함께 고르세요'); measure(ids); };

  /* ---------- 선 프로파일 · Stack profile · 히스토그램 ---------- */
  const closedSel = n => { const s = selRoi(n); return s && s.type !== 'line' ? s : null; };
  function profile() {
    const n = curN(); if (!n) return; ensure(n); const s = selRoi(n), r = s && s.type === 'line' ? s : n.rois.find(x => x.type === 'line');
    if (!r) return toast('직선 ROI를 먼저 그리세요 (ROI 도구의 직선)');
    return guard(tr('선 프로파일 계산 중…'), async () => {
      const p = plane(n), o = await aj('profile', {id: n.id, roi: roiJson(r), width: width(), ...p});
      Q.prof = {img: n.id, imgName: C.fullName(n), roi: r.name, plane: planeTxt(n, p), width: width(), x: o.x, unit: o.unit, len: o.len, series: o.series.map(s => ({name: n.disp.ch[s.c].name, col: n.disp.ch[s.c].col, on: n.disp.ch[s.c].on, y: s.v}))};
      showDock('prof');
    });
  }
  function zprofile() {
    const n = curN(); if (!n) return; ensure(n); const d = n.meta.dims; let axis = $q('#qAxis').value;
    if (axis === 'z' && d.z < 2) axis = 't'; if (axis === 't' && d.t < 2) axis = 'z';
    if ((axis === 'z' ? d.z : d.t) < 2) return toast('Z와 시간이 모두 한 장뿐이라 Stack profile을 그릴 수 없음');
    const r = selRoi(n);
    return guard(tr('Stack profile 계산 중…'), async () => {
      const p = plane(n), o = await aj('zprofile', {id: n.id, roi: r ? roiJson(r) : null, axis, ...p, excl: $q('#qExcl').checked, width: width()});
      Q.zprof = {img: n.id, imgName: C.fullName(n), roi: r ? r.name : '전체', axis, x: o.x, unit: o.unit, series: o.series.map(s => ({name: n.disp.ch[s.c].name, col: n.disp.ch[s.c].col, on: n.disp.ch[s.c].on, y: s.mean}))};
      showDock('zprof');
    });
  }
  function histo() {
    const n = curN(); if (!n) return; ensure(n); const r = closedSel(n);
    return guard(tr('히스토그램 계산 중…'), async () => {
      const p = plane(n), o = await aj('hist', {id: n.id, roi: r ? roiJson(r) : null, ...p, bins: Math.max(2, Math.round(+$q('#qBins').value || 256)), excl: $q('#qExcl').checked});
      Q.hist = {img: n.id, imgName: C.fullName(n), roi: r ? r.name : '전체', plane: planeTxt(n, p), chans: o.chans.map(s => ({name: n.disp.ch[s.c].name, col: n.disp.ch[s.c].col, on: n.disp.ch[s.c].on, edges: s.edges, counts: s.counts, st: s.stats})), logy: Q.hist ? Q.hist.logy : false};
      showDock('hist');
    });
  }
  $q('#qProf').onclick = profile; $q('#qZprof').onclick = zprofile; $q('#qHist').onclick = histo;

  /* ---------- Colocalization ---------- */
  function chanSel(id, n, def) { const s = $q('#' + id), v = s.value; s.textContent = ''; if (!n) return; n.disp.ch.forEach((c, i) => s.append(new Option((i + 1) + '. ' + c.name, i))); s.value = v !== '' && +v < n.disp.ch.length ? v : String(Math.min(def, n.disp.ch.length - 1)); }
  function colocRun(ids, only) {
    const n0 = curN(); if (!n0) return; const ca = +$q('#qCa').value, cb = +$q('#qCb').value;
    if (n0.meta.dims.c < 2) return toast('채널이 2개 이상 있어야 함'); if (ca === cb) return toast('서로 다른 두 채널을 고르세요');
    const ka = C.chKey(n0.disp.ch[ca]), kb = C.chKey(n0.disp.ch[cb]), mode = thrSel.value, stack = rangeSel.value === 'stack';
    return guard(tr('Colocalization 계산 중…'), async () => {
      let rows = 0, skip = [], last = null;
      for (const id of ids) {
        const n = node(id); if (!n) continue; ensure(n);
        const a = id === n0.id ? ca : n.disp.ch.findIndex(c => C.chKey(c) === ka), b = id === n0.id ? cb : n.disp.ch.findIndex(c => C.chKey(c) === kb);
        if (a < 0 || b < 0) { skip.push(n.name); continue; }
        const rs = only ? [only] : n.rois.filter(r => r.type !== 'line'), list = rs.length ? rs : [null], p = plane(n);
        for (const r of list) {
          const o = await aj('coloc', {id, roi: r ? roiJson(r) : null, ca: a, cb: b, ...p, stack: stack && n.meta.dims.z > 1, excl: $q('#qCExcl').checked, thr: mode, ta: +$q('#qTa').value || 0, tb: +$q('#qTb').value || 0});
          const nm = r ? r.name : '전체', pl = o.stack ? tr('Z 전체') : planeTxt(n, p), key = [id, nm, a, b, pl, mode].join('|');
          const row = {key, img: id, imgName: C.fullName(n), group: n.group, roi: nm, chA: n.disp.ch[a].name, chB: n.disp.ch[b].name, plane: pl, mode, ...pick(o, ['pearson', 'm1', 'm2', 'moc', 'ta', 'tb', 'slope', 'intercept', 'rate', 'areaRoi', 'areaColoc', 'areaFg', 'areaBg', 'areaUnit', 'n', 'nexcl', 'note', 'pearsonBelow'])};
          const i = Q.coloc.findIndex(x => x.key === key); if (i >= 0) Q.coloc[i] = row; else Q.coloc.push(row); rows++;
          if (id === n0.id && (!last || (r && r.uid === Q.selRoi))) last = {row, sc: o.scatter, colA: n.disp.ch[a].col, colB: n.disp.ch[b].col};
          if (o.note) toast(nm + ': ' + o.note);
        }
      }
      if (last) Q.scat = last;
      showDock('coloc'); if (skip.length) toast('맞는 형광 채널이 없어 건너뛴 사진: ' + skip.join(', '));
    });
  }
  const pick = (o, ks) => { const r = {}; for (const k of ks) r[k] = o[k] ?? null; return r; };
  $q('#qColoc').onclick = () => { const n = curN(); if (n) colocRun([n.id]); };
  $q('#qColocAll').onclick = () => { const ids = C.selIds(); if (ids.length < 2) return toast('목록에서 계산할 사진을 Ctrl/⌘으로 함께 고르세요'); colocRun(ids); };

  /* ---------- 그룹 비교 ---------- */
  function renderGroupForm() {
    const box = $q('#qGmetBox'), v = gmetSel ? gmetSel.value : null; box.textContent = '';
    gmetSel = mkSel(MET[gsrc], MET[gsrc].some(m => m[0] === v) ? v : MET[gsrc][0][0]); box.append(gmetSel);
    $q('#qGchRow').classList.toggle('hide', gsrc !== 'meas');
    const rows = gsrc === 'meas' ? Q.meas : Q.coloc;
    const fill = (s, vals, all) => { const old = s.value; s.textContent = ''; if (all) s.append(new Option(tr(all), '')); for (const x of vals) { const [v, l] = Array.isArray(x) ? x : [x, x]; s.append(new Option(l, v)); } if ([...s.options].some(o => o.value === old)) s.value = old; };
    fill($q('#qGch'), [...new Set(Q.meas.map(r => r.ch))]);
    fill($q('#qGroi'), [...new Set(rows.map(r => r.roi))].map(x => [x, x === '전체' ? tr('사진 전체') : x]), '모든 ROI');
    fill($q('#qGctl'), groupOrder());
  }
  function groupOrder() { const out = []; for (const id of C.allIds()) { const g = (node(id) || {}).group; if (g && !out.includes(g)) out.push(g); } return out; }
  async function groupRun() {
    const metric = gmetSel.value, rowsAll = gsrc === 'meas' ? Q.meas.filter(r => r.ch === $q('#qGch').value) : Q.coloc, roiF = $q('#qGroi').value;
    if (!rowsAll.length) return toast(gsrc === 'meas' ? '먼저 측정하세요 (측정 표가 비어 있음)' : '먼저 Colocalization을 계산하세요');
    const unit = gunitSel.value, test = gtestSel.value, gl = id => { const n = node(id); return n ? n.group : ''; };
    const rows = rowsAll.filter(r => (!roiF || r.roi === roiF) && r[metric] != null && isFinite(r[metric]));
    let obs = [], nog = 0;
    if (unit === 'img') { const by = new Map(); for (const r of rows) { if (!by.has(r.img)) by.set(r.img, []); by.get(r.img).push(r[metric]); } for (const [img, v] of by) { const g = gl(img) || (rows.find(r => r.img === img) || {}).group; if (!g) { nog++; continue; } obs.push({g, v: v.reduce((a, b) => a + b, 0) / v.length, img}); } }
    else for (const r of rows) { const g = gl(r.img) || r.group; if (!g) { nog++; continue; } obs.push({g, v: r[metric], img: r.img}); }
    const order = groupOrder().filter(g => obs.some(o => o.g === g)); for (const o of obs) if (!order.includes(o.g)) order.push(o.g);
    if (order.length < 2) return toast('값이 있는 그룹이 2개 이상 필요함 (왼쪽 정보 칸에서 사진마다 그룹을 정하세요)');
    let ctl = order.indexOf($q('#qGctl').value); if (ctl < 0) ctl = 0;
    const vals = order.map(g => obs.filter(o => o.g === g).map(o => o.v));
    await guard(tr('그룹 비교 계산 중…'), async () => {
      const r = await aj('groupstat', {groups: vals, test, control: ctl});
      const ml = (MET[gsrc].find(m => m[0] === metric) || [metric, metric])[1];
      Q.group = {src: gsrc, metric, ml, ch: gsrc === 'meas' ? $q('#qGch').value : '', roi: roiF, unit, test, ctl, names: order, vals, res: r, nog};
      showDock('group'); if (nog) toast('그룹이 없는 사진은 뺌: ' + nog + '개');
    });
  }
  $q('#qGroup').onclick = groupRun;

  /* ---------- 그래프 ---------- */
  const css = k => C.cssColor(k);
  const darkUI = () => { const t = document.documentElement.dataset.theme; return t ? t === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches; };
  function cctx(cv) { const dpr = window.devicePixelRatio || 1, W = cv.clientWidth, Hh = cv.clientHeight; cv.width = Math.max(1, Math.round(W * dpr)); cv.height = Math.max(1, Math.round(Hh * dpr)); const g = cv.getContext('2d'); g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, W, Hh); return {g, W, H: Hh}; }
  function ticks(lo, hi, n = 6) { const sp = hi - lo || 1, s0 = sp / n, p = Math.pow(10, Math.floor(Math.log10(s0))), m = s0 / p, st = (m < 1.5 ? 1 : m < 3 ? 2 : m < 7 ? 5 : 10) * p, out = []; for (let v = Math.ceil(lo / st - 1e-9) * st; v <= hi + st * 1e-9; v += st) out.push(+v.toPrecision(12)); return {t: out, st}; }
  const tl = (v, st) => Math.abs(v) >= 1e5 || (Math.abs(v) < 1e-3 && v !== 0) ? v.toExponential(1) : v.toFixed(Math.max(0, Math.min(6, -Math.floor(Math.log10(st) + 1e-9))));
  const rgb = c => 'rgb(' + c.join(',') + ')';
  const vis = c => { const l = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]; return !darkUI() && l > 190 ? c.map(v => Math.round(v * 0.68)) : c; };   // 밝은 화면에서 노랑·흰색 선이 보이게
  function frame(g, W, Hh, xr, yr, o = {}) {
    const L = o.L ?? 62, R = o.R ?? 14, Tp = o.T ?? 12, B = o.B ?? 38, ink = css('--ink') || '#222', mute = css('--mute') || '#777', line = css('--line') || '#ddd';
    const x0 = L, x1 = W - R, y0 = Tp, y1 = Hh - B, X = v => x0 + (v - xr[0]) / (xr[1] - xr[0] || 1) * (x1 - x0), Y = v => y1 - (v - yr[0]) / (yr[1] - yr[0] || 1) * (y1 - y0);
    g.font = '11px system-ui,sans-serif'; g.lineWidth = 1;
    const tx = ticks(xr[0], xr[1], Math.max(2, Math.floor((x1 - x0) / 80))), ty = o.logy ? null : ticks(yr[0], yr[1], Math.max(2, Math.floor((y1 - y0) / 40)));
    g.strokeStyle = line; g.fillStyle = mute; g.textAlign = 'center'; g.textBaseline = 'top';
    if (!o.noX) for (const v of tx.t) { const x = X(v); g.beginPath(); g.moveTo(x, y0); g.lineTo(x, y1); g.stroke(); g.fillText(tl(v, tx.st), x, y1 + 5); }
    g.textAlign = 'right'; g.textBaseline = 'middle';
    if (o.logy) { for (let e = Math.ceil(yr[0]); e <= yr[1]; e++) { const y = Y(e); g.beginPath(); g.moveTo(x0, y); g.lineTo(x1, y); g.stroke(); g.fillText(e === 0 ? '1' : '1e' + e, x0 - 6, y); } }
    else for (const v of ty.t) { const y = Y(v); g.beginPath(); g.moveTo(x0, y); g.lineTo(x1, y); g.stroke(); g.fillText(tl(v, ty.st), x0 - 6, y); }
    g.strokeStyle = mute; g.strokeRect(x0 + 0.5, y0 + 0.5, x1 - x0, y1 - y0);
    g.fillStyle = ink; g.textAlign = 'center'; g.textBaseline = 'bottom'; if (o.xlab) g.fillText(o.xlab, (x0 + x1) / 2, Hh - 2);
    if (o.ylab) { g.save(); g.translate(12, (y0 + y1) / 2); g.rotate(-Math.PI / 2); g.textBaseline = 'top'; g.fillText(o.ylab, 0, -8); g.restore(); }
    return {X, Y, x0, x1, y0, y1};
  }
  function legend(g, F, items) {
    g.font = '11.5px system-ui,sans-serif'; g.textAlign = 'left'; g.textBaseline = 'middle'; let y = F.y0 + 10;
    const w = Math.max(...items.map(i => g.measureText(i.name).width)) + 28, x = F.x1 - w - 6;
    g.fillStyle = css('--panel') || '#fff'; g.globalAlpha = 0.85; g.fillRect(x - 4, F.y0 + 3, w + 6, items.length * 16 + 6); g.globalAlpha = 1;
    for (const i of items) { g.fillStyle = rgb(vis(i.col)); g.fillRect(x, y - 2, 16, 4); g.fillStyle = css('--ink'); g.fillText(i.name, x + 22, y); y += 16; }
  }
  function lineChart(cv, d, hover) {
    const {g, W, H: Hh} = cctx(cv); const ser = d.series.filter(s => s.y.some(v => v != null)); if (!ser.length || !d.x.length) return;
    let lo = Infinity, hi = -Infinity; for (const s of ser) for (const v of s.y) if (v != null && isFinite(v)) { lo = Math.min(lo, v); hi = Math.max(hi, v); }
    const pad = (hi - lo) * 0.06 || Math.abs(hi) * 0.1 || 1, F = frame(g, W, Hh, [d.x[0], d.x[d.x.length - 1] > d.x[0] ? d.x[d.x.length - 1] : d.x[0] + 1], [lo - pad, hi + pad], {xlab: d.xlab, ylab: d.ylab});
    g.save(); g.beginPath(); g.rect(F.x0, F.y0, F.x1 - F.x0, F.y1 - F.y0); g.clip();
    for (const s of ser) { g.strokeStyle = rgb(vis(s.col)); g.lineWidth = 1.6; g.beginPath(); let on = false; s.y.forEach((v, i) => { if (v == null) { on = false; return; } const x = F.X(d.x[i]), y = F.Y(v); if (!on) g.moveTo(x, y); else g.lineTo(x, y); on = true; }); g.stroke(); if (d.x.length <= 60) { g.fillStyle = g.strokeStyle; s.y.forEach((v, i) => { if (v != null) { g.beginPath(); g.arc(F.X(d.x[i]), F.Y(v), 2.4, 0, 7); g.fill(); } }); } }
    g.restore(); legend(g, F, ser);
    if (hover != null && d.x[hover] != null) { const x = F.X(d.x[hover]); g.strokeStyle = css('--acc'); g.setLineDash([3, 3]); g.beginPath(); g.moveTo(x, F.y0); g.lineTo(x, F.y1); g.stroke(); g.setLineDash([]); g.font = '11.5px system-ui,sans-serif'; g.textAlign = 'left'; g.textBaseline = 'top'; g.fillStyle = css('--ink'); g.fillText(nf(d.x[hover], 4) + ' ' + (d.xu || '') + ' · ' + ser.map(s => s.name + ' ' + nf(s.y[hover], 5)).join(' · '), F.x0 + 6, F.y0 + 4); }
    cv._F = {F, x: d.x};
  }
  function histChart(cv, h) {
    const {g, W, H: Hh} = cctx(cv); const ch = h.chans; if (!ch.length) return;
    const lo = Math.min(...ch.map(c => c.edges[0])), hi = Math.max(...ch.map(c => c.edges[c.edges.length - 1]));
    const tr_ = v => h.logy ? Math.log10(1 + v) : v; let ym = 0; for (const c of ch) for (const v of c.counts) ym = Math.max(ym, tr_(v)); ym = ym * 1.05 || 1;
    const F = frame(g, W, Hh, [lo, hi], [0, ym], {xlab: tr('값'), ylab: tr('화소 수') + (h.logy ? ' (log)' : ''), logy: h.logy});
    for (const c of ch) { const col = vis(c.col); g.fillStyle = 'rgba(' + col.join(',') + ',.28)'; g.strokeStyle = rgb(col); g.lineWidth = 1.3; g.beginPath(); g.moveTo(F.X(c.edges[0]), F.Y(0)); c.counts.forEach((v, i) => { const y = F.Y(tr_(v)); g.lineTo(F.X(c.edges[i]), y); g.lineTo(F.X(c.edges[i + 1]), y); }); g.lineTo(F.X(c.edges[c.edges.length - 1]), F.Y(0)); g.closePath(); g.fill(); g.stroke(); }
    legend(g, F, ch);
  }
  function scatterChart(cv, S) {
    const {g, W, H: Hh} = cctx(cv); if (!S) return; const sc = S.sc, R = S.row, n = sc.bins;
    const side = Math.max(60, Math.min(W - 70, Hh - 46)), F = frame(g, side + 70, side + 46, [sc.alo, sc.ahi], [sc.blo, sc.bhi], {L: 58, R: 12, T: 8, B: 38, xlab: R.chA, ylab: R.chB});
    let mx = 1; for (const v of sc.counts) if (v > mx) mx = v; const lm = Math.log1p(mx);
    const im = g.createImageData(n, n); for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) { const v = sc.counts[j * n + i], k = ((n - 1 - j) * n + i) * 4; if (!v) { im.data[k + 3] = 0; continue; } const c = heat(Math.log1p(v) / lm); im.data[k] = c[0]; im.data[k + 1] = c[1]; im.data[k + 2] = c[2]; im.data[k + 3] = 255; }
    const oc = Object.assign(document.createElement('canvas'), {width: n, height: n}); oc.getContext('2d').putImageData(im, 0, 0);
    g.fillStyle = '#000'; g.fillRect(F.x0, F.y0, F.x1 - F.x0, F.y1 - F.y0); g.imageSmoothingEnabled = false; g.drawImage(oc, F.x0, F.y0, F.x1 - F.x0, F.y1 - F.y0);
    g.save(); g.beginPath(); g.rect(F.x0, F.y0, F.x1 - F.x0, F.y1 - F.y0); g.clip();
    if (R.slope != null && R.intercept != null) { g.strokeStyle = '#fff'; g.lineWidth = 1.4; g.beginPath(); g.moveTo(F.X(sc.alo), F.Y(R.slope * sc.alo + R.intercept)); g.lineTo(F.X(sc.ahi), F.Y(R.slope * sc.ahi + R.intercept)); g.stroke(); }
    if (R.ta != null && R.tb != null) { g.strokeStyle = '#ffd400'; g.setLineDash([5, 4]); g.lineWidth = 1.3; g.beginPath(); g.moveTo(F.X(R.ta), F.y0); g.lineTo(F.X(R.ta), F.y1); g.moveTo(F.x0, F.Y(R.tb)); g.lineTo(F.x1, F.Y(R.tb)); g.stroke(); g.setLineDash([]); }
    g.restore();
  }
  function scatterInfo(S) {
    const R = S.row, d = el('div', 'dkinfo'); d.setAttribute('data-noi18n', '');   // 사진·ROI·채널 이름은 번역하지 않음
    d.textContent = R.imgName + ' · ' + (R.roi === '전체' ? tr('사진 전체') : R.roi) + ' · ' + R.chA + ' / ' + R.chB + ' · ' + R.plane + '\nPearson r = ' + nf(R.pearson, 4) + ' · M1 = ' + nf(R.m1, 4) + ' · M2 = ' + nf(R.m2, 4) + ' · Colocalization rate = ' + nf(R.rate, 4) + ' %\n' + (R.mode === 'costes' ? 'Costes ' : '') + tr('임계값') + ' A ' + nf(R.ta, 5) + ' · B ' + nf(R.tb, 5) + ' · ' + tr('흰 선: 회귀선 · 노란 점선: 임계값');
    return d;
  }
  function heat(t) { const s = [[0, [20, 10, 60]], [0.35, [120, 30, 140]], [0.6, [230, 70, 70]], [0.85, [255, 180, 40]], [1, [255, 255, 210]]]; for (let i = 1; i < s.length; i++) if (t <= s[i][0]) { const [a, ca] = s[i - 1], [b, cb] = s[i], u = (t - a) / (b - a); return ca.map((v, k) => Math.round(v + (cb[k] - v) * u)); } return s[s.length - 1][1]; }
  function barChart(cv, G) {
    const {g, W, H: Hh} = cctx(cv); const k = G.names.length, gr = G.res.groups; let lo = 0, hi = 0;
    G.vals.forEach((v, i) => { for (const x of v) { lo = Math.min(lo, x); hi = Math.max(hi, x); } const m = gr[i].mean, s = gr[i].sd || 0; if (m != null) { hi = Math.max(hi, m + s); lo = Math.min(lo, m - s); } });
    const pad = (hi - lo) * 0.18 || 1, F = frame(g, W, Hh, [0, k], [Math.min(0, lo - (lo < 0 ? pad : 0)), hi + pad], {noX: true, ylab: tr(G.ml), B: 44});
    const bw = (F.x1 - F.x0) / k, acc = css('--acc') || '#0b6f7e', ink = css('--ink');
    G.names.forEach((nm, i) => {
      const cx = F.x0 + bw * (i + 0.5), m = gr[i].mean, s = gr[i].sd;
      if (m != null) { g.fillStyle = i === G.ctl ? css('--mute') : acc; g.globalAlpha = 0.35; const y = F.Y(m), y0 = F.Y(0); g.fillRect(cx - bw * 0.3, Math.min(y, y0), bw * 0.6, Math.abs(y - y0)); g.globalAlpha = 1;
        if (s != null) { g.strokeStyle = ink; g.lineWidth = 1.3; g.beginPath(); g.moveTo(cx, F.Y(m - s)); g.lineTo(cx, F.Y(m + s)); g.moveTo(cx - 7, F.Y(m + s)); g.lineTo(cx + 7, F.Y(m + s)); g.moveTo(cx - 7, F.Y(m - s)); g.lineTo(cx + 7, F.Y(m - s)); g.stroke(); } }
      g.fillStyle = ink; G.vals[i].forEach((v, j) => { const jx = cx + ((j * 0.618) % 1 - 0.5) * bw * 0.4; g.beginPath(); g.arc(jx, F.Y(v), 2.6, 0, 7); g.fill(); });
      g.font = '11.5px system-ui,sans-serif'; g.textAlign = 'center'; g.textBaseline = 'top'; g.fillText(nm + (i === G.ctl ? ' (' + tr('대조군') + ')' : ''), cx, F.y1 + 6);
      const c = G.res.comps.find(x => x.g === i); if (c) { const mk = MARK(c.p), top = m != null ? F.Y(m + (s || 0)) : F.y0 + 20; g.font = '600 12.5px system-ui,sans-serif'; g.textBaseline = 'bottom'; g.fillText(mk, cx, top - 4); }
    });
  }

  /* ---------- 표 ---------- */
  const numCell = (v, d = 4) => v == null || (typeof v === 'number' && !isFinite(v)) ? '-' : typeof v === 'number' ? nf(v, d) : String(v);
  function table(cols, rows, opt = {}) {
    const t = el('table', 'qtab'), hd = el('tr');
    cols.forEach(c => { const th = el('th', c.t ? 't' : '', c.l); tip(th, c.tip); if (opt.sort) { th.onclick = () => opt.sort(c.k); if (Q.sortCol === c.k) th.append(el('span', 'sa', Q.sortDir > 0 ? ' ▲' : ' ▼')); } hd.append(th); });
    t.append(hd);
    for (const r of rows) { const tr_ = el('tr'); if (opt.cls) tr_.className = opt.cls(r) || ''; cols.forEach(c => { const v = c.f ? c.f(r) : r[c.k]; const td = el('td', c.t ? 't' : '', c.t ? String(v ?? '') : numCell(v, c.d)); if (c.t) td.setAttribute('data-noi18n', ''); tr_.append(td); }); if (opt.click) tr_.onclick = () => opt.click(r); t.append(tr_); }
    return t;
  }
  const MCOL = () => [
    {k: 'imgName', l: '사진', t: 1}, {k: 'group', l: '그룹', t: 1, f: r => (node(r.img) || {}).group ?? r.group}, {k: 'roi', l: 'ROI', t: 1, f: r => r.roi === '전체' ? tr('사진 전체') : r.roi}, {k: 'ch', l: '채널', t: 1}, {k: 'plane', l: '면', t: 1},
    {k: 'area', l: '면적', tip: 'µm² (화소 크기를 모르면 px)', f: r => r.area}, {k: 'len', l: '길이', tip: '직선 ROI: µm (모르면 px)'}, {k: 'mean', l: '평균'}, {k: 'sd', l: 'SD'}, {k: 'min', l: '최소'}, {k: 'max', l: '최대'}, {k: 'median', l: '중앙값'}, {k: 'sum', l: '합', tip: 'RawIntDen', d: 6}, {k: 'n', l: '화소 수', tip: '계산에 쓴 화소 수'}, {k: 'nsat', l: '포화', tip: 'ROI 안 포화 화소 수 (포화 화소 제외를 켜면 계산에서 뺌)'}];
  const CCOL = () => [
    {k: 'imgName', l: '사진', t: 1}, {k: 'group', l: '그룹', t: 1, f: r => (node(r.img) || {}).group ?? r.group}, {k: 'roi', l: 'ROI', t: 1, f: r => r.roi === '전체' ? tr('사진 전체') : r.roi}, {k: 'chA', l: '채널 A', t: 1}, {k: 'chB', l: '채널 B', t: 1}, {k: 'plane', l: '면', t: 1},
    {k: 'pearson', l: 'Pearson'}, {k: 'm1', l: 'M1', tip: 'Manders M1'}, {k: 'm2', l: 'M2', tip: 'Manders M2'}, {k: 'moc', l: 'Overlap', tip: 'Manders overlap coefficient'}, {k: 'rate', l: 'Coloc. rate (%)', tip: '겹친 면적 ÷ 전경 면적 × 100'},
    {k: 'ta', l: '임계값 A', d: 5}, {k: 'tb', l: '임계값 B', d: 5}, {k: 'areaColoc', l: '겹친 면적', tip: '두 채널 모두 임계값보다 큰 곳'}, {k: 'areaFg', l: '전경 면적', tip: '한 채널이라도 임계값보다 큰 곳'}, {k: 'areaRoi', l: 'ROI 면적'}, {k: 'areaUnit', l: '단위', t: 1}, {k: 'n', l: '화소 수'}, {k: 'nexcl', l: '뺀 포화 화소'}];
  function sortRows(rows, cols) {
    const ord = new Map(C.allIds().map((id, i) => [id, i]));
    const base = (a, b) => (ord.get(a.img) ?? 1e9) - (ord.get(b.img) ?? 1e9) || (Q.sort === 'ch' ? (String(a.ch).localeCompare(String(b.ch)) || roiCmp(a, b)) : (roiCmp(a, b) || (a.c ?? 0) - (b.c ?? 0)));
    const out = rows.slice();
    if (Q.sortCol) { const c = cols.find(x => x.k === Q.sortCol); const v = r => c && c.f ? c.f(r) : r[Q.sortCol]; out.sort((a, b) => { const x = v(a), y = v(b); const d = typeof x === 'number' && typeof y === 'number' ? x - y : String(x ?? '').localeCompare(String(y ?? ''), undefined, {numeric: true}); return d * Q.sortDir || base(a, b); }); }
    else if (Q.sort === 'ch') out.sort((a, b) => String(a.ch).localeCompare(String(b.ch)) || (ord.get(a.img) ?? 1e9) - (ord.get(b.img) ?? 1e9) || roiCmp(a, b));
    else out.sort(base);
    return out;
  }
  const roiCmp = (a, b) => String(a.roi).localeCompare(String(b.roi), undefined, {numeric: true});
  const setSort = k => { if (Q.sortCol === k) { if (Q.sortDir > 0) Q.sortDir = -1; else { Q.sortCol = null; Q.sortDir = 1; } } else { Q.sortCol = k; Q.sortDir = 1; } renderDock(); };
  const goRow = async r => { if (node(r.img) && AN.cur !== r.img) await C.select(r.img); const n = curN(); if (n) { const x = n.rois.find(q => q.name === r.roi); Q.selRoi = x ? x.uid : null; renderRois(); C.repaint(); } };

  /* ---------- 결과 창 ---------- */
  function showDock(t) { Q.dt = t; if (!Q.open) setOpen(true); renderDock(); renderGroupForm(); }
  function setOpen(v) { Q.open = v; try { localStorage.setItem('ana.dockopen', v ? '1' : '0'); } catch (e) {} dock.classList.toggle('min', !v); $q('#dkMin').textContent = v ? '▾' : '▴'; requestAnimationFrame(() => { renderDock(); window.dispatchEvent(new Event('resize')); }); }
  dock.querySelectorAll('.dktabs button').forEach(b => b.onclick = () => { Q.dt = b.dataset.dt; Q.sortCol = null; if (!Q.open) setOpen(true); else renderDock(); });
  $q('#dkMin').onclick = () => setOpen(!Q.open);
  let gy = null; $q('#dkGrip').addEventListener('pointerdown', e => { gy = {y: e.clientY, h: Q.h}; e.target.setPointerCapture(e.pointerId); });
  $q('#dkGrip').addEventListener('pointermove', e => { if (!gy) return; Q.h = Math.max(140, Math.min(C.sec.clientHeight - 220, gy.h - (e.clientY - gy.y))); dock.style.setProperty('--dkh', Q.h + 'px'); window.dispatchEvent(new Event('resize')); });
  $q('#dkGrip').addEventListener('pointerup', () => { if (gy) { gy = null; try { localStorage.setItem('ana.dockh', Q.h); } catch (e) {} renderDock(); } });
  function chartBox(draw, side) { const w = el('div', 'dkrow'), cb = el('div', 'dkchart'), cv = el('canvas'); cb.append(cv); w.append(cb); if (side) { const s = el('div', 'dkside'); s.append(side); w.append(s); } requestAnimationFrame(() => draw(cv)); return {w, cv}; }
  function renderDock() {
    dock.querySelectorAll('.dktabs button').forEach(b => b.setAttribute('aria-selected', b.dataset.dt === Q.dt ? 'true' : 'false'));
    const B = $q('#dkB'), O = $q('#dkOpts'); B.textContent = ''; O.textContent = '';
    if (!Q.open) return;
    const empty = t => B.append(el('p', 'note dkempty', t));
    if (Q.dt === 'meas') {
      const s = el('select'); s.append(new Option(tr('사진·ROI 순'), 'roi'), new Option(tr('채널 순'), 'ch')); s.value = Q.sort; s.onchange = () => { Q.sort = s.value; Q.sortCol = null; renderDock(); }; tip(s, '표 정렬 (열 이름을 눌러도 정렬됨)'); O.append(s);
      if (!Q.meas.length) return empty('ROI를 그리고(없으면 사진 전체) 왼쪽 ‘측정’을 누르면 ROI·채널마다 값이 여기에 쌓임');
      const cols = MCOL(); B.append(table(cols, sortRows(Q.meas, cols), {sort: setSort, click: goRow, cls: r => r.img === AN.cur ? 'cur' : ''}));
    } else if (Q.dt === 'prof' || Q.dt === 'zprof') {
      const P = Q.dt === 'prof' ? Q.prof : Q.zprof;
      if (!P) return empty(Q.dt === 'prof' ? '직선 ROI를 그리고 ‘선 프로파일’을 누름' : 'ROI를 고르고(없으면 사진 전체) ‘Stack profile’을 누름');
      const xl = Q.dt === 'prof' ? tr('선 위 거리') + ' (' + P.unit + ')' : (P.axis === 't' ? tr('시간') : 'Z') + ' (' + P.unit + ')';
      const d = {x: P.x, series: P.series, xlab: xl, ylab: Q.dt === 'prof' ? tr('값') : tr('ROI 평균'), xu: P.unit};
      const info = el('div', 'dkinfo'); info.setAttribute('data-noi18n', ''); info.textContent = P.imgName + ' · ' + (P.roi === '전체' ? tr('사진 전체') : P.roi) + (P.plane ? ' · ' + P.plane : '') + (Q.dt === 'prof' ? ' · ' + tr('굵기') + ' ' + P.width + ' px · ' + tr('길이') + ' ' + nf(P.len, 4) + ' ' + P.unit : '');
      const cols = [{k: 'x', l: xl}, ...P.series.map((s, i) => ({k: 's' + i, l: s.name, f: r => r['s' + i]}))];
      const rows = P.x.map((x, i) => { const r = {x}; P.series.forEach((s, k) => r['s' + k] = s.y[i]); return r; });
      const side = el('div'); side.append(info, table(cols, rows));
      const {cv} = chartBox(cv => lineChart(cv, d, null), side);
      cv.onmousemove = e => { const s = cv._F; if (!s) return; const r = cv.getBoundingClientRect(), x = e.clientX - r.left; let best = 0, bd = Infinity; s.x.forEach((v, i) => { const dd = Math.abs(s.F.X(v) - x); if (dd < bd) { bd = dd; best = i; } }); lineChart(cv, d, best); };
      cv.onmouseleave = () => lineChart(cv, d, null);
      B.append(cv.parentNode.parentNode);
    } else if (Q.dt === 'hist') {
      const P = Q.hist; if (!P) return empty('ROI를 고르고(없으면 사진 전체) ‘히스토그램’을 누름');
      const lg = el('label', 'chk'); const c = el('input'); c.type = 'checkbox'; c.checked = !!P.logy; c.onchange = () => { P.logy = c.checked; renderDock(); }; lg.append(c, el('span', '', tr('세로축 로그'))); O.append(lg);
      const info = el('div', 'dkinfo'); info.setAttribute('data-noi18n', ''); info.textContent = P.imgName + ' · ' + (P.roi === '전체' ? tr('사진 전체') : P.roi) + ' · ' + P.plane;
      const cols = [{k: 'name', l: '채널', t: 1}, {k: 'n', l: '화소 수'}, {k: 'mean', l: '평균'}, {k: 'sd', l: 'SD'}, {k: 'min', l: '최소'}, {k: 'max', l: '최대'}, {k: 'median', l: '중앙값'}, {k: 'nsat', l: '포화'}];
      const side = el('div'); side.append(info, table(cols, P.chans.map(c => ({name: c.name, ...c.st}))));
      const {w} = chartBox(cv => histChart(cv, P), side); B.append(w);
    } else if (Q.dt === 'coloc') {
      if (!Q.coloc.length) return empty('채널 A·B를 고르고 ‘계산’을 누르면 ROI마다(없으면 사진 전체) 결과와 산점도가 나옴');
      const w = el('div', 'dkrow'); const cb = el('div', 'dkchart sq'), cv = el('canvas'); cb.append(cv); const s = el('div', 'dkside wide'); const cols = CCOL();
      if (Q.scat) s.append(scatterInfo(Q.scat));
      s.append(table(cols, sortRows(Q.coloc, cols), {sort: setSort, click: async r => { await goRow(r); }, cls: r => Q.scat && r.key === Q.scat.row.key ? 'cur' : ''}));
      w.append(cb, s); B.append(w); requestAnimationFrame(() => { cb.style.width = Math.min(B.clientWidth * 0.5, Math.max(140, B.clientHeight - 14) + 34) + 'px'; scatterChart(cv, Q.scat); });
    } else if (Q.dt === 'group') {
      const G = Q.group; if (!G) return empty('사진마다 그룹을 정하고(왼쪽 정보 칸) 측정이나 Colocalization을 한 뒤 ‘그룹 비교’를 누름');
      const r = G.res, rows = G.names.map((nm, i) => { const g = r.groups[i], c = r.comps.find(x => x.g === i); return {name: nm, n: g.n, mean: g.mean, sd: g.sd, sem: g.sem, p: i === G.ctl ? null : c ? c.p : null, mark: i === G.ctl ? tr('대조군') : c ? MARK(c.p) : '-'}; });
      const cols = [{k: 'name', l: '그룹', t: 1}, {k: 'n', l: 'n'}, {k: 'mean', l: '평균'}, {k: 'sd', l: 'SD'}, {k: 'sem', l: 'SEM'}, {k: 'p', l: 'p', f: x => x.p == null ? '-' : pfmt(x.p), t: 1}, {k: 'mark', l: '표기', t: 1}];
      const info = el('div', 'dkinfo'); info.setAttribute('data-noi18n', ''); info.textContent = groupInfo(G);
      const side = el('div'); side.append(info, table(cols, rows));
      const {w} = chartBox(cv => barChart(cv, G), side); w.lastChild.classList.add('grp'); B.append(w);
    }
  }
  function groupInfo(G) {
    const t = G.test === 'ttest' ? "Student's t-test (" + tr('양측, 대조군과 1:1') + ')' : 'ANOVA + Dunnett (' + tr('양측') + ')';
    const a = G.res.anova && G.res.anova.F != null ? ' · ANOVA F(' + G.res.anova.df1 + ', ' + G.res.anova.df2 + ') = ' + nf(G.res.anova.F, 4) + ', p = ' + pfmt(G.res.anova.p) : '';
    return (G.src === 'meas' ? tr('측정') : 'Colocalization') + ' · ' + tr(G.ml) + (G.ch ? ' · ' + G.ch : '') + (G.roi ? ' · ROI ' + G.roi : '') + ' · n = ' + (G.unit === 'img' ? tr('사진') : 'ROI') + ' · ' + t + a + ' · ** p < 0.05, *** p < 0.005';
  }
  $q('#dkClear').onclick = () => { const k = Q.dt; if (k === 'meas') Q.meas = []; else if (k === 'coloc') { Q.coloc = []; Q.scat = null; } else Q[k] = null; renderDock(); renderGroupForm(); };

  /* ---------- CSV · Excel ---------- */
  function sheet(k) {
    const T_ = s => tr(s);
    if (k === 'meas' && Q.meas.length) { const cols = MCOL(); return [cols.map(c => T_(c.l) + (c.k === 'area' ? ' (' + (Q.meas[0].unit === 'µm' ? 'µm²' : 'px') + ')' : '')), ...sortRows(Q.meas, cols).map(r => cols.map(c => c.f ? c.f(r) : r[c.k]))]; }
    if ((k === 'prof' || k === 'zprof') && Q[k]) { const P = Q[k]; return [[(k === 'prof' ? T_('선 위 거리') : P.axis === 't' ? T_('시간') : 'Z') + ' (' + P.unit + ')', ...P.series.map(s => s.name)], ...P.x.map((x, i) => [x, ...P.series.map(s => s.y[i])]), [], [T_('사진'), P.imgName], ['ROI', P.roi === '전체' ? T_('사진 전체') : P.roi]]; }
    if (k === 'hist' && Q.hist) { const out = [[T_('채널'), T_('구간 시작'), T_('구간 끝'), T_('화소 수')]]; for (const c of Q.hist.chans) c.counts.forEach((v, i) => out.push([c.name, c.edges[i], c.edges[i + 1], v])); return out; }
    if (k === 'coloc' && Q.coloc.length) { const cols = CCOL(); return [cols.map(c => T_(c.l)), ...sortRows(Q.coloc, cols).map(r => cols.map(c => c.f ? c.f(r) : r[c.k]))]; }
    if (k === 'group' && Q.group) { const G = Q.group, r = G.res; return [[T_('그룹'), 'n', T_('평균'), 'SD', 'SEM', 'p', T_('표기'), T_('값')], ...G.names.map((nm, i) => { const g = r.groups[i], c = r.comps.find(x => x.g === i); return [nm, g.n, g.mean, g.sd, g.sem, i === G.ctl ? '' : c ? c.p : '', i === G.ctl ? T_('대조군') : c ? MARK(c.p) : '-', G.vals[i].join('; ')]; }), [], [groupInfo(G)]]; }
    return null;
  }
  const SHEETS = [['meas', '측정'], ['prof', '선 프로파일'], ['zprof', 'Stack profile'], ['hist', '히스토그램'], ['coloc', 'Colocalization'], ['group', '그룹 비교']];
  const csvCell = v => { if (v == null || (typeof v === 'number' && !isFinite(v))) return ''; const s = String(v); return /[",\n\r]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s; };
  async function saveBytes(name, ext, bytes, fname) {
    const p = await T.dialog.save({title: tr(name), defaultPath: joinP(outDir || lastDir || '', fname), filters: [{name: ext.toUpperCase(), extensions: [ext]}]}); if (!p) return null;
    await T.fs.writeFile(p, bytes); return p;
  }
  $q('#dkCsv').onclick = async () => {
    const rows = sheet(Q.dt); if (!rows) return toast('저장할 결과가 없음');
    const txt = '\ufeff' + rows.map(r => r.map(csvCell).join(',')).join('\r\n') + '\r\n', nm = (SHEETS.find(s => s[0] === Q.dt) || [0, 'result'])[1];
    try { const p = await saveBytes('CSV로 저장', 'csv', new TextEncoder().encode(txt), C.safeName(tr(nm)) + '.csv'); if (p) toast('저장함: ' + p); } catch (e) { toast(errMsg(e)); }
  };
  $q('#dkXlsx').onclick = async () => {
    const sh = SHEETS.map(([k, nm]) => ({name: tr(nm), rows: sheet(k)})).filter(s => s.rows); if (!sh.length) return toast('저장할 결과가 없음');
    try { const p = await saveBytes('Excel로 저장', 'xlsx', xlsx(sh), 'Quantify.xlsx'); if (p) toast('저장함 (시트: ' + sh.length + '): ' + p); } catch (e) { toast(errMsg(e)); }
  };
  // 최소한의 .xlsx (시트마다 inline 문자열 · 숫자, 첫 줄 굵게)
  function xlsx(sheets) {
    const esc = s => String(s).replace(/[\u0000-\u0008\u000B\u000C\u000E-\u001F]/g, '').replace(/[<>&"]/g, c => ({'<': '&lt;', '>': '&gt;', '&': '&amp;', '"': '&quot;'}[c]));
    const col = i => { let s = ''; i++; while (i > 0) { const m = (i - 1) % 26; s = String.fromCharCode(65 + m) + s; i = Math.floor((i - 1) / 26); } return s; };
    const used = new Set(), names = sheets.map(s => { let b = String(s.name).replace(/[\[\]:*?/\\]/g, ' ').slice(0, 31) || 'Sheet', n = b, k = 2; while (used.has(n.toLowerCase())) n = b.slice(0, 28) + ' ' + k++; used.add(n.toLowerCase()); return n; });
    const X = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n', enc = new TextEncoder(), files = [];
    const add = (name, s) => files.push({name, data: enc.encode(X + s)});
    add('[Content_Types].xml', '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>' + sheets.map((s, i) => '<Override PartName="/xl/worksheets/sheet' + (i + 1) + '.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>').join('') + '</Types>');
    add('_rels/.rels', '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>');
    add('xl/workbook.xml', '<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>' + names.map((n, i) => '<sheet name="' + esc(n) + '" sheetId="' + (i + 1) + '" r:id="rId' + (i + 1) + '"/>').join('') + '</sheets></workbook>');
    add('xl/_rels/workbook.xml.rels', '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">' + sheets.map((s, i) => '<Relationship Id="rId' + (i + 1) + '" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet' + (i + 1) + '.xml"/>').join('') + '<Relationship Id="rId' + (sheets.length + 1) + '" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>');
    add('xl/styles.xml', '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>');
    sheets.forEach((s, si) => {
      const body = s.rows.map((r, ri) => '<row r="' + (ri + 1) + '">' + r.map((v, ci) => { const ref = col(ci) + (ri + 1), st = ri === 0 ? ' s="1"' : ''; if (v == null || v === '' || (typeof v === 'number' && !isFinite(v))) return ''; if (typeof v === 'number') return '<c r="' + ref + '"' + st + '><v>' + v + '</v></c>'; return '<c r="' + ref + '" t="inlineStr"' + st + '><is><t xml:space="preserve">' + esc(v) + '</t></is></c>'; }).join('') + '</row>').join('');
      add('xl/worksheets/sheet' + (si + 1) + '.xml', '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><sheetData>' + body + '</sheetData></worksheet>');
    });
    return zipBytes(files);
  }
  function zipBytes(files) {   // 압축하지 않는 zip (app.html의 makeZip과 같은 형식, 바이트로)
    const parts = [], cen = []; let off = 0; const enc = new TextEncoder(), dt = new Date(), time = (dt.getHours() << 11) | (dt.getMinutes() << 5) | (dt.getSeconds() >> 1), date = ((dt.getFullYear() - 1980) << 9) | ((dt.getMonth() + 1) << 5) | dt.getDate();
    for (const f of files) {
      const nm = enc.encode(f.name), crc = crc32(f.data), n = f.data.length, h = new DataView(new ArrayBuffer(30));
      h.setUint32(0, 0x04034b50, true); h.setUint16(4, 20, true); h.setUint16(6, 0x0800, true); h.setUint16(10, time, true); h.setUint16(12, date, true); h.setUint32(14, crc, true); h.setUint32(18, n, true); h.setUint32(22, n, true); h.setUint16(26, nm.length, true);
      parts.push(new Uint8Array(h.buffer), nm, f.data);
      const c = new DataView(new ArrayBuffer(46)); c.setUint32(0, 0x02014b50, true); c.setUint16(4, 20, true); c.setUint16(6, 20, true); c.setUint16(8, 0x0800, true); c.setUint16(12, time, true); c.setUint16(14, date, true); c.setUint32(16, crc, true); c.setUint32(20, n, true); c.setUint32(24, n, true); c.setUint16(28, nm.length, true); c.setUint32(42, off, true);
      cen.push(new Uint8Array(c.buffer), nm); off += 30 + nm.length + n;
    }
    const cs = cen.reduce((a, b) => a + b.length, 0), e = new DataView(new ArrayBuffer(22)); e.setUint32(0, 0x06054b50, true); e.setUint16(8, files.length, true); e.setUint16(10, files.length, true); e.setUint32(12, cs, true); e.setUint32(16, off, true);
    const all = [...parts, ...cen, new Uint8Array(e.buffer)], out = new Uint8Array(all.reduce((a, b) => a + b.length, 0)); let p = 0; for (const a of all) { out.set(a, p); p += a.length; } return out;
  }

  /* ---------- 앱과 연결 ---------- */
  function refreshPane() {
    const n = curN(); const d = n ? n.meta.dims : {z: 1, t: 1, c: 1};
    $q('#qAxisRow').classList.toggle('hide', !(d.z > 1 && d.t > 1)); $q('#qRangeRow').classList.toggle('hide', !(d.z > 1));
    chanSel('qCa', n, 0); chanSel('qCb', n, 1); renderRois(); renderGroupForm();
    pane.querySelectorAll('button').forEach(b => { if (!b.closest('.qtools')) b.disabled = !n; });
  }
  window.__anaQ = {
    overlay, down: H.down, move: H.move, up: H.up, dbl: H.dbl, key: H.key, ctx: H.ctx,
    onSelect(n) { Q.drawing = null; Q.drag = null; if (n && !(n.rois || []).some(r => r.uid === Q.selRoi)) Q.selRoi = null; refreshPane(); if (C.atab() === 'quant') renderDock(); },
    onTab(t) { const on = t === 'quant'; dock.classList.toggle('hide', !on); dock.classList.toggle('min', !Q.open); cursor(); if (!on) { Q.drawing = null; C.wrapA.dataset.qc = ''; } else { refreshPane(); renderDock(); } window.dispatchEvent(new Event('resize')); },
    onRemove() { renderGroupForm(); },
    onGroups() { renderGroupForm(); if (C.atab() === 'quant' && (Q.dt === 'meas' || Q.dt === 'coloc')) renderDock(); },
    onPlane() {}, onProg() {}, onBusy(on) { C.sec.classList.toggle('qbusy', !!on); },
    drop(ps) { if (ps.length && ps.every(p => /\.json$/i.test(p))) { loadRoiFiles(ps); return true; } return false; },
    save(keyOf) { const m = r => ({...r, img: keyOf.get(r.img) || 0}); return {meas: Q.meas.map(m), coloc: Q.coloc.map(m)}; },
    load(q, idOf) { Q.meas = []; Q.coloc = []; Q.scat = null; Q.prof = Q.zprof = Q.hist = Q.group = null; if (q) { const m = r => ({...r, img: idOf.get(r.img) || 0, key: String(r.key || '').replace(/^\d+/, idOf.get(r.img) || 0)}); Q.meas = (q.meas || []).map(m); Q.coloc = (q.coloc || []).map(m); } renderGroupForm(); },
  };
  window.__quant = {Q, measure, profile, zprofile, histo, colocRun, groupRun, setTool, addRoi, xlsx, sheet, loadRoiFiles, renderDock, thrSel, rangeSel, gsrcSel, gunitSel, gtestSel, gmet: () => gmetSel};
  setTool('sel'); renderGroupForm(); refreshPane(); dock.classList.toggle('min', !Q.open); $q('#dkMin').textContent = Q.open ? '▾' : '▴';
})();
