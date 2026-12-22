/* ===== 정량(Quantify): ROI · 측정 · 선 프로파일 · Stack profile · 히스토그램 · Colocalization · 그룹 비교 · CSV/Excel =====
   계산은 앱의 Rust 엔진(measure·profile·zprofile·hist·coloc·groupstat). 이 파일은 화면(ROI 그리기·표·그래프·저장) */
(() => {
  const C = window.__anaCore; if (!C) return;
  const {AN, aj, el, tip, mkSel, ctxMenu, nf, nv, errMsg, node, curN} = C;
  const $q = s => C.sec.querySelector(s);
  const PAL = ['#ffd400', '#00e5ff', '#ff4fd8', '#7cff4f', '#ff8a00', '#5b8cff', '#ff5757', '#c7ff3d'];
  const TYPE = {rect: '사각형', ellipse: '타원', poly: '다각형', free: '자유곡선', multi: '여러 조각', line: '직선', polyline: '꺾은선', all: '사진 전체'};
  const isLine = r => r && (r.type === 'line' || r.type === 'polyline');
  const AUTO = /^ROI \d+$/;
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
    polyline: '<svg viewBox="0 0 24 24"><path d="M3 18l6-9 5 6 7-10"/><circle cx="3" cy="18" r="1.8"/></svg>',
  };
  const TOOLTIP = {sel: '선택·이동: ROI를 눌러 고르고 끌어 옮김. 고른 ROI의 손잡이로 크기를 바꿈. 빈 곳을 끌면 사진을 옮김. Delete: 지우기', rect: '사각형 (Shift: 정사각형)', ellipse: '타원 (Shift: 원)', poly: '다각형: 눌러서 꼭짓점 추가, 첫 점을 누르거나 더블클릭·Enter로 닫기, Backspace: 마지막 점 빼기, Esc: 취소', free: '자유곡선: 누른 채로 그림', line: '직선: Line profile용 (Shift: 0°·45°·90°)', polyline: '꺾은선: Line profile용. 눌러서 점 추가, 더블클릭·Enter로 끝내기, Backspace: 마지막 점 빼기, Esc: 취소'};
  const pane = $q('#aQuant');
  pane.innerHTML = `
    <div class="tabs qtabs" role="tablist" aria-label="정량 항목"><button role="tab" data-qs="roi">ROI</button><button role="tab" data-qs="meas">측정</button><button role="tab" data-qs="prof">Profile · Histogram</button><button role="tab" data-qs="coloc">Colocalization</button><button role="tab" data-qs="group">그룹 비교</button></div>
    <div class="qsec" data-qs="roi">
      <div class="qtools" id="qTools" role="toolbar" aria-label="ROI 도구"></div>
      <div class="qauto hide" id="qAuto">
        <div class="btns"><button data-ap="tissue" data-tip="조직 단면처럼 큰 영역의 윤곽: 많이 부드럽게 하고 작은 것은 뺌">조직 윤곽</button><button data-ap="cell" data-tip="세포·핵 하나하나: 조금만 부드럽게 하고 아주 작은 점만 뺌">세포·핵</button></div>
        <div class="row"><label>채널</label><select id="qAc" data-noi18n></select></div>
        <div class="row"><label>임계값</label><div id="qAmBox"></div></div>
        <div class="row"><label data-tip="Gaussian σ (px): 클수록 윤곽이 부드럽고 가까운 신호가 하나로 합쳐짐">윤곽 부드럽게 (px)</label><input type="number" id="qAs" min="0" max="300" step="0.5" value="1"></div>
        <div class="row"><label data-tip="이보다 작은 영역은 뺌">최소 크기 <span class="qau"></span></label><input type="number" id="qAmin" min="0" step="any" value="15"></div>
        <div class="row"><label data-tip="이보다 큰 영역은 뺌 (0 = 제한 없음)">최대 크기 <span class="qau"></span></label><input type="number" id="qAmax" min="0" step="any" value="0"></div>
        <label class="chk"><input type="checkbox" id="qAfill" checked> 구멍 메우기</label>
        <label class="chk" data-tip="밝은 바탕에 어두운 대상 (명시야 등)"><input type="checkbox" id="qAdark"> 어두운 영역</label>
        <label class="chk"><input type="checkbox" id="qAborder"> 가장자리에 닿은 것 빼기</label>
        <p class="note" id="qAinfo" data-noi18n></p>
        <div class="btns"><button id="qAprev" data-tip="찾은 윤곽을 점선으로 보여 줌 (ROI는 아직 만들지 않음)">미리 보기</button><button class="go" id="qAadd" data-noi18n></button></div>
      </div>
      <div class="qrois" id="qRois"></div>
      <p class="note">목록에서 ROI를 끌어다 다른 ROI 위에 놓으면 하나로 합쳐짐 (떨어져 있으면 여러 조각인 ROI 하나). Ctrl+Z로 되돌림</p>
      <div class="btns"><button id="qCopy" data-tip="이 사진의 ROI를 목록에서 함께 고른 사진에 똑같이 넣음 (고른 사진에 있던 ROI는 바뀜)">고른 사진에 복사</button><button id="qSaveR" data-tip="이 사진의 ROI를 파일(.json)로 저장">저장</button><button id="qLoadR" data-tip="ROI 파일(.json)을 이 사진에 불러옴">불러오기</button><button id="qClearR" data-noi18n data-tip="고른 사진의 ROI를 모두 지움"></button></div>
    </div>
    <div class="qsec" data-qs="meas">
      <label class="chk" data-tip="포화 화소(형식의 최댓값, 예: 12-bit 4095)를 측정에서 뺌. 뺀 화소 수는 표에 남음"><input type="checkbox" id="qExcl"> 포화 화소 제외</label>
      <div class="btns"><button class="go" id="qMeas" data-noi18n data-tip="ROI마다·채널마다 면적·평균·SD·최소·최대·중앙값·합을 구함. ROI가 없으면 사진 전체. 지금 보이는 Z·T·타일 면. 여러 장을 고르면 사진마다 그 사진의 ROI로 측정"></button></div>
    </div>
    <div class="qsec" data-qs="prof">
      <div class="row"><label data-tip="선 ROI의 굵기: 수직 방향으로 이만큼 평균">선 굵기 (px)</label><input type="number" id="qWidth" min="1" max="200" step="1" value="1"></div>
      <div class="row" id="qAxisRow"><label>Stack 축</label><select id="qAxis"><option value="z">Z</option><option value="t">시간</option></select></div>
      <div class="row"><label data-tip="Histogram 구간 수 (정수 형식은 정수 폭으로 맞춤)">구간 수</label><input type="number" id="qBins" min="2" max="4096" step="1" value="256"></div>
      <div class="btns"><button id="qProf" data-noi18n data-tip="선 ROI(직선·꺾은선)마다 채널별 값. 고른 선 ROI가 있으면 그것만"></button><button id="qZprof" data-noi18n data-tip="고른 ROI(없으면 사진 전체)의 평균을 Z 또는 시간을 따라"></button><button id="qHist" data-noi18n data-tip="고른 ROI(없으면 사진 전체)의 채널별 Histogram"></button></div>
    </div>
    <div class="qsec" data-qs="coloc">
      <div class="row"><label>채널 A</label><select id="qCa" data-noi18n></select></div>
      <div class="row"><label>채널 B</label><select id="qCb" data-noi18n></select></div>
      <div class="row"><label data-tip="Manders M1·M2와 Colocalization rate에 쓰는 임계값">임계값</label><div id="qThrBox"></div></div>
      <div class="row hide" id="qThrMan"><label>A · B 값</label><div class="pair"><input type="number" id="qTa" step="any" placeholder="A" data-tip="채널 A 임계값: 이 값보다 크면 신호 (계산 기준이 보이는 사진이면 min을 0으로 본 값)"><input type="number" id="qTb" step="any" placeholder="B" data-tip="채널 B 임계값: 이 값보다 크면 신호 (계산 기준이 보이는 사진이면 min을 0으로 본 값)"></div></div>
      <div class="row" id="qRangeRow"><label>범위</label><div id="qRangeBox"></div></div>
      <label class="chk" data-tip="두 채널 중 하나라도 포화된 화소는 빼고 계산 (권장)"><input type="checkbox" id="qCExcl" checked> 포화 화소 제외</label>
      <div class="btns"><button class="go" id="qColoc" data-noi18n data-tip="ROI마다(없으면 사진 전체) Pearson·Manders M1/M2·Overlap coefficient·Colocalization rate·면적을 구하고 Scatter plot을 그림. 여러 장을 고르면 사진마다 계산 (채널은 같은 형광끼리 맞춤)"></button></div>
    </div>
    <div class="qsec" data-qs="group">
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
  // 하위 탭: 누른 항목의 창만 보이고, 아래 결과 창도 그 결과로
  let qs = 'roi'; try { qs = localStorage.getItem('ana.qtab') || 'roi'; } catch (e) {}
  function setQs(k, dock = true) {
    if (!pane.querySelector('.qsec[data-qs="' + k + '"]')) k = 'roi'; qs = k;
    pane.querySelectorAll('.qtabs button').forEach(b => b.setAttribute('aria-selected', b.dataset.qs === k ? 'true' : 'false'));
    pane.querySelectorAll('.qsec[data-qs]').forEach(x => x.classList.toggle('hide', x.dataset.qs !== k));
    try { localStorage.setItem('ana.qtab', k); } catch (e) {}
    if (k !== 'roi' && !$q('#qAuto').classList.contains('hide')) toggleAuto(false);
    const dt = k === 'prof' ? (['prof', 'zprof', 'hist'].includes(Q.dt) ? Q.dt : 'prof') : {meas: 'meas', coloc: 'coloc', group: 'group'}[k];
    if (dock && dt && Q.dt !== dt) { Q.dt = dt; Q.sortCol = null; renderDock(); }
  }
  pane.querySelectorAll('.qtabs button').forEach(b => b.onclick = () => setQs(b.dataset.qs));
  setQs(qs, false);
  const tools = $q('#qTools');
  for (const k of ['sel', 'rect', 'ellipse', 'poly', 'free', 'line', 'polyline']) { const b = el('button', 'qt-' + k); b.dataset.tool = k; b.innerHTML = ICO[k]; b.setAttribute('aria-label', TYPE[k] || '선택·이동'); tip(b, TOOLTIP[k]); b.onclick = () => setTool(k); tools.append(b); }
  { const b = el('button', 'qt-auto', 'AUTO'); b.id = 'qAutoBtn'; b.setAttribute('aria-pressed', 'false'); tip(b, 'AUTO ROI: 신호가 있는 곳을 찾아 ROI를 자동으로 만듦 (조직 윤곽이나 세포·핵 하나하나)'); b.onclick = () => toggleAuto(); tools.append(b); }
  const thrSel = mkSel([['costes', 'Costes 자동', 'Costes et al. (2004)처럼 두 채널 임계값을 자동으로 정함 (Fiji Coloc 2와 같은 방식): 임계값보다 낮은 화소끼리의 상관이 0이 되는 곳'], ['manual', '직접 입력', '채널마다 임계값을 직접 넣음'], ['none', '없음', '임계값 0: 값이 0보다 크면 신호로 봄 (계산 기준이 보이는 사진이면 min보다 밝아 화면에 보이는 곳 전부)']], 'costes', v => $q('#qThrMan').classList.toggle('hide', v !== 'manual'));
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
    <div class="dkh"><div class="dktabs" role="tablist"><button data-dt="meas">측정</button><button data-dt="prof">Line profile</button><button data-dt="zprof">Stack profile</button><button data-dt="hist">Histogram</button><button data-dt="coloc">Colocalization</button><button data-dt="group">그룹 비교</button></div>
    <span class="sp"></span><span id="dkOpts"></span><button id="dkCsv" data-tip="이 표를 CSV로 저장">CSV</button><button id="dkXlsx" data-tip="모든 결과를 시트별로 Excel(.xlsx) 파일 하나에 저장">Excel</button><button id="dkClear" data-tip="이 결과 지우기">지우기</button><button id="dkMin" aria-label="결과 창 접기" data-tip="결과 창 접기·펴기">▾</button></div>
    <div class="dkb" id="dkB"></div>`;
  dock.style.setProperty('--dkh', Q.h + 'px');

  /* ---------- ROI 기본 ---------- */
  const ensure = n => { if (!n.rois) n.rois = []; for (const r of n.rois) if (!r.uid) r.uid = Q.uid++; if (!n.roiSeq) n.roiSeq = n.rois.length; return n.rois; };
  const roiJson = r => r.type === 'rect' || r.type === 'ellipse' ? {type: r.type, x: r.x, y: r.y, w: r.w, h: r.h} : r.type === 'multi' ? {type: 'multi', parts: r.parts} : {type: r.type, pts: r.pts};
  const clone = r => JSON.parse(JSON.stringify(r));
  const r2 = v => Math.round(v * 100) / 100;
  function bbox(r) { if (r.parts) { const bs = r.parts.map(p => bbox({pts: p})); return {x0: Math.min(...bs.map(b => b.x0)), y0: Math.min(...bs.map(b => b.y0)), x1: Math.max(...bs.map(b => b.x1)), y1: Math.max(...bs.map(b => b.y1))}; } if (r.pts) { let a = Infinity, b = Infinity, c = -Infinity, d = -Infinity; for (const [x, y] of r.pts) { a = Math.min(a, x); b = Math.min(b, y); c = Math.max(c, x); d = Math.max(d, y); } return {x0: a, y0: b, x1: c, y1: d}; } return {x0: r.x, y0: r.y, x1: r.x + r.w, y1: r.y + r.h}; }
  const polyArea = p => { let s = 0; for (let i = 0; i < p.length; i++) { const [x1, y1] = p[i], [x2, y2] = p[(i + 1) % p.length]; s += x1 * y2 - x2 * y1; } return Math.abs(s) / 2; };
  const geomArea = r => r.type === 'rect' ? r.w * r.h : r.type === 'ellipse' ? Math.PI * r.w * r.h / 4 : isLine(r) ? 0 : r.type === 'multi' ? r.parts.reduce((s, p) => s + polyArea(p), 0) : polyArea(r.pts);
  const pathLen = (p, closed) => { let L = 0; for (let i = 1; i < p.length; i++) L += Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]); if (closed && p.length > 2) L += Math.hypot(p[0][0] - p[p.length - 1][0], p[0][1] - p[p.length - 1][1]); return L; };
  const lineLen = r => isLine(r) ? pathLen(r.type === 'line' ? r.pts.slice(0, 2) : r.pts) : 0;
  const perim = r => r.type === 'rect' ? 2 * (r.w + r.h) : r.type === 'ellipse' ? (() => { const a = r.w / 2, b = r.h / 2, hh = ((a - b) / (a + b || 1)) ** 2; return Math.PI * (a + b) * (1 + 3 * hh / (10 + Math.sqrt(4 - 3 * hh))); })() : isLine(r) ? 0 : r.type === 'multi' ? r.parts.reduce((s, p) => s + pathLen(p, true), 0) : pathLen(r.pts, true);
  function sizeTxt(r, n) {
    const s = n.meta.sx > 0 ? n.meta.sx : 0;
    if (isLine(r)) return s ? nf(lineLen(r) * s, 3) + ' µm' : nf(lineLen(r), 3) + ' px';
    return s ? nf(geomArea(r) * s * (n.meta.sy || s), 3) + ' µm²' : nf(geomArea(r), 3) + ' px²';
  }
  /* 목록에서 여러 장을 고른 상태: 계산은 고른 사진 모두, ROI 그리기·옮기기·이름·지우기도 짝(lk)이 있는 사진에 함께 */
  const many = () => { const a = C.selIds(), n = curN(); return a.length ? a : n ? [n.id] : []; };
  const peers = n => AN.sel.size > 1 && n && AN.sel.has(n.id) ? C.selIds().filter(i => i !== n.id).map(node).filter(Boolean) : [];
  const GEO = ['x', 'y', 'w', 'h', 'pts', 'parts'];
  const lkNew = () => 'k' + Date.now().toString(36) + (Q.uid++).toString(36);
  const linked = (x, r) => r && r.lk ? ensure(x).find(q => q.lk === r.lk) || null : null;
  const peerRoi = (x, r) => linked(x, r) || ensure(x).find(q => q.name === r.name && isLine(q) === isLine(r)) || null;   // 다른 사진에서 같은 ROI (짝, 없으면 같은 이름)
  const inImg = (r, x) => { const b = bbox(r), d = x.meta.dims; return b.x1 > 0 && b.y1 > 0 && b.x0 < d.x && b.y0 < d.y; };
  function syncGeo(n, r) { for (const x of peers(n)) { const q = linked(x, r); if (!q) continue; for (const k of GEO) delete q[k]; Object.assign(q, clone(roiJson(r))); } }
  const selRoi = n => n && n.rois ? n.rois.find(r => r.uid === Q.selRoi) || null : null;
  // 자동 이름(ROI 1, ROI 2 …)은 빈 번호 없이 1부터 차례로. 직접 바꾼 이름은 그대로
  function renumber(n) { let k = 0; for (const r of n.rois) if (AUTO.test(r.name)) r.name = 'ROI ' + (++k); n.roiSeq = k; }
  function freeCol(n) { const used = new Set(n.rois.map(r => r.col)); return PAL.find(c => !used.has(c)) || PAL[n.rois.length % PAL.length]; }
  function addRoi(n, type, geo, opt = {}) { ensure(n); renumber(n); const r = {uid: Q.uid++, name: opt.name || 'ROI ' + (n.roiSeq + 1), type, col: opt.col || freeCol(n), ...geo}; n.rois.push(r); renumber(n);
    if (!opt.quiet) { const P = peers(n).filter(x => inImg(r, x)); if (P.length) { r.lk = lkNew(); for (const x of P) { ensure(x); renumber(x); x.rois.push({...clone(r), uid: Q.uid++, name: 'ROI ' + (x.roiSeq + 1)}); renumber(x); } } Q.selRoi = r.uid; changed(); }
    return r; }
  function delRoi(n, uid) { const d = n.rois.find(r => r.uid === uid); for (const x of peers(n)) { const q = linked(x, d); if (q) { x.rois = x.rois.filter(r => r !== q); renumber(x); } } n.rois = n.rois.filter(r => r.uid !== uid); if (Q.selRoi === uid) Q.selRoi = null; renumber(n); changed(); }
  // 이름 바꾸기 창 (그림 편집의 사진 정보 창과 같은 모양)
  const RB = el('div', 'memobox hide'); RB.id = 'qRnBox'; RB.setAttribute('role', 'dialog'); RB.setAttribute('aria-label', 'ROI 이름');
  RB.innerHTML = '<h3>ROI 이름</h3><input type="text" id="qRnIn" aria-label="ROI 이름"><div class="btns"><button class="pri" id="qRnOk">저장</button><span class="sp"></span><button id="qRnNo">취소</button></div><p>Enter: 저장 · Esc: 취소 · ‘ROI 숫자’ 이름은 번호가 자동으로 채워짐</p>';
  document.body.append(RB);
  let rnT = null;
  function renameRoi(r, x, y) {
    rnT = r; const n = curN(); if (n) setSel(r.uid); $('#qRnIn').value = r.name; RB.classList.remove('hide');
    const b = C.wrapA.getBoundingClientRect(), w = RB.offsetWidth, h = RB.offsetHeight; x = x ?? b.left + b.width / 2 - w / 2; y = y ?? b.top + 60;
    RB.style.left = Math.min(Math.max(8, x), window.innerWidth - w - 8) + 'px'; RB.style.top = Math.min(Math.max(8, y), window.innerHeight - h - 8) + 'px'; $('#qRnIn').focus(); $('#qRnIn').select();
  }
  function closeRn(save) { const r = rnT; if (!r) return; rnT = null; RB.classList.add('hide'); const v = $('#qRnIn').value.trim(); if (save && v && v !== r.name) { r.name = v; const n = curN(); if (n && n.rois.includes(r)) { renumber(n); for (const x of peers(n)) { const q = linked(x, r); if (q) { q.name = v; renumber(x); } } } changed(); } }
  $('#qRnOk').onclick = () => closeRn(true); $('#qRnNo').onclick = () => closeRn(false);
  $('#qRnIn').addEventListener('keydown', e => { e.stopPropagation(); if (e.key === 'Escape') { e.preventDefault(); closeRn(false); } else if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); closeRn(true); } });
  document.addEventListener('pointerdown', e => { if (rnT && !e.target.closest('#qRnBox')) closeRn(true); }, true);
  function roiInfo() {
    const n = curN(), r = selRoi(n), o = $('#aRoiInfo'); if (!o) return; if (!n || !r) { o.textContent = ''; return; }
    const s = n.meta.sx > 0 ? n.meta.sx : 0, L = v => s ? nf(v * s, 4) + ' µm' : nf(v, 4) + ' px';
    o.textContent = r.name + ' · ' + tr(TYPE[r.type]) + ' · ' + (isLine(r) ? tr('길이') + ' ' + L(lineLen(r)) : tr('면적') + ' ' + sizeTxt(r, n) + ' · ' + tr('둘레') + ' ' + L(perim(r)));
  }
  function changed() { renderRois(); C.renderTree(); C.repaint(); roiInfo(); C.commit(); }
  function setSel(uid) { Q.selRoi = uid; renderRois(); C.repaint(); roiInfo(); }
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
    else if (r.type === 'multi') for (const p of r.parts) { p.forEach(([x, y], i) => i ? g.lineTo(M.x(x), M.y(y)) : g.moveTo(M.x(x), M.y(y))); g.closePath(); }
    else { r.pts.forEach(([x, y], i) => i ? g.lineTo(M.x(x), M.y(y)) : g.moveTo(M.x(x), M.y(y))); if (!isLine(r) && !r.open) g.closePath(); }
  }
  function handles(r) {
    if (r.type === 'rect' || r.type === 'ellipse') { const b = bbox(r); return [[b.x0, b.y0], [b.x1, b.y0], [b.x1, b.y1], [b.x0, b.y1]]; }
    if (isLine(r) || r.type === 'poly') return r.pts;
    return [];
  }
  function overlay(g, M) {
    const n = curN(); if (!n) return; ensure(n); const d = M.dpr;
    g.save(); g.lineJoin = 'round';
    for (const r of n.rois) {
      const sel = r.uid === Q.selRoi;
      rpath(g, M, r); g.strokeStyle = 'rgba(0,0,0,.65)'; g.lineWidth = 3.4 * d; g.stroke(); g.strokeStyle = r.col; g.lineWidth = (sel ? 2.2 : 1.4) * d; g.stroke();
      if (sel && !isLine(r)) { g.globalAlpha = 0.14; g.fillStyle = r.col; g.fill(); g.globalAlpha = 1; }
      if (isLine(r)) { const [x, y] = r.pts[0]; g.beginPath(); g.arc(M.x(x), M.y(y), 3.2 * d, 0, 2 * Math.PI); g.fillStyle = r.col; g.fill(); }
      const b = bbox(r), lx = M.x(isLine(r) ? r.pts[0][0] : b.x0), ly = M.y(isLine(r) ? r.pts[0][1] : b.y0) - 5 * d;
      g.font = (sel ? '600 ' : '') + (11.5 * d) + 'px system-ui,sans-serif'; const tw = g.measureText(r.name).width;
      g.fillStyle = 'rgba(0,0,0,.6)'; g.fillRect(lx - 2 * d, ly - 12 * d, tw + 4 * d, 15 * d); g.fillStyle = r.col; g.fillText(r.name, lx, ly);
      if (sel && C.atab() === 'quant') for (const [x, y] of handles(r)) { g.fillStyle = '#fff'; g.strokeStyle = '#111'; g.lineWidth = 1.2 * d; g.fillRect(M.x(x) - 4 * d, M.y(y) - 4 * d, 8 * d, 8 * d); g.strokeRect(M.x(x) - 4 * d, M.y(y) - 4 * d, 8 * d, 8 * d); }
    }
    const dr = Q.drawing;
    if (dr) {
      let r = null;
      if (dr.type === 'poly' || dr.type === 'free' || dr.type === 'polyline') r = {type: dr.type, pts: dr.pts, open: dr.type === 'poly'};
      else if (dr.type === 'line') r = {type: 'line', pts: [[dr.x0, dr.y0], [dr.x1, dr.y1]]};
      else r = {type: dr.type, x: Math.min(dr.x0, dr.x1), y: Math.min(dr.y0, dr.y1), w: Math.abs(dr.x1 - dr.x0), h: Math.abs(dr.y1 - dr.y0)};
      rpath(g, M, r); g.setLineDash([5 * d, 4 * d]); g.strokeStyle = '#000'; g.lineWidth = 3 * d; g.stroke(); g.strokeStyle = '#fff'; g.lineWidth = 1.5 * d; g.stroke(); g.setLineDash([]);
      if (dr.type === 'poly') { const [x, y] = dr.pts[0]; g.beginPath(); g.arc(M.x(x), M.y(y), 5 * d, 0, 2 * Math.PI); g.strokeStyle = '#fff'; g.stroke(); }
    }
    // AUTO ROI 미리 보기 (점선)
    const ap = Q.autoPrev; if (ap && ap.img === n.id) { g.setLineDash([4 * d, 3 * d]); g.lineWidth = 1.4 * d; g.strokeStyle = '#7cff4f'; for (const q of ap.rois) { g.beginPath(); q.pts.forEach(([x, y], i) => i ? g.lineTo(M.x(x), M.y(y)) : g.moveTo(M.x(x), M.y(y))); g.closePath(); g.stroke(); } g.setLineDash([]); }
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
      else if (isLine(r)) { if (r.pts.some((p, i) => i > 0 && segD(x, y, r.pts[i - 1], p) <= tl)) return r; }
      else if (r.type === 'multi') { if (r.parts.some(q => inPoly(q, x, y) || q.some((p, i) => segD(x, y, p, q[(i + 1) % q.length]) <= tl))) return r; }
      else if (inPoly(r.pts, x, y) || r.pts.some((p, i) => segD(x, y, p, r.pts[(i + 1) % r.pts.length]) <= tl)) return r;
    }
    return null;
  }
  // ROI 목록에서 r을 t 위에 놓음 → t 하나로 합침 (함께 고른 사진에 짝이 있으면 그 사진에서도)
  async function mergeOne(n, t, r) {
    const o = await aj('roi_union', {id: n.id, rois: [roiJson(t), roiJson(r)]}); if (!o.n) throw new Error(tr('합칠 영역이 없음'));
    for (const k of GEO) delete t[k];
    if (o.n === 1) { t.type = 'poly'; t.pts = o.parts[0]; } else { t.type = 'multi'; t.parts = o.parts; }
    n.rois = n.rois.filter(q => q !== r); renumber(n); return o.n;
  }
  async function mergeRois(n, t, r) {
    if (Q.merging) return; Q.merging = true;
    try {
      const P = peers(n).map(x => [x, linked(x, t), linked(x, r)]).filter(p => p[1] && p[2]), k = await mergeOne(n, t, r);
      for (const [x, a, b] of P) try { await mergeOne(x, a, b); } catch (e) {}
      Q.selRoi = t.uid; changed();
      toast(tr('ROI를 합침') + ': ' + t.name + (k > 1 ? ' (' + tr('조각') + ' ' + k + ')' : '') + ' · ' + tr('되돌리기') + ': Ctrl+Z');
    } catch (e) { changed(); toast(errMsg(e)); }
    Q.merging = false;
  }
  const hitHandle = (r, x, y, tl) => { const hs = handles(r); for (let i = 0; i < hs.length; i++) if (Math.abs(hs[i][0] - x) <= tl && Math.abs(hs[i][1] - y) <= tl) return i; return null; };
  function snapLine(x0, y0, x1, y1) { const a = Math.atan2(y1 - y0, x1 - x0), L = Math.hypot(x1 - x0, y1 - y0), s = Math.round(a / (Math.PI / 4)) * Math.PI / 4; return [x0 + L * Math.cos(s), y0 + L * Math.sin(s)]; }
  function applyDrag(x, y, shift) {
    const D = Q.drag, r = D.r, o = D.orig, dx = x - D.x0, dy = y - D.y0;
    if (D.kind === 'move') { if (r.parts) r.parts = o.parts.map(q => q.map(([a, b]) => [r2(a + dx), r2(b + dy)])); else if (r.pts) r.pts = o.pts.map(([a, b]) => [r2(a + dx), r2(b + dy)]); else { r.x = Math.round(o.x + dx); r.y = Math.round(o.y + dy); } return; }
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
    const d = Q.drawing; if (!d || (d.type !== 'poly' && d.type !== 'polyline')) return; const p = d.pts.slice(0, -1);
    if (d.type === 'polyline') { const u = p.filter((q, i) => i === 0 || Math.hypot(q[0] - p[i - 1][0], q[1] - p[i - 1][1]) > 1e-6); Q.drawing = null; if (u.length >= 2 && pathLen(u) * AN.v.s >= 3) addRoi(curN(), 'polyline', {pts: u.map(([x, y]) => [r2(x), r2(y)])}); else C.repaint(); return; }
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
      if (Q.tool === 'poly' || Q.tool === 'polyline') {
        if (!Q.drawing) Q.drawing = {type: Q.tool, pts: [[x, y], [x, y]]};
        else { const p = Q.drawing.pts, f = p[0]; if (Q.tool === 'poly' && p.length > 3 && Math.hypot(x - f[0], y - f[1]) * AN.v.s < 9) { finishPoly(); return true; } p[p.length - 1] = [x, y]; p.push([x, y]); }
        C.repaint(); return true;
      }
      Q.drawing = {type: Q.tool, x0: x, y0: y, x1: x, y1: y, pts: Q.tool === 'free' ? [[x, y]] : null}; return true;
    },
    move(e, x, y) {
      const n = curN(); if (!n) return false;
      if (Q.drag) {
        applyDrag(x, y, e.shiftKey); C.repaint(); return true;
      }
      const d = Q.drawing;
      if (d) {
        if (d.type === 'poly' || d.type === 'polyline') d.pts[d.pts.length - 1] = [x, y];
        else if (d.type === 'free') { const l = d.pts[d.pts.length - 1]; if (Math.hypot(x - l[0], y - l[1]) * AN.v.s >= 2) d.pts.push([x, y]); }
        else if (d.type === 'line') { [d.x1, d.y1] = e.shiftKey ? snapLine(d.x0, d.y0, x, y) : [x, y]; }
        else { d.x1 = x; d.y1 = y; if (e.shiftKey) { const s = Math.max(Math.abs(x - d.x0), Math.abs(y - d.y0)); d.x1 = d.x0 + Math.sign(x - d.x0 || 1) * s; d.y1 = d.y0 + Math.sign(y - d.y0 || 1) * s; } }
        C.repaint(); return true;
      }
      if (Q.tool === 'sel') { ensure(n); const s = selRoi(n); C.wrapA.dataset.qc = s && hitHandle(s, x, y, tol(7)) != null ? 'h' : hitRoi(n, x, y, tol(5)) ? 'm' : ''; }
      return false;
    },
    up(e, x, y) {
      if (Q.drag) {
        const D = Q.drag; Q.drag = null; const n = curN(); if (n) syncGeo(n, D.r);
        changed(); return true;
      }
      const d = Q.drawing; if (!d || d.type === 'poly' || d.type === 'polyline') return !!d;
      Q.drawing = null; const n = curN(), s = AN.v.s;
      if (d.type === 'free') { if (d.pts.length >= 3 && polyArea(d.pts) * s * s >= 16) addRoi(n, 'free', {pts: simplify(d.pts)}); else C.repaint(); }
      else if (d.type === 'line') { if (Math.hypot(d.x1 - d.x0, d.y1 - d.y0) * s >= 3) addRoi(n, 'line', {pts: [[r2(d.x0), r2(d.y0)], [r2(d.x1), r2(d.y1)]]}); else C.repaint(); }
      else { const x0 = Math.round(Math.min(d.x0, d.x1)), y0 = Math.round(Math.min(d.y0, d.y1)), x1 = Math.round(Math.max(d.x0, d.x1)), y1 = Math.round(Math.max(d.y0, d.y1)); if ((x1 - x0) * s >= 3 && (y1 - y0) * s >= 3) addRoi(n, d.type, {x: x0, y: y0, w: x1 - x0, h: y1 - y0}); else C.repaint(); }
      return true;
    },
    dbl(e, x, y) {
      if (Q.drawing && (Q.drawing.type === 'poly' || Q.drawing.type === 'polyline')) { Q.drawing.pts.pop(); finishPoly(); return true; }
      const n = curN(); if (Q.tool === 'sel' && n) { const r = hitRoi(n, x, y, tol(5)); if (r) { renameRoi(r, e.clientX, e.clientY + 12); return true; } }
      return false;
    },
    key(e) {
      const n = curN(); if (!n) return false;
      if (e.key === 'Escape') { if (Q.drawing) { Q.drawing = null; C.repaint(); return true; } if (Q.tool !== 'sel') { setTool('sel'); return true; } if (Q.selRoi) { setSel(null); return true; } return false; }
      if (e.key === 'Enter' && Q.drawing && (Q.drawing.type === 'poly' || Q.drawing.type === 'polyline')) { finishPoly(); return true; }
      if (e.key === 'Backspace' && Q.drawing && (Q.drawing.type === 'poly' || Q.drawing.type === 'polyline')) { const p = Q.drawing.pts; if (p.length > 2) p.splice(p.length - 2, 1); else Q.drawing = null; C.repaint(); return true; }
      if ((e.key === 'Delete' || e.key === 'Backspace') && Q.selRoi && !Q.drawing) { delRoi(n, Q.selRoi); return true; }
      return false;
    },
    ctx(e, x, y) {
      const n = curN(); if (!n) return false; ensure(n); const r = hitRoi(n, x, y, tol(5)); if (!r) return false;
      setSel(r.uid);
      ctxMenu(e.clientX, e.clientY, [
        {label: '이름 바꾸기', on: () => renameRoi(r, e.clientX, e.clientY)},
        {label: '측정', on: () => measure(many())},
        isLine(r) ? {label: 'Line profile', on: () => profile(r)} : {label: 'Histogram', on: () => histo()},
        !isLine(r) && {label: 'Stack profile', on: () => zprofile(), disabled: n.meta.dims.z < 2 && n.meta.dims.t < 2},
        !isLine(r) && {label: 'Colocalization', on: () => colocRun(many(), r), disabled: n.meta.dims.c < 2},
        '-', {label: '이 ROI 지우기', on: () => delRoi(n, r.uid)},
      ]);
      return true;
    },
  };

  /* ---------- ROI 목록 ---------- */
  function renderRois() {
    const box = $q('#qRois'); box.textContent = ''; const n = curN();
    if (!n) return; ensure(n);
    if (!n.rois.length) { box.append(el('p', 'note', 'ROI 없음 — 측정·Histogram·Colocalization은 사진 전체로 함')); return; }
    for (const r of n.rois) {
      const row = el('div', 'qroi' + (r.uid === Q.selRoi ? ' on' : '')); row.dataset.uid = r.uid;
      const sw = el('i', 'sw'); sw.style.background = r.col;
      const nm = el('span', 'nm', r.name); nm.setAttribute('data-noi18n', ''); nm.style.color = r.col; tip(nm, '더블클릭·오른쪽 클릭: 이름 바꾸기');
      const ty = el('span', 'ty', TYPE[r.type]); const sz = el('span', 'sz', sizeTxt(r, n)); sz.setAttribute('data-noi18n', '');
      const x = el('button', 'x', '×'); tip(x, '이 ROI 지우기'); x.setAttribute('aria-label', '이 ROI 지우기');
      x.onclick = e => { e.stopPropagation(); delRoi(n, r.uid); };
      row.onclick = () => Date.now() - rdEnd > 250 && setSel(r.uid === Q.selRoi ? null : r.uid); row.ondblclick = e => renameRoi(r, e.clientX - 40, e.clientY + 14);
      row.oncontextmenu = e => { e.preventDefault(); setSel(r.uid); ctxMenu(e.clientX, e.clientY, [{label: '이름 바꾸기', on: () => renameRoi(r, e.clientX, e.clientY)}, isLine(r) ? {label: 'Line profile', on: () => profile(r)} : {label: 'Histogram', on: () => histo()}, '-', {label: '이 ROI 지우기', on: () => delRoi(n, r.uid)}]); };
      row.append(sw, nm, ty, sz, x); box.append(row);
    }
  }
  // 줄을 끌어 다른 줄 위에 놓으면 합침 (선 ROI는 안 됨). 데스크톱 앱은 HTML5 끌기를 쓸 수 없어 포인터로 처리
  let rd = null, rdEnd = 0; const RL = $q('#qRois');
  const rowRoi = row => { const n = curN(); return row && n ? n.rois.find(r => r.uid === +row.dataset.uid) || null : null; };
  function rdStop() { if (!rd) return; clearInterval(rd.timer); if (rd.moved) rdEnd = Date.now(); rd = null; RL.classList.remove('dragging'); RL.querySelectorAll('.drag,.drop').forEach(x => x.classList.remove('drag', 'drop')); roiInfo(); }
  function rdAim() {
    let hit = null; for (const row of RL.querySelectorAll('.qroi')) { const b = row.getBoundingClientRect(); if (rd.y >= b.top && rd.y < b.bottom && rd.x >= b.left && rd.x < b.right) hit = row; }
    const t = rowRoi(hit), ok = t && t !== rd.r && !isLine(t) && !isLine(rd.r); rd.t = ok ? t : null;
    RL.querySelectorAll('.qroi').forEach(x => x.classList.toggle('drop', ok && x === hit));
    const o = $('#aRoiInfo'); if (o) o.textContent = isLine(rd.r) || (t && isLine(t)) ? tr('선 ROI는 합칠 수 없음') : ok ? tr('놓으면 합침') + ': ' + t.name + ' + ' + rd.r.name : tr('합칠 ROI 위에 놓으세요');
  }
  RL.addEventListener('pointerdown', e => { const row = e.target.closest('.qroi'), q = rowRoi(row); if (e.button !== 0 || !q || e.target.closest('button')) return; rd = {r: q, row, x0: e.clientX, y0: e.clientY, x: e.clientX, y: e.clientY, moved: false}; });
  RL.addEventListener('pointermove', e => {
    if (!rd) return; rd.x = e.clientX; rd.y = e.clientY;
    if (!rd.moved) { if (Math.hypot(rd.x - rd.x0, rd.y - rd.y0) < 5) return; rd.moved = true; RL.setPointerCapture(e.pointerId); rd.row.classList.add('drag'); RL.classList.add('dragging');
      rd.timer = setInterval(() => { const b = RL.getBoundingClientRect(); if (rd.y < b.top + 18) RL.scrollTop -= 8; else if (rd.y > b.bottom - 18) RL.scrollTop += 8; else return; rdAim(); }, 30); }
    rdAim();
  });
  RL.addEventListener('pointerup', () => { if (!rd) return; const {moved, t, r} = rd, n = curN(); rdStop(); if (moved && t && n) mergeRois(n, t, r); });
  RL.addEventListener('pointercancel', rdStop);
  $q('#qClearR').onclick = () => { const L = many().map(node).filter(x => x && x.rois && x.rois.length); if (!L.length) return; for (const x of L) { x.rois = []; x.roiSeq = 0; } Q.selRoi = null; changed(); if (L.length > 1) toast('ROI를 모두 지운 사진: ' + L.length + '장'); };
  $q('#qCopy').onclick = () => {
    const n = curN(); if (!n) return; const others = C.selIds().filter(i => i !== n.id);
    if (!others.length) return toast('목록에서 ROI를 넣을 사진을 Ctrl/⌘으로 함께 고르세요');
    if (!n.rois.length) return toast('이 사진에 ROI가 없음');
    for (const r of n.rois) if (!r.lk) r.lk = lkNew();
    for (const id of others) { const x = node(id); x.rois = n.rois.map(r => ({...clone(r), uid: Q.uid++})); x.roiSeq = n.roiSeq; }
    C.renderTree(); C.commit(); toast('ROI를 복사함 (사진: ' + others.length + ', ROI: ' + n.rois.length + ')');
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
        const to = [n, ...peers(n)].map(x => ({x, names: new Set(ensure(x).map(r => r.name))}));   // 함께 고른 사진에도 넣음
        for (const q of list) {
          if (!q || !TYPE[q.type] || q.type === 'all') continue; const geo = q.type === 'multi' ? {parts: (q.parts || []).map(p => p.map(([x, y]) => [+x, +y]))} : q.pts ? {pts: q.pts.map(([x, y]) => [+x, +y])} : {x: +q.x, y: +q.y, w: +q.w, h: +q.h}; if (q.type === 'multi' && !geo.parts.length) continue;
          const lk = to.length > 1 ? {lk: lkNew()} : {}, col = /^#[0-9a-f]{6}$/i.test(q.color || '') ? q.color : freeCol(n);
          for (const {x, names} of to) { let nm = String(q.name || 'ROI'), s = 2; while (names.has(nm)) nm = (q.name || 'ROI') + ' (' + s++ + ')'; names.add(nm); x.rois.push({uid: Q.uid++, name: nm, type: q.type, col, ...lk, ...clone(geo)}); } k++;
        }
      } catch (e) { toast(nameOf(p) + ': ' + errMsg(e)); }
    }
    for (const x of [n, ...peers(n)]) renumber(x); changed(); if (k) toast('ROI 불러옴: ' + k + '개');
  }
  $q('#qLoadR').onclick = async () => { const r = await T.dialog.open({multiple: true, title: tr('ROI 불러오기'), defaultPath: lastDir || undefined, filters: [{name: 'ROI (JSON)', extensions: ['json']}]}); if (r) loadRoiFiles(Array.isArray(r) ? r : [r]); };

  /* ---------- AUTO ROI: 부드럽게 → 임계값 → 구멍 메우기 → 크기로 거름 → 바깥 윤곽 ---------- */
  const autoMSel = mkSel([['otsu', 'Otsu', '밝기 분포를 두 무리로 가장 잘 나누는 값 (흔히 씀)'], ['triangle', 'Triangle', '배경이 넓고 신호가 적을 때 (형광에 알맞음)'], ['li', 'Li', '교차 엔트로피 최소: Otsu보다 낮게 잡혀 약한 신호도 넣음'], ['yen', 'Yen', '최대 상관 기준'], ['isodata', 'IsoData', '두 무리 평균의 가운데 (Ridler–Calvard)'], ['disp', '보이는 곳 전부', 'min보다 밝은 곳 전부 (화면에서 검지 않은 곳)']], 'otsu', () => { Q.autoPrev = null; C.repaint(); });
  $q('#qAmBox').append(autoMSel);
  function toggleAuto(on) { const box = $q('#qAuto'); on = on ?? box.classList.contains('hide'); box.classList.toggle('hide', !on); $q('#qAutoBtn').setAttribute('aria-pressed', on ? 'true' : 'false'); if (!on) { Q.autoPrev = null; C.repaint(); } else autoUnits(); }
  function autoUnits() { const n = curN(); for (const u of pane.querySelectorAll('.qau')) u.textContent = n && n.meta.sx > 0 ? '(µm²)' : '(px)'; chanSel('qAc', n, 0); }
  pane.querySelectorAll('#qAuto [data-ap]').forEach(b => b.onclick = () => {
    const n = curN(), sx = n && n.meta.sx > 0 ? n.meta.sx : 0, t = b.dataset.ap === 'tissue';
    $q('#qAs').value = t ? (sx ? Math.min(60, Math.max(4, Math.round(8 / sx))) : 10) : 1;
    $q('#qAmin').value = t ? (sx ? 10000 : 20000) : (sx ? 15 : 100); $q('#qAmax').value = 0; $q('#qAfill').checked = true; autoMSel.value = t ? 'triangle' : 'otsu'; Q.autoPrev = null; autoRun(false);
  });
  for (const id of ['#qAs', '#qAmin', '#qAmax', '#qAfill', '#qAdark', '#qAborder', '#qAc']) $q(id).addEventListener('change', () => { Q.autoPrev = null; C.repaint(); });
  async function autoFind(n, c) {
    await C.ready(n);
    return aj('autoroi', {id: n.id, ...plane(n), ...C.lvArgs(n), c, sm: Math.max(0, +$q('#qAs').value || 0), method: autoMSel.value, v: n.disp.ch[c].lo, dark: $q('#qAdark').checked, fill: $q('#qAfill').checked, border: $q('#qAborder').checked, min: Math.max(0, +$q('#qAmin').value || 0), max: Math.max(0, +$q('#qAmax').value || 0), eps: 0.7, limit: 2000});
  }
  function autoRun(make) {
    const n0 = curN(); if (!n0) return; const c0 = +$q('#qAc').value || 0, key = C.chKey(n0.disp.ch[c0]);
    return guard(tr('AUTO ROI 찾는 중…'), async () => {
      const o = await autoFind(n0, c0);
      $q('#qAinfo').textContent = tr('찾은 영역') + ': ' + o.n + (o.more ? ' (' + tr('ROI로 만들 수 있는 수') + ': ' + o.rois.length + ')' : '') + ' · ' + tr('임계값') + ' ' + nf(o.t, 5);
      if (!make) { Q.autoPrev = {img: n0.id, rois: o.rois}; C.repaint(); return; }
      let k = 0, imgs = 0, more = false; const skip = [], ids = many();
      for (let i = 0; i < ids.length; i++) {
        const n = node(ids[i]), c = n === n0 ? c0 : n.disp.ch.findIndex(x => C.chKey(x) === key); if (c < 0) { skip.push(n.name); continue; }
        if (ids.length > 1) C.msg('(' + (i + 1) + '/' + ids.length + ') ' + n.name);
        const q = n === n0 ? o : await autoFind(n, c); ensure(n); for (const a of q.rois) addRoi(n, 'poly', {pts: a.pts}, {quiet: true}); k += q.rois.length; imgs += q.rois.length ? 1 : 0; more = more || q.more;
      }
      if (!k) return toast('찾은 영역이 없음 — 임계값 방법이나 크기를 바꿔 보세요');
      Q.autoPrev = null; Q.selRoi = null; changed(); toast(tr('AUTO ROI를 만듦') + ': ' + k + (ids.length > 1 ? ' (' + tr('사진') + ' ' + imgs + ')' : '') + (more ? ' (' + tr('영역이 많아 앞부분만') + ')' : '') + (skip.length ? ' · ' + tr('맞는 형광 채널이 없음') + ': ' + skip.join(', ') : ''));
    });
  }
  $q('#qAprev').onclick = () => autoRun(false); $q('#qAadd').onclick = () => autoRun(true);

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
        const n = node(id); if (!n) continue; ensure(n); await C.ready(n); const p = plane(n), rs = n.rois;
        const r = await aj('measure', {id, rois: rs.map(roiJson), ...p, ...C.lvArgs(n), excl, width: width()});
        for (const o of r.rows) {
          const roi = rs[o.roi], nm = roi ? roi.name : '전체', key = [id, nm, o.c, p.z, p.t, p.m].join('|');
          const row = {key, img: id, imgName: C.fullName(n), group: n.group, roi: nm, type: roi ? roi.type : 'all', c: o.c, ch: n.disp.ch[o.c].name, plane: planeTxt(n, p), area: o.area ?? null, len: o.len ?? null, mean: o.mean ?? null, sd: o.sd ?? null, min: o.min ?? null, max: o.max ?? null, median: o.median ?? null, sum: o.sum ?? null, npx: o.npx, n: o.n, nsat: o.nsat, nexcl: o.nexcl, nhi: o.nhi ?? 0, lv: C.lvOf(n, o.c), unit: r.unit, excl};
          const i = Q.meas.findIndex(x => x.key === key); if (i >= 0) Q.meas[i] = row; else Q.meas.push(row); rows++;
        }
      }
      showDock('meas'); toast('측정함 (사진: ' + ids.length + ', 행: ' + rows + ')');
    });
  }
  $q('#qMeas').onclick = () => { if (curN()) measure(many()); };

  /* ---------- 선 프로파일 · Stack profile · 히스토그램 ---------- */
  const closedSel = n => { const s = selRoi(n); return s && !isLine(s) ? s : null; };
  // 계산 기준 적바림: 보이는 사진이면 채널마다 min·max
  const lvNote = n => AN.basis === 'disp' ? n.disp.ch.map(c => c.name + ' ' + nf(c.lo, 5) + '–' + nf(c.hi, 5)).join(', ') : tr('원래 값');
  function profile(only) {
    const n0 = curN(); if (!n0) return; ensure(n0); const s0 = selRoi(n0), one = only || (isLine(s0) ? s0 : null), jobs = [], ids = many();
    for (const id of ids) { const n = node(id); if (!n) continue; const L = one ? [n === n0 ? one : peerRoi(n, one)].filter(Boolean) : ensure(n).filter(isLine); for (const r of L) jobs.push([n, r]); }
    if (!jobs.length) return toast('선 ROI(직선·꺾은선)를 먼저 그리세요');
    return guard(tr('Line profile 계산 중…'), async () => {
      const out = [], mul = new Set(jobs.map(j => j[0].id)).size > 1, chs = n0.disp.ch.map((c, i) => ({c: i, name: c.name, col: c.col, key: C.chKey(c)}));
      for (const [n, r] of jobs) {
        await C.ready(n); const o = await aj('profile', {id: n.id, roi: roiJson(r), width: width(), ...plane(n), ...C.lvArgs(n)});
        // 다른 사진의 채널은 같은 형광끼리 맞춤 (없으면 빈 줄)
        const series = chs.map(q => { const k = n === n0 ? q.c : n.disp.ch.findIndex(c => C.chKey(c) === q.key), s = o.series.find(x => x.c === k); return {c: q.c, name: q.name, col: q.col, y: s ? s.v : [], st: s ? s.st : null}; });
        out.push({roi: (mul ? C.fullName(n) + ' · ' : '') + r.name, col: r.col, x: o.x, unit: o.unit, len: o.len, series});
      }
      const old = Q.prof || {}, imgs = [...new Set(jobs.map(j => j[0]))];
      Q.prof = {img: n0.id, imgName: imgs.map(n => C.fullName(n)).join(', '), plane: planeTxt(n0, plane(n0)), width: width(), unit: out[0].unit, lines: out, offR: [], offC: n0.disp.ch.map((c, i) => c.on ? -1 : i).filter(i => i >= 0), by: old.by || 'roi', view: old.view || 'graph', base: imgs.map(n => (mul ? C.fullName(n) + ': ' : '') + lvNote(n)).join(' / ')};
      showDock('prof');
    });
  }
  // 사진마다 하나씩 구하는 결과(Stack profile · Histogram): 목록에 두고 결과 창에서 사진을 골라 봄
  const setMany = (k, L, n0) => { Q[k + 'L'] = L; Q[k] = L.find(p => p.img === n0.id) || L[0] || null; };
  function zprofile() {
    const n0 = curN(); if (!n0) return; const r0 = selRoi(n0), want = $q('#qAxis').value, L = [], ids = many();
    const ax = n => { const d = n.meta.dims; let a = want; if (a === 'z' && d.z < 2) a = 't'; if (a === 't' && d.t < 2) a = 'z'; return (a === 'z' ? d.z : d.t) < 2 ? '' : a; };
    if (!ids.some(id => ax(node(id)))) return toast('Z와 시간이 모두 한 장뿐이라 Stack profile을 그릴 수 없음');
    return guard(tr('Stack profile 계산 중…'), async () => {
      for (const id of ids) {
        const n = node(id), axis = ax(n); if (!axis) continue; await C.ready(n); const r = r0 ? (n === n0 ? r0 : peerRoi(n, r0)) : null;
        const o = await aj('zprofile', {id, roi: r ? roiJson(r) : null, axis, ...plane(n), ...C.lvArgs(n), excl: $q('#qExcl').checked, width: width()});
        L.push({img: id, imgName: C.fullName(n), roi: r ? r.name : '전체', axis, x: o.x, unit: o.unit, base: lvNote(n), series: o.series.map(s => ({name: n.disp.ch[s.c].name, col: n.disp.ch[s.c].col, on: n.disp.ch[s.c].on, y: s.mean}))});
      }
      setMany('zprof', L, n0); showDock('zprof');
    });
  }
  function histo() {
    const n0 = curN(); if (!n0) return; const r0 = closedSel(n0), L = [], ids = many(), logy = Q.hist ? Q.hist.logy : false;
    return guard(tr('Histogram 계산 중…'), async () => {
      for (const id of ids) {
        const n = node(id); ensure(n); await C.ready(n); const p = plane(n), r = r0 ? (n === n0 ? r0 : peerRoi(n, r0)) : null;
        const o = await aj('hist', {id, roi: r ? roiJson(r) : null, ...p, ...C.lvArgs(n), bins: Math.max(2, Math.round(+$q('#qBins').value || 256)), excl: $q('#qExcl').checked});
        L.push({img: id, imgName: C.fullName(n), roi: r ? r.name : '전체', plane: planeTxt(n, p), base: lvNote(n), chans: o.chans.map(s => ({name: n.disp.ch[s.c].name, col: n.disp.ch[s.c].col, on: n.disp.ch[s.c].on, edges: s.edges, counts: s.counts, st: s.stats})), logy});
      }
      setMany('hist', L, n0); showDock('hist');
    });
  }
  $q('#qProf').onclick = () => profile(); $q('#qZprof').onclick = zprofile; $q('#qHist').onclick = histo;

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
        if (a < 0 || b < 0) { skip.push(n.name); continue; } await C.ready(n);
        const o1 = only ? (id === n0.id ? only : peerRoi(n, only)) : null; if (only && !o1) continue;
        const rs = only ? [o1] : n.rois.filter(r => !isLine(r)), list = rs.length ? rs : [null], p = plane(n);
        for (const r of list) {
          const o = await aj('coloc', {id, roi: r ? roiJson(r) : null, ca: a, cb: b, ...p, ...C.lvArgs(n), stack: stack && n.meta.dims.z > 1, excl: $q('#qCExcl').checked, thr: mode, ta: +$q('#qTa').value || 0, tb: +$q('#qTb').value || 0});
          const nm = r ? r.name : '전체', pl = o.stack ? tr('Z 전체') : planeTxt(n, p), key = [id, nm, a, b, pl, mode].join('|');
          const row = {key, img: id, imgName: C.fullName(n), group: n.group, roi: nm, chA: n.disp.ch[a].name, chB: n.disp.ch[b].name, plane: pl, mode, lv: AN.basis === 'disp' ? [C.lvOf(n, a), C.lvOf(n, b)] : null, ...pick(o, ['pearson', 'm1', 'm2', 'moc', 'ta', 'tb', 'slope', 'intercept', 'rate', 'areaRoi', 'areaColoc', 'areaFg', 'areaBg', 'areaUnit', 'n', 'nexcl', 'note', 'pearsonBelow'])};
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
  $q('#qColoc').onclick = () => { if (curN()) colocRun(many()); };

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
    const xs = s => s.x || d.x;
    let lo = Infinity, hi = -Infinity, x0 = Infinity, x1 = -Infinity; for (const s of ser) { for (const v of s.y) if (v != null && isFinite(v)) { lo = Math.min(lo, v); hi = Math.max(hi, v); } const sx = xs(s); x0 = Math.min(x0, sx[0]); x1 = Math.max(x1, sx[sx.length - 1]); }
    const pad = (hi - lo) * 0.06 || Math.abs(hi) * 0.1 || 1, F = frame(g, W, Hh, [x0, x1 > x0 ? x1 : x0 + 1], [lo - pad, hi + pad], {xlab: d.xlab, ylab: d.ylab});
    if (d.title) { g.font = '600 12px system-ui,sans-serif'; g.fillStyle = d.tcol ? rgb(vis(d.tcol)) : css('--ink'); g.textAlign = 'left'; g.textBaseline = 'top'; g.fillText(d.title, F.x0 + 6, F.y0 + 4); }
    g.save(); g.beginPath(); g.rect(F.x0, F.y0, F.x1 - F.x0, F.y1 - F.y0); g.clip();
    for (const s of ser) { const sx = xs(s); g.strokeStyle = rgb(vis(s.col)); g.lineWidth = 1.6; g.setLineDash(s.dash ? [6, 4] : []); g.beginPath(); let on = false; s.y.forEach((v, i) => { if (v == null) { on = false; return; } const x = F.X(sx[i]), y = F.Y(v); if (!on) g.moveTo(x, y); else g.lineTo(x, y); on = true; }); g.stroke(); g.setLineDash([]); if (d.x.length <= 60) { g.fillStyle = g.strokeStyle; s.y.forEach((v, i) => { if (v != null) { g.beginPath(); g.arc(F.X(d.x[i]), F.Y(v), 2.4, 0, 7); g.fill(); } }); } }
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
      if (m != null) { g.fillStyle = grpColor(nm) || (i === G.ctl ? css('--mute') : acc); g.globalAlpha = 0.45; const y = F.Y(m), y0 = F.Y(0); g.fillRect(cx - bw * 0.3, Math.min(y, y0), bw * 0.6, Math.abs(y - y0)); g.globalAlpha = 1;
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
    {k: 'area', l: '면적', tip: 'µm² (화소 크기를 모르면 px)', f: r => r.area}, {k: 'len', l: '길이', tip: '직선 ROI: µm (모르면 px)'}, {k: 'mean', l: '평균'}, {k: 'sd', l: 'SD'}, {k: 'min', l: '최소'}, {k: 'max', l: '최대'}, {k: 'median', l: '중앙값'}, {k: 'sum', l: '합', tip: 'RawIntDen', d: 6}, {k: 'n', l: '화소 수', tip: '계산에 쓴 화소 수'}, {k: 'nsat', l: '포화', tip: 'ROI 안 포화 화소 수 (포화 화소 제외를 켜면 계산에서 뺌)'}, {k: 'lv', l: '계산 기준', t: 1, f: r => C.lvTxt(r.lv), tip: '보이는 사진 기준이면 그때의 min·max (값 = 원래 값 − min)'}];
  const CCOL = () => [
    {k: 'imgName', l: '사진', t: 1}, {k: 'group', l: '그룹', t: 1, f: r => (node(r.img) || {}).group ?? r.group}, {k: 'roi', l: 'ROI', t: 1, f: r => r.roi === '전체' ? tr('사진 전체') : r.roi}, {k: 'chA', l: '채널 A', t: 1}, {k: 'chB', l: '채널 B', t: 1}, {k: 'plane', l: '면', t: 1},
    {k: 'pearson', l: 'Pearson', tip: 'Pearson 상관계수 (−1~1): 두 채널 밝기가 화소마다 함께 오르내리는 정도. 임계값과 상관없이 ROI의 모든 화소로 계산'}, {k: 'm1', l: 'M1', tip: 'Manders M1 (0~1): A 신호의 합 중에서 B가 임계값보다 큰 곳에 있는 비율'}, {k: 'm2', l: 'M2', tip: 'Manders M2 (0~1): B 신호의 합 중에서 A가 임계값보다 큰 곳에 있는 비율'}, {k: 'moc', l: 'Overlap', tip: 'Manders overlap coefficient (0~1): ΣAB / √(ΣA²·ΣB²). 밝기 비율에 덜 민감'}, {k: 'rate', l: 'Coloc. rate (%)', tip: 'Colocalization rate: 겹친 면적 ÷ 전경 면적 × 100. 전경 = 한 채널이라도 임계값보다 큰 곳'},
    {k: 'ta', l: '임계값 A', d: 5}, {k: 'tb', l: '임계값 B', d: 5}, {k: 'areaColoc', l: '겹친 면적', tip: '두 채널 모두 임계값보다 큰 곳'}, {k: 'areaFg', l: '전경 면적', tip: '한 채널이라도 임계값보다 큰 곳'}, {k: 'areaRoi', l: 'ROI 면적'}, {k: 'areaUnit', l: '단위', t: 1}, {k: 'n', l: '화소 수'}, {k: 'nexcl', l: '뺀 포화 화소'}, {k: 'lv', l: '계산 기준', t: 1, f: r => r.lv ? 'A ' + C.lvTxt(r.lv[0]) + ' / B ' + C.lvTxt(r.lv[1]) : tr('원래 값')}];
  // 사진끼리 견줄 때 틀리기 쉬운 것: 사진마다 min·max가 다름 · max로 잘린 화소가 많음
  function lvWarn(rows, redo) {
    const by = new Map(); let clip = 0; for (const r of rows) { const k = r.ch ?? r.chA + '|' + r.chB; if (!by.has(k)) by.set(k, new Set()); by.get(k).add(JSON.stringify(r.lv || null)); if (r.nhi && r.npx) clip = Math.max(clip, r.nhi / r.npx); }
    const a = [], diff = [...by.values()].some(x => x.size > 1); if (diff) a.push(tr('사진마다 min·max(계산 기준)가 다름. 값을 서로 비교하려면 min·max를 같게 맞춰야 함.'));
    if (clip > 0.01) a.push(tr('max보다 밝아 max 값으로 계산된 화소가 많은 곳이 있음. 세기를 비교하려면 max를 올려야 함. 가장 많은 곳') + ': ' + nf(clip * 100, 3) + '%');
    if (!a.length) return null; const p = el('p', 'dkwarn', a.join(' ')); p.setAttribute('data-noi18n', ''); if (diff && AN.basis === 'disp') { const b = el('button', '', tr('같은 min·max로 다시 계산')); tip(b, '지금 보고 있는 사진의 min·max를 표에 있는 사진 모두에 맞춘 뒤(같은 형광 채널끼리) 다시 계산함'); b.onclick = () => { const n = curN(); if (!n) return; const ids = [...new Set(rows.map(r => r.img))].filter(i => node(i)); C.applyDisp(n, ids); redo(ids); }; p.append(b); } return p;
  }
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
    // 여러 사진의 결과가 있으면 볼 사진을 고름
    const whichImg = k => { const L = Q[k + 'L'] || []; if (L.length < 2) return; const s = el('select'); s.setAttribute('data-noi18n', ''); L.forEach((p, i) => s.append(new Option(p.imgName, i))); s.value = L.indexOf(Q[k]); s.style.maxWidth = '260px'; s.onchange = () => { Q[k] = L[+s.value]; renderDock(); }; tip(s, '볼 사진 고르기 (Excel에는 모두 저장됨)'); O.append(s); };
    const baseTxt = P => P.base ? ' · ' + tr('계산 기준') + ': ' + P.base : '';
    if (Q.dt === 'meas') {
      const s = el('select'); s.append(new Option(tr('사진·ROI 순'), 'roi'), new Option(tr('채널 순'), 'ch')); s.value = Q.sort; s.onchange = () => { Q.sort = s.value; Q.sortCol = null; renderDock(); }; tip(s, '표 정렬 (열 이름을 눌러도 정렬됨)'); O.append(s);
      if (!Q.meas.length) return empty('ROI를 그리고(없으면 사진 전체) 왼쪽 ‘측정’을 누르면 ROI·채널마다 값이 여기에 쌓임');
      const cols = MCOL(), w = lvWarn(Q.meas, measure); if (w) B.append(w); B.append(table(cols, sortRows(Q.meas, cols), {sort: setSort, click: goRow, cls: r => r.img === AN.cur ? 'cur' : ''}));
    } else if (Q.dt === 'prof') {
      renderProf(B, O, empty);
    } else if (Q.dt === 'zprof') {
      const P = Q.zprof;
      if (!P) return empty('ROI를 고르고(없으면 사진 전체) ‘Stack profile’을 누름'); whichImg('zprof');
      const xl = Q.dt === 'prof' ? tr('선 위 거리') + ' (' + P.unit + ')' : (P.axis === 't' ? tr('시간') : 'Z') + ' (' + P.unit + ')';
      const d = {x: P.x, series: P.series, xlab: xl, ylab: Q.dt === 'prof' ? tr('값') : tr('ROI 평균'), xu: P.unit};
      const info = el('div', 'dkinfo'); info.setAttribute('data-noi18n', ''); info.textContent = P.imgName + ' · ' + (P.roi === '전체' ? tr('사진 전체') : P.roi) + (P.plane ? ' · ' + P.plane : '') + (Q.dt === 'prof' ? ' · ' + tr('굵기') + ' ' + P.width + ' px · ' + tr('길이') + ' ' + nf(P.len, 4) + ' ' + P.unit : '') + baseTxt(P);
      const cols = [{k: 'x', l: xl}, ...P.series.map((s, i) => ({k: 's' + i, l: s.name, f: r => r['s' + i]}))];
      const rows = P.x.map((x, i) => { const r = {x}; P.series.forEach((s, k) => r['s' + k] = s.y[i]); return r; });
      const side = el('div'); side.append(info, table(cols, rows));
      const {cv} = chartBox(cv => lineChart(cv, d, null), side);
      cv.onmousemove = e => { const s = cv._F; if (!s) return; const r = cv.getBoundingClientRect(), x = e.clientX - r.left; let best = 0, bd = Infinity; s.x.forEach((v, i) => { const dd = Math.abs(s.F.X(v) - x); if (dd < bd) { bd = dd; best = i; } }); lineChart(cv, d, best); };
      cv.onmouseleave = () => lineChart(cv, d, null);
      B.append(cv.parentNode.parentNode);
    } else if (Q.dt === 'hist') {
      const P = Q.hist; if (!P) return empty('ROI를 고르고(없으면 사진 전체) ‘Histogram’을 누름'); whichImg('hist');
      const lg = el('label', 'chk'); const c = el('input'); c.type = 'checkbox'; c.checked = !!P.logy; c.onchange = () => { for (const q of Q.histL || [P]) q.logy = c.checked; P.logy = c.checked; renderDock(); }; lg.append(c, el('span', '', tr('세로축 log'))); O.append(lg);
      const info = el('div', 'dkinfo'); info.setAttribute('data-noi18n', ''); info.textContent = P.imgName + ' · ' + (P.roi === '전체' ? tr('사진 전체') : P.roi) + ' · ' + P.plane + baseTxt(P);
      const cols = [{k: 'name', l: '채널', t: 1}, {k: 'n', l: '화소 수'}, {k: 'mean', l: '평균'}, {k: 'sd', l: 'SD'}, {k: 'min', l: '최소'}, {k: 'max', l: '최대'}, {k: 'median', l: '중앙값'}, {k: 'nsat', l: '포화'}];
      const side = el('div'); side.append(info, table(cols, P.chans.map(c => ({name: c.name, ...c.st}))));
      const {w} = chartBox(cv => histChart(cv, P), side); B.append(w);
    } else if (Q.dt === 'coloc') {
      if (!Q.coloc.length) return empty('채널 A·B를 고르고 ‘계산’을 누르면 ROI마다(없으면 사진 전체) 결과와 Scatter plot이 나옴');
      const w = el('div', 'dkrow'); const cb = el('div', 'dkchart sq'), cv = el('canvas'); cb.append(cv); const s = el('div', 'dkside wide'); const cols = CCOL();
      const wn = lvWarn(Q.coloc, ids => colocRun(ids)); if (wn) s.append(wn); if (Q.scat) s.append(scatterInfo(Q.scat));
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
  // LAS X처럼: ROI별(ROI마다 그래프, 채널은 색) · 채널별(채널마다 그래프, ROI는 ROI 색) · 한 그래프에 모두. 통계 표는 ROI마다
  const STATS = [['n', '선 위 화소 수', 0], ['len', '선 길이', 1], ['mean', '평균'], ['var', '분산'], ['sd', 'SD'], ['adev', '평균 편차', 0, 'Average deviation: 평균과의 차이(절댓값)의 평균'], ['max', '최대'], ['posMax', '최대 위치', 1, '선 시작부터의 거리'], ['min', '최소'], ['posMin', '최소 위치', 1, '선 시작부터의 거리'], ['com', '세기 무게중심 위치', 1, 'Center of mass: 값으로 가중한 평균 위치 (선 시작부터)']];
  function profUnit(P) { const mx = Math.max(...P.lines.map(l => l.len)); return P.unit === 'µm' && mx > 2000 ? ['mm', 1e-3] : [P.unit, 1]; }
  function renderProf(B, O, empty) {
    const P = Q.prof; if (!P) return empty('선 ROI(직선·꺾은선)를 그리고 ‘Line profile’을 누름');
    const vs = el('select'); vs.append(new Option(tr('그래프'), 'graph'), new Option(tr('통계'), 'stat')); vs.value = P.view; vs.onchange = () => { P.view = vs.value; renderDock(); }; O.append(vs);
    const bs = el('select'); bs.append(new Option(tr('ROI별'), 'roi'), new Option(tr('채널별'), 'ch'), new Option(tr('한 그래프에 모두'), 'all')); bs.value = P.by; bs.onchange = () => { P.by = bs.value; renderDock(); }; tip(bs, '그래프 나누기: ROI마다 · 채널마다 · 하나로'); if (P.view === 'graph') O.append(bs);
    const [u, k] = profUnit(P), chs = P.lines[0].series.map(s => ({c: s.c, name: s.name, col: s.col}));
    const onR = P.lines.filter(l => !P.offR.includes(l.roi)), onC = chs.filter(c => !P.offC.includes(c.c));
    const w = el('div', 'dkrow'), main = el('div', 'dkcharts'), side = el('div', 'dkside');
    const pick = el('div', 'dkpick'); pick.append(el('b', '', tr('ROI')));
    for (const l of P.lines) { const lb = el('label', 'chk'), c = el('input'); c.type = 'checkbox'; c.checked = !P.offR.includes(l.roi); c.onchange = () => { P.offR = c.checked ? P.offR.filter(x => x !== l.roi) : [...P.offR, l.roi]; renderDock(); }; const t = el('span', '', l.roi); t.style.color = l.col; t.setAttribute('data-noi18n', ''); lb.append(c, t); pick.append(lb); }
    pick.append(el('b', '', tr('채널')));
    for (const ch of chs) { const lb = el('label', 'chk'), c = el('input'); c.type = 'checkbox'; c.checked = !P.offC.includes(ch.c); c.onchange = () => { P.offC = c.checked ? P.offC.filter(x => x !== ch.c) : [...P.offC, ch.c]; renderDock(); }; const t = el('span', '', ch.name); t.setAttribute('data-noi18n', ''); const sw = el('i', 'sw'); sw.style.background = rgb(ch.col); lb.append(c, sw, t); pick.append(lb); }
    const info = el('div', 'dkinfo'); info.setAttribute('data-noi18n', ''); info.textContent = P.imgName + (P.plane && P.plane !== '-' ? ' · ' + P.plane : '') + ' · ' + tr('굵기') + ' ' + P.width + ' px' + (P.base ? ' · ' + tr('계산 기준') + ': ' + P.base : '');
    side.append(info, pick);
    if (P.view === 'stat') {
      for (const l of onR) {
        const h = el('div', 'dkst'); const t = el('div', 'dkstt', l.roi); t.style.color = l.col; t.setAttribute('data-noi18n', ''); h.append(t);
        const cols = [{k: 'item', l: l.roi, t: 1}, ...onC.map(ch => ({k: 'c' + ch.c, l: ch.name}))];
        const rows = STATS.map(([key, lab, isPos, tp]) => { const r = {item: tr(lab) + (isPos ? ' (' + u + ')' : '')}; for (const ch of onC) { const s = l.series.find(x => x.c === ch.c); const v = s && s.st ? s.st[key] : null; r['c' + ch.c] = v == null ? null : isPos ? v * k : v; } return r; });
        const tb = table(cols, rows); STATS.forEach((st, i) => { if (st[3]) tip(tb.rows[i + 1].cells[0], st[3]); }); h.append(tb); main.append(h);
      }
      if (!onR.length || !onC.length) main.append(el('p', 'note', '오른쪽에서 ROI와 채널을 고르세요'));
      w.append(main, side); B.append(w); return;
    }
    const charts = [];
    if (P.by === 'roi') for (const l of onR) charts.push({title: l.roi, tcol: hexRgb(l.col), series: l.series.filter(s => !P.offC.includes(s.c)).map(s => ({name: s.name, col: s.col, y: s.y, x: l.x.map(v => v * k)}))});
    else if (P.by === 'ch') for (const ch of onC) charts.push({title: ch.name, tcol: ch.col, series: onR.map(l => { const s = l.series.find(x => x.c === ch.c); return {name: l.roi, col: hexRgb(l.col), y: s.y, x: l.x.map(v => v * k)}; })});
    else charts.push({title: '', series: onR.flatMap((l, li) => l.series.filter(s => !P.offC.includes(s.c)).map(s => ({name: l.roi + ' · ' + s.name, col: s.col, dash: li % 2 === 1, y: s.y, x: l.x.map(v => v * k)})))});
    const xl = tr('선 위 거리') + ' (' + u + ')';
    for (const c of charts) { const box = el('div', 'dkchart pc'), cv = el('canvas'); box.append(cv); main.append(box); const d = {x: c.series.length ? c.series[0].x : [0], series: c.series, xlab: xl, ylab: tr('값'), title: c.title, tcol: c.tcol}; requestAnimationFrame(() => lineChart(cv, d, null)); }
    if (!charts.length) main.append(el('p', 'note', '오른쪽에서 ROI와 채널을 고르세요'));
    w.append(main, side); B.append(w);
  }
  const hexRgb = h => [1, 3, 5].map(i => parseInt(String(h).slice(i, i + 2), 16) || 0);
  function groupInfo(G) {
    const t = G.test === 'ttest' ? "Student's t-test (" + tr('양측, 대조군과 1:1') + ')' : 'ANOVA + Dunnett (' + tr('양측') + ')';
    const a = G.res.anova && G.res.anova.F != null ? ' · ANOVA F(' + G.res.anova.df1 + ', ' + G.res.anova.df2 + ') = ' + nf(G.res.anova.F, 4) + ', p = ' + pfmt(G.res.anova.p) : '';
    return (G.src === 'meas' ? tr('측정') : 'Colocalization') + ' · ' + tr(G.ml) + (G.ch ? ' · ' + G.ch : '') + (G.roi ? ' · ROI ' + G.roi : '') + ' · n = ' + (G.unit === 'img' ? tr('사진') : 'ROI') + ' · ' + t + a + ' · ** p < 0.05, *** p < 0.005';
  }
  $q('#dkClear').onclick = () => { const k = Q.dt; if (k === 'meas') Q.meas = []; else if (k === 'coloc') { Q.coloc = []; Q.scat = null; } else { Q[k] = null; Q[k + 'L'] = []; } renderDock(); renderGroupForm(); };

  /* ---------- CSV · Excel ---------- */
  function sheet(k) {
    const T_ = s => tr(s);
    if (k === 'meas' && Q.meas.length) { const cols = MCOL(); return [cols.map(c => T_(c.l) + (c.k === 'area' ? ' (' + (Q.meas[0].unit === 'µm' ? 'µm²' : 'px') + ')' : '')), ...sortRows(Q.meas, cols).map(r => cols.map(c => c.f ? c.f(r) : r[c.k]))]; }
    if (k === 'prof' && Q.prof) { const P = Q.prof, chs = P.lines[0].series; const out = [['ROI', T_('선 위 거리') + ' (' + P.unit + ')', ...chs.map(s => s.name)]]; for (const l of P.lines) l.x.forEach((x, i) => out.push([l.roi, x, ...l.series.map(s => s.y[i])])); out.push([], [T_('사진'), P.imgName], [T_('굵기') + ' (px)', P.width], [T_('계산 기준'), P.base]); return out; }
    if (k === 'pstat' && Q.prof) { const P = Q.prof, chs = P.lines[0].series; const out = [['ROI', T_('항목'), ...chs.map(s => s.name)]]; for (const l of P.lines) for (const [key, lab, isPos] of STATS) out.push([l.roi, T_(lab) + (isPos ? ' (' + P.unit + ')' : ''), ...l.series.map(s => s.st ? s.st[key] : null)]); return out; }
    const all = k => (Q[k + 'L'] || []).length ? Q[k + 'L'] : Q[k] ? [Q[k]] : [];
    if (k === 'zprof' && Q[k]) return all(k).flatMap((P, j) => [...(j ? [[], []] : []), [(P.axis === 't' ? T_('시간') : 'Z') + ' (' + P.unit + ')', ...P.series.map(s => s.name)], ...P.x.map((x, i) => [x, ...P.series.map(s => s.y[i])]), [], [T_('사진'), P.imgName], ['ROI', P.roi === '전체' ? T_('사진 전체') : P.roi], [T_('계산 기준'), P.base]]);
    if (k === 'hist' && Q.hist) { const L = all(k), out = [[T_('사진'), 'ROI', T_('채널'), T_('구간 시작'), T_('구간 끝'), T_('화소 수')]]; for (const P of L) for (const c of P.chans) c.counts.forEach((v, i) => out.push([P.imgName, P.roi === '전체' ? T_('사진 전체') : P.roi, c.name, c.edges[i], c.edges[i + 1], v])); out.push([]); for (const P of L) out.push([P.imgName, T_('계산 기준'), P.base]); return out; }
    if (k === 'coloc' && Q.coloc.length) { const cols = CCOL(); return [cols.map(c => T_(c.l)), ...sortRows(Q.coloc, cols).map(r => cols.map(c => c.f ? c.f(r) : r[c.k]))]; }
    if (k === 'group' && Q.group) { const G = Q.group, r = G.res; return [[T_('그룹'), 'n', T_('평균'), 'SD', 'SEM', 'p', T_('표기'), T_('값')], ...G.names.map((nm, i) => { const g = r.groups[i], c = r.comps.find(x => x.g === i); return [nm, g.n, g.mean, g.sd, g.sem, i === G.ctl ? '' : c ? c.p : '', i === G.ctl ? T_('대조군') : c ? MARK(c.p) : '-', G.vals[i].join('; ')]; }), [], [groupInfo(G)]]; }
    return null;
  }
  const SHEETS = [['meas', '측정'], ['prof', 'Line profile'], ['pstat', 'Line profile 통계'], ['zprof', 'Stack profile'], ['hist', 'Histogram'], ['coloc', 'Colocalization'], ['group', '그룹 비교']];
  const csvCell = v => { if (v == null || (typeof v === 'number' && !isFinite(v))) return ''; const s = String(v); return /[",\n\r]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s; };
  async function saveBytes(name, ext, bytes, fname) {
    const p = await T.dialog.save({title: tr(name), defaultPath: joinP(outDir || lastDir || '', fname), filters: [{name: ext.toUpperCase(), extensions: [ext]}]}); if (!p) return null;
    await T.fs.writeFile(p, bytes); return p;
  }
  $q('#dkCsv').onclick = async () => {
    const rows = sheet(Q.dt === 'prof' && Q.prof && Q.prof.view === 'stat' ? 'pstat' : Q.dt); if (!rows) return toast('저장할 결과가 없음');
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
    chanSel('qCa', n, 0); chanSel('qCb', n, 1); renderRois(); renderGroupForm(); roiInfo(); if (!$q('#qAuto').classList.contains('hide')) autoUnits(); if (Q.autoPrev && (!n || Q.autoPrev.img !== n.id)) Q.autoPrev = null;
    pane.querySelectorAll('button').forEach(b => { if (!b.closest('.qtools')) b.disabled = !n; });
    const k = C.cntTxt(); for (const [id, t] of [['#qMeas', '측정'], ['#qProf', 'Line profile'], ['#qZprof', 'Stack profile'], ['#qHist', 'Histogram'], ['#qColoc', '계산'], ['#qAadd', 'ROI 만들기'], ['#qClearR', '모두 지우기']]) $q(id).textContent = tr(t) + k;
  }
  window.__anaQ = {
    overlay, down: H.down, move: H.move, up: H.up, dbl: H.dbl, key: H.key, ctx: H.ctx,
    onSelect(n) { Q.drawing = null; Q.drag = null; if (n && !(n.rois || []).some(r => r.uid === Q.selRoi)) Q.selRoi = null; for (const k of ['zprof', 'hist']) { const p = n && (Q[k + 'L'] || []).find(q => q.img === n.id); if (p) Q[k] = p; } refreshPane(); if (C.atab() === 'quant') renderDock(); },
    onTab(t) { const on = t === 'quant'; dock.classList.toggle('hide', !on); dock.classList.toggle('min', !Q.open); cursor(); if (!on) { Q.drawing = null; C.wrapA.dataset.qc = ''; } else { refreshPane(); renderDock(); } window.dispatchEvent(new Event('resize')); },
    onRemove() { renderGroupForm(); renderRois(); roiInfo(); },
    pickRoi(k) { const n = curN(); if (!n) return; ensure(n); const r = n.rois[k]; if (r) setSel(r.uid); },
    renameRoiAt(k) { const n = curN(); if (!n) return; ensure(n); const r = n.rois[k]; if (r) renameRoi(r); },
    delRoiAt(k) { const n = curN(); if (!n) return; ensure(n); const r = n.rois[k]; if (r) delRoi(n, r.uid); },
    rois: n => (ensure(n), n.rois), roiJson,
    onGroups() { renderGroupForm(); if (C.atab() === 'quant' && (Q.dt === 'meas' || Q.dt === 'coloc')) renderDock(); },
    onPlane() {}, onProg() {}, onBusy(on) { C.sec.classList.toggle('qbusy', !!on); },
    drop(ps) { if (ps.length && ps.every(p => /\.json$/i.test(p))) { loadRoiFiles(ps); return true; } return false; },
    save(keyOf) { const m = r => ({...r, img: keyOf.get(r.img) || 0}); return {meas: Q.meas.map(m), coloc: Q.coloc.map(m)}; },
    load(q, idOf) { Q.meas = []; Q.coloc = []; Q.scat = null; Q.prof = Q.zprof = Q.hist = Q.group = null; Q.zprofL = []; Q.histL = []; if (q) { const m = r => ({...r, img: idOf.get(r.img) || 0, key: String(r.key || '').replace(/^\d+/, idOf.get(r.img) || 0)}); Q.meas = (q.meas || []).map(m); Q.coloc = (q.coloc || []).map(m); } renderGroupForm(); },
  };
  window.__quant = {Q, setQs, mergeRois, roiJson, measure, profile, zprofile, histo, colocRun, groupRun, setTool, addRoi, delRoi, renumber, renameRoi, closeRn, autoRun, toggleAuto, autoMSel, xlsx, sheet, loadRoiFiles, renderDock, thrSel, rangeSel, gsrcSel, gunitSel, gtestSel, gmet: () => gmetSel};
  setTool('sel'); renderGroupForm(); refreshPane(); dock.classList.toggle('min', !Q.open); $q('#dkMin').textContent = Q.open ? '▾' : '▴';
})();
