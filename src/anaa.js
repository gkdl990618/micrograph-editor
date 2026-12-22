/* ===== 분석(Analysis): 자동 객체 분석 2D · 3D =====
   1 이미지 등록(사진·면·채널 정렬) → 2 Pre-filter → 3 Threshold → 4 Binary → 5 채널 논리 → 6 수동 편집 → 7 측정 범위·테두리
   → 8 Reference(부모 객체) → 9 분류 → 10 측정표 → 11 설정 저장·Excel 리포트
   계산은 앱의 Rust 엔진(seg_run · seg_render · seg_pick · seg_rois · seg_mask). 채널 설정은 형광(파장·이름)마다 저장해 여러 사진에 그대로 씀 */
(() => {
  const C = window.__anaCore; if (!C) return;
  const {AN, aj, ab, el, tip, mkSel, ctxMenu, nf, errMsg, node, curN} = C;
  const $a = s => C.sec.querySelector(s);
  const QM = () => window.__anaQ;
  const CPAL = ['#ffd400', '#00e5ff', '#ff4fd8', '#7cff4f', '#ff8a00', '#5b8cff', '#ff5757', '#c7ff3d'];
  const defCh = () => ({pre: {bg: 0, sm: 'none', s: 1}, thr: {m: 'otsu', v: 0, dark: false}, bin: {open: 0, close: 0, fill: true, split: false, h: 1}});
  const SG0 = () => ({mode: '2d', proj: 'none', align: false, aref: '', ch: {}, obj: {a: '', op: 'only', b: ''}, frame: {roi: '', border: true, zborder: false}, size: {min: 0, max: 0}, conn: 'full', ref: {on: false, a: '', op: 'only', b: '', min: 0, max: 0, need: false}, classes: [], mch: null});
  let SG = SG0();
  const ST = {step: 3, cc: 0, res: new Map(), last: null, okVer: -1, ver: 0, busy: false, tool: '', dr: null, sel: 0, selPt: null, dt: 'obj', open: true, h: 300, show: true, fill: 0.32, preview: true, sortCol: null, sortDir: 1, job: 0};
  try { ST.h = Math.max(160, Math.min(900, +localStorage.getItem('ana.dock2h') || 300)); ST.open = localStorage.getItem('ana.dock2open') !== '0'; } catch (e) {}
  const keyOf = (n, c) => C.chKey(n.disp.ch[c]);
  const idxOf = (n, k, def) => { const i = k ? n.disp.ch.findIndex(ch => C.chKey(ch) === k) : -1; return i >= 0 ? i : Math.min(def, n.disp.ch.length - 1); };
  const chSet = (n, c) => { const k = keyOf(n, c); if (!SG.ch[k]) SG.ch[k] = defCh(); return SG.ch[k]; };
  const d3 = n => SG.mode === '3d' && n && n.meta.dims.z > 1;
  const unitA = (n, vol) => n && n.meta.sx > 0 ? (vol ? 'µm³' : 'µm²') : (vol ? 'px³' : 'px²');
  const unitL = n => n && n.meta.sx > 0 ? 'µm' : 'px';

  /* ---------- 엔진에 넘길 설정 ---------- */
  function spec(n) {
    const d = n.meta.dims, a = idxOf(n, SG.obj.a, 0), b = idxOf(n, SG.obj.b, Math.min(1, d.c - 1));
    const roi = SG.frame.roi ? (QM() ? QM().rois(n) : n.rois || []).find(r => r.name === SG.frame.roi) : null;
    const cls = SG.classes.map(c => ({name: c.name, col: c.col, rules: c.rules.filter(r => r.f && (isFinite(parseFloat(r.lo)) || isFinite(parseFloat(r.hi)))).map(r => ({f: r.f.replace(/^(mean|sum|max|min|sd)@(.+)$/, (m, f, k) => f + idxOf(n, k, 0)), lo: isFinite(parseFloat(r.lo)) ? +r.lo : null, hi: isFinite(parseFloat(r.hi)) ? +r.hi : null}))}));
    return {
      mode: d3(n) ? '3d' : '2d', z: AN.pos.z, t: AN.pos.t, m: AN.pos.m, proj: SG.proj, align: {on: SG.align, ref: idxOf(n, SG.aref, 0)},
      chans: n.disp.ch.map(ch => { const c = SG.ch[C.chKey(ch)] || defCh(); return c.thr.m === 'disp' ? {...c, thr: {...c.thr, v: ch.lo}} : c; }), obj: {a, op: SG.obj.op, b}, edits: n.segEdits || [],
      frame: {roi: roi && QM() ? QM().roiJson(roi) : null, border: SG.frame.border, zborder: SG.frame.zborder}, size: {min: +SG.size.min || 0, max: +SG.size.max || 0},
      conn: d3(n) ? (SG.conn === 'full' ? 26 : 6) : (SG.conn === 'full' ? 8 : 4),
      ref: {on: SG.ref.on, a: idxOf(n, SG.ref.a, Math.min(1, d.c - 1)), op: SG.ref.op, b: idxOf(n, SG.ref.b, 0), min: +SG.ref.min || 0, max: +SG.ref.max || 0, need: SG.ref.need},
      classes: cls, ...C.lvArgs(n), mch: SG.mch ? n.disp.ch.map((ch, i) => SG.mch.includes(C.chKey(ch)) ? i : -1).filter(i => i >= 0) : null,
    };
  }
  const stageFor = s => s <= 3 ? 'thr' : s === 4 ? 'bin' : s === 5 ? 'mask' : s <= 8 ? 'obj' : 'meas';
  const whatFor = s => s === 2 ? (ST.preview ? 'pre' : null) : s === 3 ? 'mask' : s === 4 ? 'bin' : s === 5 ? 'logic' : s >= 6 ? 'obj' : null;

  /* ---------- 화면 ---------- */
  const STEPS = [
    [1, '이미지 등록', '분석할 사진의 면(Z 면·Z 투영·3D)과 채널 정렬'], [2, 'Pre-filter', '배경 빼기·부드럽게 (채널마다)'], [3, 'Threshold', '신호와 배경을 나누는 값 (채널마다)'],
    [4, 'Binary', 'Opening·Closing·Fill holes·Split touching (채널마다)'], [5, '채널 논리', '객체로 쓸 채널 또는 두 채널의 AND·OR·빼기'], [6, '수동 편집', '객체 지우기·자르기·더하기·지우개'],
    [7, '측정 범위·테두리', '측정할 영역(ROI)과 가장자리에 닿은 객체 빼기, 크기 거르기'], [8, 'Reference', '부모 객체(예: 세포) 안의 자식 객체(예: 점) 세기'], [9, '분류', '크기·원형도·세기 규칙으로 객체 나누기'],
    [10, '측정표', '객체마다·요약 측정'], [11, '설정 저장·리포트', '설정 파일, Excel 리포트, 객체를 ROI·사본으로'],
  ];
  const pane = $a('#aAnal');
  pane.innerHTML = '<div class="sgtop"><div class="sghead" id="sgHead"></div><button class="sghelpb" id="sgHelpBtn" aria-label="분석 사용 설명서" data-tip="분석 사용 설명서: 쓰는 순서와 설정마다 설명">?</button></div><div class="sgsteps" id="sgSteps"></div><p class="note sgmsg" id="sgMsg" data-noi18n></p>';
  const dock = $a('#aDock2');
  dock.innerHTML = `<div class="dkgrip" id="sgGrip" data-tip="끌어서 높이 바꾸기"></div>
    <div class="dkh"><div class="dktabs" role="tablist"><button data-dt="obj">객체</button><button data-dt="sum">요약</button><button data-dt="par">부모 객체</button><button data-dt="img">사진별 요약</button></div>
    <span class="sp"></span><span id="sgOpts"></span><button id="sgCsv" data-tip="이 표를 CSV로 저장">CSV</button><button id="sgXlsx" data-tip="모든 분석 결과를 Excel 리포트(.xlsx)로 저장: 사진별 요약 · 객체 · 부모 객체 · 분류 · 설정">Excel</button><button id="sgMin" aria-label="결과 창 접기" data-tip="결과 창 접기·펴기">▾</button></div>
    <div class="dkb" id="sgB"></div>`;
  dock.style.setProperty('--dkh', ST.h + 'px');

  const msg = t => { $a('#sgMsg').textContent = t || ''; };
  function row(lab, ctrl, tp) { const r = el('div', 'row'); const l = el('label', '', lab); if (tp) tip(l, tp); r.append(l, ctrl); return r; }
  function num(v, f, o = {}) { const i = el('input'); i.type = 'number'; i.step = o.step || 'any'; if (o.min != null) i.min = o.min; if (o.max != null) i.max = o.max; i.value = v ?? ''; i.onchange = () => { f(i.value === '' ? 0 : +i.value); changed(); }; return i; }
  function chk(lab, v, f, tp) { const l = el('label', 'chk'); const c = el('input'); c.type = 'checkbox'; c.checked = !!v; c.onchange = () => { f(c.checked); changed(); }; l.append(c, el('span', '', lab)); if (tp) tip(l, tp); return l; }
  function chanSelect(n, key, def, f) { const s = el('select'); s.setAttribute('data-noi18n', ''); n.disp.ch.forEach((ch, i) => s.append(new Option((i + 1) + '. ' + ch.name, C.chKey(ch)))); s.value = n.disp.ch[idxOf(n, key, def)] ? C.chKey(n.disp.ch[idxOf(n, key, def)]) : ''; s.onchange = () => { f(s.value); changed(); render(); }; return s; }
  function chanTabs(n) {   // 채널마다 설정하는 단계(2~4): 고칠 채널 고르기
    const w = el('div', 'sgch');
    n.disp.ch.forEach((ch, i) => { const b = el('button', i === ST.cc ? 'on' : '', ch.name); b.setAttribute('data-noi18n', ''); b.style.setProperty('--cc', C.hexc(ch.col)); b.onclick = () => { ST.cc = i; render(); run(); }; w.append(b); });
    return w;
  }
  const OPS = [['only', '하나만', '채널 A의 객체만'], ['and', 'A AND B', '두 채널 모두 신호인 곳'], ['or', 'A OR B', '한 채널이라도 신호인 곳'], ['sub', 'A − B', 'A에서 B가 있는 곳을 뺌'], ['xor', 'A XOR B', '한 채널에만 신호인 곳']];
  const MTH = [['otsu', 'Otsu', '밝기 분포를 두 무리로 가장 잘 나누는 값'], ['triangle', 'Triangle', '배경이 넓고 신호가 적을 때 (형광에 알맞음)'], ['li', 'Li', '교차 엔트로피 최소: 약한 신호도 넣는 편'], ['yen', 'Yen', '최대 상관 기준'], ['isodata', 'IsoData', '두 무리 평균의 가운데 (Ridler–Calvard)'], ['disp', '보이는 곳 전부', 'min보다 밝은 곳 전부 (화면에서 검지 않은 곳). 왼쪽 막대의 min이 곧 임계값'], ['manual', '직접 입력', '값을 직접 넣거나 아래 Histogram을 눌러 정함']];

  function head(n) {
    const h = $a('#sgHead'); h.textContent = ''; if (!n) return;
    const d = n.meta.dims;
    const ms = mkSel([['2d', '2D'], ['3d', '3D', 'Z 면 전체를 한 덩어리로: 부피·표면적·구형도']], d3(n) ? '3d' : '2d', v => { if (v === '3d' && d.z < 2) { toast('Z 면이 하나뿐이라 3D 분석을 할 수 없음'); render(); return; } SG.mode = v; changed(); render(); });
    if (d.z < 2) ms.classList.add('dis');
    const b1 = el('button', 'sgrun', '다시 계산'); tip(b1, '지금 단계까지 다시 계산 (설정을 바꾸면 저절로 계산됨)'); b1.onclick = () => run(true);
    const sh = chk('결과 겹쳐 보기', ST.show, v => { ST.show = v; }, '사진 위에 마스크·객체를 겹쳐 그림'); sh.querySelector('input').onchange = e => { ST.show = e.target.checked; C.draw(); };
    const op = el('input'); op.type = 'range'; op.min = 0.05; op.max = 0.8; op.step = 0.05; op.value = ST.fill; op.oninput = () => { ST.fill = +op.value; C.draw(); }; tip(op, '겹쳐 그린 색의 진하기');
    h.append(ms, b1, sh, op);
  }
  function stepBody(k, n) {
    const B = el('div', 'sgbody'), d = n.meta.dims, cs = chSet(n, Math.min(ST.cc, d.c - 1)), L = (lab, ctrl, tp) => B.append(row(lab, ctrl, tp));
    if (k === 1) {
      if (!d3(n) && d.z > 1) L('면', (() => mkSel([['none', '지금 Z 면'], ['max', 'Z 최대 투영', '모든 Z 면에서 화소마다 가장 밝은 값'], ['mean', 'Z 평균 투영']], SG.proj, v => { SG.proj = v; changed(); }))());
      if (d3(n)) B.append(el('p', 'note', '3D · Z ' + d.z + ' · ' + tr('Z 간격') + ' ' + (n.meta.sz > 0 ? nf(n.meta.sz, 4) + ' µm' : tr('모름 (XY 화소 크기로 봄)'))));
      if (d.c > 1) {
        B.append(chk('채널 위치 맞추기 (정렬)', SG.align, v => { SG.align = v; }, '채널 사이 어긋남을 이미지 비교(위상 상관)로 재서 기준 채널에 맞춤. 측정 값도 맞춘 채널로'));
        if (SG.align) L('기준 채널', chanSelect(n, SG.aref, 0, v => { SG.aref = v; }));
        const sh = ST.last && ST.last.n === n.id && ST.last.r.shifts; if (SG.align && sh) { const p = el('p', 'note'); p.setAttribute('data-noi18n', ''); p.textContent = Object.entries(sh).map(([c, s]) => n.disp.ch[+c].name + ': x ' + (s[0] >= 0 ? '+' : '') + nf(s[0], 3) + ', y ' + (s[1] >= 0 ? '+' : '') + nf(s[1], 3) + ' px').join(' · '); B.append(p); }
      }
      B.append(el('p', 'note', '여러 사진: 목록에서 함께 고르면 ‘측정’이 고른 사진 모두에 적용됨. 채널 설정은 형광(파장·이름)마다 저장돼 같은 형광이면 그대로 씀.'));
    } else if (k === 2) {
      B.append(chanTabs(n));
      L('배경 빼기 (Rolling ball, px)', num(cs.pre.bg, v => cs.pre.bg = Math.max(0, v), {min: 0, step: 1}), '공 반지름 (px). 0이면 하지 않음. 가장 큰 객체보다 크게');
      L('부드럽게', mkSel([['none', '없음'], ['gauss', 'Gaussian', 'σ (px)만큼 흐리게: 잡음을 줄임'], ['median', 'Median', '반지름 (px) 안의 중앙값: 점 잡음에 강함']], cs.pre.sm, v => { cs.pre.sm = v; changed(); render(); }));
      if (cs.pre.sm !== 'none') L(cs.pre.sm === 'gauss' ? 'σ (px)' : '반지름 (px)', num(cs.pre.s, v => cs.pre.s = Math.max(0, v), {min: 0, step: 0.5}));
      const pv = chk('미리 보기 (처리한 채널)', ST.preview, v => { ST.preview = v; }, '사진 대신 Pre-filter를 거친 이 채널을 보여 줌'); B.append(pv);
    } else if (k === 3) {
      B.append(chanTabs(n));
      L('방법', mkSel(MTH, cs.thr.m, v => { cs.thr.m = v; if (v === 'manual' && !(cs.thr.v > 0)) { const t = lastThr(n, ST.cc); if (t) cs.thr.v = +nf(t.t, 6).replace(/,/g, ''); } changed(); render(); }));
      if (cs.thr.m === 'manual') L('값', num(cs.thr.v, v => cs.thr.v = v), '이 값보다 크면 신호 (어두운 객체면 이 값 이하). 계산 기준이 보이는 사진이면 min을 0으로 본 값');
      B.append(chk('어두운 객체 (밝은 바탕)', cs.thr.dark, v => { cs.thr.dark = v; }, '명시야처럼 배경보다 어두운 것을 객체로'));
      const hc = el('canvas', 'sghist'); hc.height = 110; tip(hc, '눌러서 임계값을 직접 정함 (방법이 ‘직접 입력’으로 바뀜). 세로축은 log'); B.append(hc);
      hc.onpointerdown = e => { const t = lastThr(n, ST.cc); if (!t) return; const r = hc.getBoundingClientRect(); cs.thr.m = 'manual'; cs.thr.v = +(t.lo + (t.hi - t.lo) * Math.min(1, Math.max(0, (e.clientX - r.left - 6) / (r.width - 12)))).toPrecision(6); changed(); render(); };
      requestAnimationFrame(() => drawHist(hc, n));
    } else if (k === 4) {
      B.append(chanTabs(n));
      L('Opening (px)', num(cs.bin.open, v => cs.bin.open = Math.max(0, v), {min: 0, step: 1}), '원 반지름만큼 깎았다 다시 키움: 작은 점·가는 선을 없앰');
      L('Closing (px)', num(cs.bin.close, v => cs.bin.close = Math.max(0, v), {min: 0, step: 1}), '원 반지름만큼 키웠다 다시 깎음: 작은 틈을 메움');
      B.append(chk('Fill holes', cs.bin.fill, v => { cs.bin.fill = v; }, '객체 안의 구멍을 메움 (3D는 면마다)'));
      B.append(chk('Split touching', cs.bin.split, v => { cs.bin.split = v; render(); }, '붙은 객체를 거리 지도 + watershed로 나눔 (둥근 핵에 알맞음)'));
      if (cs.bin.split) L('나누기 민감도 (px)', num(cs.bin.h, v => cs.bin.h = Math.max(0.05, v), {min: 0.05, step: 0.1}), 'h-maxima 높이: 작을수록 더 잘게 나눔 (보통 0.5~2)');
    } else if (k === 5) {
      L('채널 A', chanSelect(n, SG.obj.a, 0, v => { SG.obj.a = v; }));
      L('논리', mkSel(OPS, SG.obj.op, v => { SG.obj.op = v; changed(); render(); }));
      if (SG.obj.op !== 'only') L('채널 B', chanSelect(n, SG.obj.b, 1, v => { SG.obj.b = v; }));
      B.append(el('p', 'note', '채널마다 Threshold·Binary 설정은 2~4단계에서 그 채널을 골라 정함.'));
    } else if (k === 6) {
      const tb = el('div', 'sgtools');
      for (const [t, lab, tp] of [['del', '지우기', '객체를 눌러 지움'], ['cut', '자르기', '끌어서 선을 그으면 그 선으로 객체를 나눔'], ['add', '더하기', '끌어서 둘러싼 곳을 객체로 더함'], ['erase', '지우개', '끌어서 둘러싼 곳을 객체에서 뺌']]) {
        const b = el('button', ST.tool === t ? 'on' : '', lab); b.setAttribute('aria-pressed', ST.tool === t ? 'true' : 'false'); tip(b, tp); b.onclick = () => { ST.tool = ST.tool === t ? '' : t; ST.dr = null; C.wrapA.classList.toggle('qdraw', !!ST.tool); render(); }; tb.append(b);
      }
      B.append(tb);
      const ne = (n.segEdits || []).length, p = el('p', 'note', tr('편집 횟수') + ': ' + ne + (d3(n) ? ' · ' + tr('지금 Z 면에 적용') : '')); B.append(p);
      const bb = el('div', 'btns'), u = el('button', '', '마지막 편집 취소'), x = el('button', '', '편집 모두 지우기');
      u.disabled = !ne; x.disabled = !ne; u.onclick = () => { n.segEdits.pop(); changed(); render(); }; x.onclick = () => { n.segEdits = []; changed(); render(); }; bb.append(u, x); B.append(bb);
      B.append(el('p', 'note', '편집은 사진마다 따로 저장됨. 고른 객체는 Delete로도 지움.'));
    } else if (k === 7) {
      const rs = (n.rois || []).filter(r => r.type !== 'line' && r.type !== 'polyline'), fs = el('select'); fs.setAttribute('data-noi18n', ''); fs.append(new Option(tr('사진 전체'), ''));
      for (const r of rs) fs.append(new Option('ROI: ' + r.name, r.name)); fs.value = rs.some(r => r.name === SG.frame.roi) ? SG.frame.roi : ''; fs.onchange = () => { SG.frame.roi = fs.value; changed(); };
      L('측정 범위', fs, '정량 탭에서 그린 ROI 안에서만 분석 (임계값도 ROI 안 화소로 계산)');
      B.append(chk('테두리에 닿은 객체 빼기', SG.frame.border, v => { SG.frame.border = v; }, '사진 가장자리나 측정 범위 경계에 닿아 잘린 객체를 뺌'));
      if (d3(n)) B.append(chk('맨 위·아래 Z 면에 닿은 것도 빼기', SG.frame.zborder, v => { SG.frame.zborder = v; }));
      L('최소 크기 (' + unitA(n, d3(n)) + ')', num(SG.size.min, v => SG.size.min = Math.max(0, v), {min: 0}), '이보다 작은 객체는 뺌');
      L('최대 크기 (' + unitA(n, d3(n)) + ')', num(SG.size.max, v => SG.size.max = Math.max(0, v), {min: 0}), '0이면 제한 없음');
      L('연결', mkSel([['full', d3(n) ? '26방향' : '8방향', '대각선으로 닿아도 한 객체'], ['face', d3(n) ? '6방향' : '4방향', '변(면)으로 닿아야 한 객체']], SG.conn, v => { SG.conn = v; changed(); }));
    } else if (k === 8) {
      B.append(chk('부모 객체 쓰기', SG.ref.on, v => { SG.ref.on = v; render(); }, '예: 세포(부모) 안의 점(자식). 자식마다 부모 번호, 부모마다 자식 수'));
      if (SG.ref.on) {
        L('부모 채널 A', chanSelect(n, SG.ref.a, 1, v => { SG.ref.a = v; }));
        L('논리', mkSel(OPS, SG.ref.op, v => { SG.ref.op = v; changed(); render(); }));
        if (SG.ref.op !== 'only') L('부모 채널 B', chanSelect(n, SG.ref.b, 0, v => { SG.ref.b = v; }));
        L('부모 최소 크기 (' + unitA(n, d3(n)) + ')', num(SG.ref.min, v => SG.ref.min = Math.max(0, v), {min: 0}));
        B.append(chk('부모 밖 객체 빼기', SG.ref.need, v => { SG.ref.need = v; }, '어느 부모와도 겹치지 않는 자식 객체를 뺌'));
        B.append(el('p', 'note', '부모 채널의 Pre-filter·Threshold·Binary는 2~4단계에서 그 채널을 골라 정함. 자식은 가장 많이 겹친 부모에 속함.'));
      }
    } else if (k === 9) {
      const feats = featList(n);
      SG.classes.forEach((c, ci) => {
        const box = el('div', 'sgcls'), h = el('div', 'sgch2'), col = el('input'); col.type = 'color'; col.value = c.col; col.oninput = () => { c.col = col.value; changed(); };
        const nm = el('input'); nm.type = 'text'; nm.value = c.name; nm.setAttribute('data-noi18n', ''); nm.onchange = () => { c.name = nm.value.trim() || c.name; changed(); renderDock(); };
        const x = el('button', 'x', '×'); tip(x, '이 분류 지우기'); x.onclick = () => { SG.classes.splice(ci, 1); changed(); render(); }; h.append(col, nm, x); box.append(h);
        c.rules.forEach((r, ri) => {
          const rr = el('div', 'sgrule'), fsel = el('select'); for (const [k2, lab] of feats) fsel.append(new Option(lab, k2)); fsel.value = r.f; fsel.onchange = () => { r.f = fsel.value; changed(); };
          const lo = el('input'), hi = el('input'); for (const [i, k2] of [[lo, 'lo'], [hi, 'hi']]) { i.type = 'number'; i.step = 'any'; i.value = r[k2] ?? ''; i.placeholder = k2 === 'lo' ? tr('최소') : tr('최대'); i.onchange = () => { r[k2] = i.value; changed(); }; }
          const rx = el('button', 'x', '×'); rx.onclick = () => { c.rules.splice(ri, 1); changed(); render(); }; rr.append(fsel, lo, el('span', '', '~'), hi, rx); box.append(rr);
        });
        const ar = el('button', 'sm', '+ 규칙'); ar.onclick = () => { c.rules.push({f: feats[0][0], lo: '', hi: ''}); render(); }; box.append(ar); B.append(box);
      });
      const ac = el('button', '', '+ 분류 더하기'); ac.onclick = () => { SG.classes.push({name: tr('분류') + ' ' + (SG.classes.length + 1), col: CPAL[SG.classes.length % CPAL.length], rules: [{f: feats[0][0], lo: '', hi: ''}]}); render(); }; B.append(ac);
      B.append(el('p', 'note', '위에서부터 규칙을 모두 맞는 첫 분류에 넣음. 맞는 분류가 없으면 ‘미분류’(회색). 빈 칸은 제한 없음.'));
    } else if (k === 10) {
      const mc = el('div', 'sgmch'); mc.append(el('span', '', tr('세기를 잴 채널')));
      n.disp.ch.forEach(ch => { const k2 = C.chKey(ch), l = el('label', 'chk'), c = el('input'); c.type = 'checkbox'; c.checked = !SG.mch || SG.mch.includes(k2); c.onchange = () => { const all = n.disp.ch.map(x => C.chKey(x)); let cur = SG.mch || all.slice(); cur = c.checked ? [...new Set([...cur, k2])] : cur.filter(x => x !== k2); SG.mch = cur.length === all.length ? null : cur; changed(); }; const t = el('span', '', ch.name); t.setAttribute('data-noi18n', ''); l.append(c, t); mc.append(l); });
      B.append(mc);
      const bb = el('div', 'btns'), m1 = el('button', 'go', tr('측정') + C.cntTxt()); m1.setAttribute('data-noi18n', ''); tip(m1, '객체마다 모양·세기 측정. 목록에서 여러 장을 고르면 사진마다 같은 설정으로 (채널은 같은 형광끼리 맞춤)'); m1.onclick = measureAll; bb.append(m1); B.append(bb);
      B.append(el('p', 'note', '세기는 ‘계산 기준’에서 고른 값으로 잼 (Pre-filter는 객체를 찾는 데만 씀). 결과는 아래 결과 창에.'));
    } else if (k === 11) {
      const bb = el('div', 'btns');
      const xr = el('button', 'go', 'Excel 리포트'); xr.onclick = () => $a('#sgXlsx').click(); bb.append(xr); B.append(bb);
      const b2 = el('div', 'btns'), sv = el('button', '', '설정 저장'), ld = el('button', '', '설정 불러오기'); tip(sv, '분석 설정을 파일(.json)로 저장 (다른 실험에도 그대로 씀)'); sv.onclick = saveSettings; ld.onclick = loadSettings; b2.append(sv, ld); B.append(b2);
      const b3 = el('div', 'btns'), tr_ = el('button', '', '객체 → ROI'), cp = el('button', '', '객체 사진 사본'), cm = el('button', '', '마스크 사본');
      tip(tr_, '찾은 객체의 윤곽을 이 사진의 ROI로 만듦 (정량 탭에서 측정·Colocalization)'); tip(cp, '객체 번호 사진(16-bit)을 목록에 사본으로 추가 (OME-TIFF로 저장 가능)'); tip(cm, '객체 마스크(0/255, 8-bit)를 목록에 사본으로 추가');
      tr_.onclick = toRois; cp.onclick = () => toCopy('label'); cm.onclick = () => toCopy('binary'); b3.append(tr_, cp, cm); B.append(b3);
    }
    return B;
  }
  function render() {
    const n = curN(), box = $a('#sgSteps'); head(n); box.textContent = '';
    if (!n) { box.append(el('p', 'note', '사진을 열면 2D·3D 객체 분석을 할 수 있음')); return; }
    if (ST.cc >= n.disp.ch.length) ST.cc = 0;
    for (const [k, nm, tp] of STEPS) {
      const s = el('div', 'sgstep' + (k === ST.step ? ' on' : '')), h = el('button', 'sgh'); h.append(el('b', '', String(k)), el('span', '', nm), el('i', 'sgsum', stepSum(k, n))); tip(h, tp);
      h.onclick = () => { ST.step = ST.step === k ? k : k; ST.tool = k === 6 ? ST.tool : ''; C.wrapA.classList.toggle('qdraw', k === 6 && !!ST.tool); render(); run(); };
      s.append(h); if (k === ST.step) s.append(stepBody(k, n)); box.append(s);
    }
  }
  function stepSum(k, n) {
    const d = n.meta.dims, c = Math.min(ST.cc, d.c - 1), cs = SG.ch[keyOf(n, c)] || defCh(), nm = i => n.disp.ch[i] ? n.disp.ch[i].name : '';
    switch (k) {
      case 1: return (d3(n) ? '3D' : '2D' + (SG.proj !== 'none' && d.z > 1 ? ' · Z ' + (SG.proj === 'max' ? 'max' : 'mean') : '')) + (SG.align ? ' · ' + tr('정렬') : '');
      case 2: return nm(c) + ': ' + ([cs.pre.bg > 0 ? 'RB ' + cs.pre.bg : '', cs.pre.sm !== 'none' ? (cs.pre.sm === 'gauss' ? 'σ ' : 'r ') + cs.pre.s : ''].filter(Boolean).join(' · ') || tr('없음'));
      case 3: { const t = lastThr(n, c); return nm(c) + ': ' + (MTH.find(m => m[0] === cs.thr.m) || [0, ''])[1] + (t ? ' = ' + nf(t.t, 5) : ''); }
      case 4: return nm(c) + ': ' + ([cs.bin.open ? 'O' + cs.bin.open : '', cs.bin.close ? 'C' + cs.bin.close : '', cs.bin.fill ? 'Fill' : '', cs.bin.split ? 'Split' : ''].filter(Boolean).join(' · ') || tr('없음'));
      case 5: { const a = idxOf(n, SG.obj.a, 0), b = idxOf(n, SG.obj.b, 1); return SG.obj.op === 'only' ? nm(a) : nm(a) + ' ' + (OPS.find(o => o[0] === SG.obj.op) || [0, ''])[1].replace('A', '').replace('B', '').trim() + ' ' + nm(b); }
      case 6: return (n.segEdits || []).length ? tr('편집') + ' ' + n.segEdits.length : '';
      case 7: return (SG.frame.roi ? 'ROI ' + SG.frame.roi : tr('사진 전체')) + (SG.frame.border ? ' · ' + tr('테두리 빼기') : '');
      case 8: return SG.ref.on ? tr('부모') + ': ' + nm(idxOf(n, SG.ref.a, 1)) : tr('끔');
      case 9: return SG.classes.length ? SG.classes.length + ' ' + tr('분류') : '';
      case 10: { const r = ST.res.get(n.id); return r ? tr('객체') + ' ' + r.summary.n : ''; }
      default: return '';
    }
  }
  const lastThr = (n, c) => ST.last && ST.last.n === n.id && ST.last.r.ch && ST.last.r.ch[c];
  function drawHist(cv, n) {
    const t = lastThr(n, ST.cc), dpr = window.devicePixelRatio || 1, W = cv.clientWidth || 260, Hh = cv.clientHeight || 110; cv.width = W * dpr; cv.height = Hh * dpr; const g = cv.getContext('2d'); g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, W, Hh);
    if (!t || !t.hist) { g.fillStyle = C.cssColor('--mute'); g.font = '12px system-ui'; g.fillText(tr('계산 중…'), 8, 20); return; }
    const mx = Math.max(1, ...t.hist.map(v => Math.log1p(v))), x0 = 6, x1 = W - 6, y1 = Hh - 16, bw = (x1 - x0) / t.hist.length, col = n.disp.ch[ST.cc].col;
    g.fillStyle = 'rgba(' + col.join(',') + ',.55)'; t.hist.forEach((v, i) => { const h = Math.log1p(v) / mx * (y1 - 4); g.fillRect(x0 + i * bw, y1 - h, Math.max(1, bw), h); });
    g.strokeStyle = C.cssColor('--line'); g.strokeRect(x0 + 0.5, 2.5, x1 - x0, y1 - 2);
    const X = v => x0 + (v - t.lo) / (t.hi - t.lo || 1) * (x1 - x0); g.strokeStyle = C.cssColor('--acc'); g.lineWidth = 2; g.beginPath(); g.moveTo(X(t.t), 2); g.lineTo(X(t.t), y1); g.stroke();
    g.fillStyle = C.cssColor('--mute'); g.font = '10.5px system-ui'; g.textBaseline = 'top'; g.textAlign = 'left'; g.fillText(nf(t.lo, 4), x0, y1 + 2); g.textAlign = 'right'; g.fillText(nf(t.hi, 4), x1, y1 + 2);
    g.textAlign = 'center'; g.fillStyle = C.cssColor('--ink'); g.fillText(nf(t.t, 5) + ' · ' + nf(t.fg / t.total * 100, 3) + '%', Math.min(x1 - 40, Math.max(x0 + 40, X(t.t))), y1 + 2);
  }
  function featList(n) {
    const base = d3(n) ? [['vol', '부피'], ['surf', '표면적'], ['spher', '구형도'], ['eqd', '등가 지름'], ['bd', 'Z 두께 (면)']] : [['area', '면적'], ['circ', '원형도'], ['solid', 'Solidity'], ['ar', '종횡비'], ['major', '장축'], ['minor', '단축'], ['feret', 'Feret 최대'], ['perim', '둘레'], ['eqd', '등가 지름']];
    return [...base.map(([k, l]) => [k, tr(l)]), ...n.disp.ch.flatMap(ch => [['mean@' + C.chKey(ch), tr('평균') + ' ' + ch.name], ['sum@' + C.chKey(ch), tr('합') + ' ' + ch.name]])];
  }

  /* ---------- 계산 ---------- */
  let runT = 0, runK = 0;
  const resOf = (n, r, p) => ({img: n.id, name: C.fullName(n), group: n.group || '', unit: r.unit, d3: r.d3, rows: r.rows, nrows: r.nrows, prows: r.prows, summary: r.summary, mch: (p.mch || n.disp.ch.map((x, i) => i)).map(i => ({c: i, name: n.disp.ch[i].name, lv: p.lv ? p.lv[i] : null}))});
  const measureAll = () => C.selIds().length > 1 ? batch() : run(true, 'meas');
  function changed() { ST.ver++; C.schedule(); clearTimeout(runT); runT = setTimeout(() => run(), 280); }
  async function run(force, stage) {
    const n = curN(); if (!n || C.atab() !== 'anal') return; const k = ++runK, ver = ST.ver; stage = stage || stageFor(ST.step);
    if (stage !== 'meas' && ST.step >= 9) stage = 'meas';
    if (ST.job) aj('cancel', {job: ST.job}).catch(() => {}); ST.job = (Date.now() % 1e9) | 1; const job = ST.job;
    ST.busy = true; C.sec.classList.add('sgbusy'); msg(tr('계산 중…'));
    const t0 = performance.now();
    try {
      await C.ready(n); const p = spec(n), r = await aj('seg_run', {id: n.id, p, stage, c: ST.cc, job, rows: 3000});
      if (k !== runK) return;
      ST.last = {n: n.id, stage, r}; ST.okVer = ver;
      if (stage === 'meas') ST.res.set(n.id, resOf(n, r, p));
      msg(info(n, r) + ' · ' + nf((performance.now() - t0) / 1000, 2) + ' s');
      render(); if (stage === 'meas' || ST.dt !== 'obj' || ST.res.has(n.id)) renderDock(); C.draw();
    } catch (e) { if (k === runK) { msg(errMsg(e)); ST.okVer = -1; C.draw(); } }
    finally { if (k === runK) { ST.busy = false; C.sec.classList.remove('sgbusy'); } }
  }
  function info(n, r) {
    const a = [];
    const t = r.ch && r.ch[ST.cc]; if (t && ST.step <= 4) a.push(n.disp.ch[ST.cc].name + ': ' + tr('임계값') + ' ' + nf(t.t, 5) + ' · ' + tr('신호') + ' ' + nf((ST.step === 4 && t.fgBin != null ? t.fgBin : t.fg) / t.total * 100, 3) + '%');
    if (r.n != null) a.push(tr('객체') + ' ' + r.n + (r.npar != null ? ' · ' + tr('부모') + ' ' + r.npar : ''));
    return a.join(' · ');
  }
  // 사진 위에 겹칠 그림 (ana.js의 draw가 부름)
  async function overlay(n, rect, ow, oh) {
    if (!ST.show || ST.okVer !== ST.ver || !n || n.id !== AN.cur) return null; const what = whatFor(ST.step); if (!what) return null;
    const a = {id: n.id, p: spec(n), what, c: ST.cc, z: AN.pos.z, rect, ow, oh, fill: ST.fill, line: true, by: SG.classes.length ? 'class' : 'obj', sel: ST.sel, par: true};
    if (what === 'pre') { const t = lastThr(n, ST.cc); if (!t) return null; const q = pct(t); a.lo = q[0]; a.hi = q[1]; a.col = n.disp.ch[ST.cc].col; }
    else a.col = what === 'logic' ? [0, 230, 255] : contrast(n.disp.ch[ST.cc].col);
    const buf = await ab('seg_render', a); if (buf.byteLength !== ow * oh * 4) return null;
    const cv = Object.assign(document.createElement('canvas'), {width: ow, height: oh}); cv.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(buf), ow, oh), 0, 0);
    return {cv, opaque: what === 'pre', c: ST.cc};
  }
  function pct(t) { const tot = t.hist.reduce((a, b) => a + b, 0), q = f => { let s = 0; for (let i = 0; i < t.hist.length; i++) { s += t.hist[i]; if (s >= f * tot) return t.lo + (t.hi - t.lo) * (i + 0.5) / t.hist.length; } return t.hi; }; return [q(0.002), q(0.998)]; }
  const contrast = c => { const mag = c[0] > 150 && c[2] > 150 && c[1] < 120; return mag ? [255, 220, 0] : [255, 50, 200]; };

  /* ---------- 마우스: 수동 편집 · 객체 고르기 ---------- */
  const tolPx = 2;
  function addEdit(n, e) { if (!n.segEdits) n.segEdits = []; if (d3(n)) e.z = AN.pos.z; n.segEdits.push(e); ST.sel = 0; changed(); render(); }
  const H = {
    down(e, x, y) {
      const n = curN(); if (!n || e.button !== 0) return false;
      if (ST.step === 6 && ST.tool) {
        if (ST.tool === 'del') { addEdit(n, {k: 'del', x: Math.floor(x), y: Math.floor(y)}); return true; }
        ST.dr = {k: ST.tool, pts: [[x, y]]}; return true;
      }
      if (ST.step >= 6 && ST.okVer === ST.ver) pick(n, x, y);
      return false;
    },
    move(e, x, y) {
      const d = ST.dr; if (!d) return false; const l = d.pts[d.pts.length - 1];
      if (Math.hypot(x - l[0], y - l[1]) * AN.v.s >= tolPx) { d.pts.push([x, y]); C.repaint(); }
      return true;
    },
    up() {
      const d = ST.dr, n = curN(); if (!d || !n) return false; ST.dr = null;
      const p = d.pts.map(([a, b]) => [Math.round(a * 100) / 100, Math.round(b * 100) / 100]);
      if (d.k === 'cut' && p.length >= 2) addEdit(n, {k: 'cut', pts: p, w: Math.max(1.5, 1.5 / AN.v.s)});
      else if ((d.k === 'add' || d.k === 'erase') && p.length >= 3) addEdit(n, {k: d.k, pts: p});
      else C.repaint();
      return true;
    },
    dbl() { return ST.step === 6 && !!ST.tool; },
    key(e) {
      const n = curN(); if (!n) return false;
      if (e.key === 'Escape') { if (ST.dr) { ST.dr = null; C.repaint(); return true; } if (ST.tool) { ST.tool = ''; C.wrapA.classList.remove('qdraw'); render(); return true; } if (ST.sel) { ST.sel = 0; C.draw(); return true; } return false; }
      if ((e.key === 'Delete' || e.key === 'Backspace') && ST.sel && ST.selPt) { addEdit(n, {k: 'del', x: ST.selPt[0], y: ST.selPt[1]}); return true; }
      return false;
    },
    ctx(e, x, y) {
      const n = curN(); if (!n || ST.step < 6 || ST.okVer !== ST.ver) return false;
      (async () => { const r = await aj('seg_pick', {id: n.id, p: spec(n), x, y, z: AN.pos.z}).catch(() => null); if (!r || !r.obj) return; ST.sel = r.obj; ST.selPt = [Math.floor(x), Math.floor(y)]; C.draw(); renderDock(); ctxMenu(e.clientX, e.clientY, [{label: tr('객체') + ' ' + r.obj + ' ' + tr('지우기'), tip: '수동 편집으로 지움 (6단계에서 되돌릴 수 있음)', on: () => addEdit(n, {k: 'del', x: Math.floor(x), y: Math.floor(y)})}]); })();
      return true;
    },
  };
  async function pick(n, x, y) {
    try { const r = await aj('seg_pick', {id: n.id, p: spec(n), x, y, z: AN.pos.z}); ST.sel = r.obj || 0; ST.selPt = r.obj ? [Math.floor(x), Math.floor(y)] : null; C.draw(); if (ST.sel) { ST.dt = 'obj'; if (!ST.open) setOpen(true); renderDock(); } } catch (e) {}
  }
  function vec(g, M) {   // 그리는 중인 편집 선
    const d = ST.dr; if (!d || d.pts.length < 1) return; g.save(); g.lineJoin = 'round';
    g.beginPath(); d.pts.forEach(([x, y], i) => i ? g.lineTo(M.x(x), M.y(y)) : g.moveTo(M.x(x), M.y(y))); if (d.k !== 'cut') g.closePath();
    g.setLineDash([5 * M.dpr, 4 * M.dpr]); g.strokeStyle = '#000'; g.lineWidth = 3 * M.dpr; g.stroke(); g.strokeStyle = d.k === 'erase' || d.k === 'cut' ? '#ff5050' : '#7cff4f'; g.lineWidth = 1.5 * M.dpr; g.stroke(); g.restore();
  }

  /* ---------- 결과 창 ---------- */
  const F2 = [['id', 'ID'], ['cls', '분류'], ['parent', '부모'], ['area', '면적', 'A'], ['perim', '둘레', 'L'], ['circ', '원형도', '', '4π·면적 ÷ 둘레² (1 = 원, 1을 넘으면 1로)'], ['solid', 'Solidity', '', '면적 ÷ 볼록 껍질 면적 (오목할수록 작음)'], ['round', 'Roundness', '', '4·면적 ÷ (π·장축²)'], ['ar', '종횡비', '', '장축 ÷ 단축'],
    ['major', '장축', 'L', '같은 2차 모멘트 타원의 장축 (scikit-image와 같음)'], ['minor', '단축', 'L'], ['angle', '각도', '°', '장축이 가로축과 이루는 각 (반시계, 0–180°)'], ['ecc', '이심률', '', '0 = 원, 1에 가까울수록 길쭉함'], ['feret', 'Feret 최대', 'L', '가장 긴 지름 (볼록 껍질)'], ['feretmin', 'Feret 최소', 'L', '가장 좁은 폭'], ['eqd', '등가 지름', 'L', '같은 면적 원의 지름'], ['x', 'X', 'L', '무게중심'], ['y', 'Y', 'L', '무게중심']];
  const F3 = [['id', 'ID'], ['cls', '분류'], ['parent', '부모'], ['vol', '부피', 'V'], ['surf', '표면적', 'A', 'Marching cubes (scikit-image와 같은 방식). 화소 계단 때문에 실제 곡면보다 크게 나오는 편'], ['spher', '구형도', '', 'π^(1/3)·(6V)^(2/3) ÷ 표면적 (1 = 구). 표면적이 크게 잡혀 작게 나오는 편 — 같은 조건끼리 비교'],
    ['eqd', '등가 지름', 'L', '같은 부피 구의 지름'], ['x', 'X', 'L'], ['y', 'Y', 'L'], ['z', 'Z', 'L'], ['bd', 'Z 두께', '면', '객체가 걸친 Z 면 수']];
  const CHF = [['mean', '평균'], ['sd', 'SD'], ['min', '최소'], ['max', '최대'], ['sum', '합', '', '세기 합 (RawIntDen)']];
  function objCols(R) {
    const u = R.unit === 'µm', U = {A: u ? 'µm²' : 'px²', V: u ? 'µm³' : 'px³', L: u ? 'µm' : 'px'};
    const base = (R.d3 ? F3 : F2).map(([k, l, uu, tp]) => ({k, l: tr(l) + (uu ? ' (' + (U[uu] || uu) + ')' : ''), tip: tp}));
    const cl = base.find(c => c.k === 'cls'); cl.f = r => r.cls ? (SG.classes[r.cls - 1] || {}).name || r.cls : tr('미분류'); cl.t = 1;
    return [...base, ...R.mch.flatMap(m => CHF.map(([k, l, _u, tp]) => ({k: k + m.c, l: tr(l) + ' ' + m.name, tip: tp})))];
  }
  const cellTxt = v => v == null || (typeof v === 'number' && !isFinite(v)) ? '-' : typeof v === 'number' ? nf(v, 4) : String(v);
  function table(cols, rows, opt = {}) {
    const t = el('table', 'qtab'), hd = el('tr');
    cols.forEach(c => { const th = el('th', c.t ? 't' : '', c.l); if (c.tip) tip(th, c.tip); if (opt.sort) { th.onclick = () => opt.sort(c.k); if (ST.sortCol === c.k) th.append(el('span', 'sa', ST.sortDir > 0 ? ' ▲' : ' ▼')); } hd.append(th); });
    t.append(hd);
    for (const r of rows) { const tr_ = el('tr'); if (opt.cls) tr_.className = opt.cls(r) || ''; cols.forEach(c => { const v = c.f ? c.f(r) : r[c.k]; const td = el('td', c.t ? 't' : '', cellTxt(v)); if (c.t) td.setAttribute('data-noi18n', ''); tr_.append(td); }); if (opt.click) tr_.onclick = () => opt.click(r); t.append(tr_); }
    return t;
  }
  const sorted = (rows, cols) => { if (!ST.sortCol) return rows; const c = cols.find(x => x.k === ST.sortCol), v = r => c && c.f ? c.f(r) : r[ST.sortCol]; return rows.slice().sort((a, b) => { const x = v(a), y = v(b); const d = typeof x === 'number' && typeof y === 'number' ? x - y : String(x ?? '').localeCompare(String(y ?? ''), undefined, {numeric: true}); return d * ST.sortDir; }); };
  const setSort = k => { if (ST.sortCol === k) { if (ST.sortDir > 0) ST.sortDir = -1; else { ST.sortCol = null; ST.sortDir = 1; } } else { ST.sortCol = k; ST.sortDir = 1; } renderDock(); };
  function goObj(R, r) {
    ST.sel = r.id; const n = node(R.img); if (n && n.id === AN.cur && r.bw) { const cx = r.bx + r.bw / 2, cy = r.by + r.bh / 2; AN.v.cx = cx; AN.v.cy = cy; const P = C.panels()[0]; const s = Math.min(P.w / (r.bw * 4), P.h / (r.bh * 4)); if (AN.v.s < s * 0.5 || AN.v.s > s * 4) AN.v.s = Math.min(16, Math.max(0.02, s)); if (R.d3 && r.bz != null) { AN.pos.z = Math.round(r.bz + (r.bd || 1) / 2 - 0.5); } }
    ST.selPt = null; C.draw(); renderDock();
  }
  function lvWarn(all, redo) {   // 사진마다 min·max가 다름 · max로 잘린 화소가 많음
    const by = new Map(); let clip = 0; for (const R of all) { for (const m of R.mch) { if (!by.has(m.name)) by.set(m.name, new Set()); by.get(m.name).add(JSON.stringify(m.lv || null)); } for (const c of R.summary.chans || []) clip = Math.max(clip, c.clip || 0); }
    const a = [], diff = all.length > 1 && [...by.values()].some(x => x.size > 1); if (diff) a.push(tr('사진마다 min·max(계산 기준)가 다름. 값을 서로 비교하려면 min·max를 같게 맞춰야 함.'));
    if (clip > 0.01) a.push(tr('max보다 밝아 max 값으로 계산된 화소가 많은 곳이 있음. 세기를 비교하려면 max를 올려야 함. 가장 많은 곳') + ': ' + nf(clip * 100, 3) + '%');
    if (!a.length) return null; const p = el('p', 'dkwarn', a.join(' ')); p.setAttribute('data-noi18n', ''); if (diff && AN.basis === 'disp') { const b = el('button', '', tr('같은 min·max로 다시 계산')); tip(b, '지금 보고 있는 사진의 min·max를 표에 있는 사진 모두에 맞춘 뒤(같은 형광 채널끼리) 다시 계산함'); b.onclick = () => { const n = curN(); if (!n) return; const ids = [...new Set(all.map(R => R.img))].filter(i => node(i)); C.applyDisp(n, ids); redo(ids); }; p.append(b); } return p;
  }
  const lvAll = R => R.mch.every(m => !m.lv) ? tr('원래 값') : R.mch.map(m => m.name + ' ' + (m.lv ? nf(m.lv[0], 5) + '–' + nf(m.lv[1], 5) : tr('원래 값'))).join(', ');
  function sumRows(R) {
    const S = R.summary, u = R.unit === 'µm', A = R.d3 ? (u ? 'µm³' : 'px³') : (u ? 'µm²' : 'px²'), out = [];
    const add = (k, v, tp) => out.push({k: tr(k), v, tp});
    add('객체 수', S.n); add(R.d3 ? '총 부피' : '총 면적', S.total); add(R.d3 ? '평균 부피' : '평균 면적', S.mean); add('SD', S.sd); add('중앙값', S.median);
    add((R.d3 ? '부피 비율' : '면적 비율') + ' (%)', S.frac, '객체 합 ÷ 측정 범위(사진 전체 또는 ROI) × 100'); out.push({k: tr('측정 범위') + ' (' + A + ')', v: S.frame});
    if (S.dens != null) out.push({k: tr('밀도') + ' (/' + (R.d3 ? 'mm³' : 'mm²') + ')', v: S.dens});
    for (const c of S.chans || []) { const m = R.mch.find(x => x.c === c.c); out.push({k: tr('객체 평균 세기') + ' · ' + (m ? m.name : c.c), v: c.mean}); }
    if (S.classes && S.classes.length) { for (const c of S.classes) out.push({k: tr('분류') + ': ' + c.name, v: c.n + ' (' + nf(c.pct, 3) + '%)'}); add('미분류', S.none); }
    if (S.parents) { add('부모 객체 수', S.parents.n); add('자식이 있는 부모', S.parents.withChild); add('부모당 평균 자식 수', S.parents.meanChild); }
    add('계산 기준', lvAll(R)); return out;
  }
  function renderDock() {
    dock.querySelectorAll('.dktabs button').forEach(b => b.setAttribute('aria-selected', b.dataset.dt === ST.dt ? 'true' : 'false'));
    const B = $a('#sgB'), O = $a('#sgOpts'); B.textContent = ''; O.textContent = ''; if (!ST.open) return;
    const n = curN(), R = n && ST.res.get(n.id), empty = t => B.append(el('p', 'note dkempty', t));
    if (ST.dt === 'obj') {
      if (!R) return empty('10단계 ‘측정’을 누르거나 9단계 이후로 가면 객체마다 값이 여기에 나옴');
      const cols = objCols(R), info = el('div', 'dkinfo'); info.setAttribute('data-noi18n', ''); info.textContent = R.name + ' · ' + tr('객체 수') + ': ' + R.summary.n + (R.nrows > R.rows.length ? ' · ' + tr('표에 보이는 수') + ': ' + R.rows.length + ' (' + tr('Excel에는 모두') + ')' : '') + ' · ' + tr('계산 기준') + ': ' + lvAll(R); const w = lvWarn([R]); if (w) B.append(w);
      B.append(info, table(cols, sorted(R.rows, cols), {sort: setSort, click: r => goObj(R, r), cls: r => r.id === ST.sel ? 'cur' : ''}));
      const cur = B.querySelector('tr.cur'); if (cur) cur.scrollIntoView({block: 'nearest'});
    } else if (ST.dt === 'sum') {
      if (!R) return empty('측정하면 이 사진의 요약이 나옴');
      const rows = sumRows(R); B.append(table([{k: 'k', l: tr('항목'), t: 1}, {k: 'v', l: tr('값')}], rows));
    } else if (ST.dt === 'par') {
      if (!R || !R.prows || !R.prows.length) return empty('8단계에서 부모 객체를 켜고 측정하면 부모마다 자식 수가 나옴');
      const u = R.unit === 'µm', A = R.d3 ? (u ? 'µm³' : 'px³') : (u ? 'µm²' : 'px²');
      const cols = [{k: 'id', l: 'ID'}, {k: 'area', l: tr(R.d3 ? '부피' : '면적') + ' (' + A + ')'}, {k: 'nchild', l: tr('자식 수')}, {k: 'carea', l: tr('자식 합') + ' (' + A + ')'}, {k: 'cfrac', l: tr('자식 비율') + ' (%)'}, {k: 'x', l: 'X'}, {k: 'y', l: 'Y'}];
      B.append(table(cols, sorted(R.prows, cols), {sort: setSort}));
    } else if (ST.dt === 'img') {
      const all = [...ST.res.values()]; if (!all.length) return empty('목록에서 여러 장을 함께 고르고 10단계 ‘측정’을 누르면 사진마다 요약이 나옴');
      const cols = imgCols(all), w = lvWarn(all, batch); if (w) B.append(w); B.append(table(cols, sorted(all.map(imgRow), cols), {sort: setSort, click: r => node(r.img) && C.select(r.img), cls: r => r.img === AN.cur ? 'cur' : ''}));
    }
  }
  function imgCols(all) {
    const d3_ = all.some(r => r.d3), chs = [...new Set(all.flatMap(r => r.mch.map(m => m.name)))], cls = SG.classes.map(c => c.name);
    return [{k: 'name', l: tr('사진'), t: 1}, {k: 'group', l: tr('그룹'), t: 1}, {k: 'n', l: tr('객체 수')}, {k: 'total', l: tr(d3_ ? '총 부피' : '총 면적')}, {k: 'mean', l: tr(d3_ ? '평균 부피' : '평균 면적')}, {k: 'frac', l: tr(d3_ ? '부피 비율' : '면적 비율') + ' (%)'}, {k: 'dens', l: tr('밀도')},
      ...chs.map(c => ({k: 'm:' + c, l: tr('평균 세기') + ' ' + c})), ...cls.map(c => ({k: 'c:' + c, l: c})), {k: 'np', l: tr('부모 수')}, {k: 'lv', l: tr('계산 기준'), t: 1}];
  }
  function imgRow(R) {
    const S = R.summary, o = {img: R.img, name: R.name, group: (node(R.img) || {}).group ?? R.group, n: S.n, total: S.total, mean: S.mean, frac: S.frac, dens: S.dens, np: S.parents ? S.parents.n : null, lv: lvAll(R)};
    for (const c of S.chans || []) { const m = R.mch.find(x => x.c === c.c); if (m) o['m:' + m.name] = c.mean; }
    for (const c of S.classes || []) o['c:' + c.name] = c.n;
    return o;
  }
  function setOpen(v) { ST.open = v; try { localStorage.setItem('ana.dock2open', v ? '1' : '0'); } catch (e) {} dock.classList.toggle('min', !v); $a('#sgMin').textContent = v ? '▾' : '▴'; requestAnimationFrame(() => { renderDock(); window.dispatchEvent(new Event('resize')); }); }
  dock.querySelectorAll('.dktabs button').forEach(b => b.onclick = () => { ST.dt = b.dataset.dt; ST.sortCol = null; if (!ST.open) setOpen(true); else renderDock(); });
  $a('#sgMin').onclick = () => setOpen(!ST.open);
  let gy = null; $a('#sgGrip').addEventListener('pointerdown', e => { gy = {y: e.clientY, h: ST.h}; e.target.setPointerCapture(e.pointerId); });
  $a('#sgGrip').addEventListener('pointermove', e => { if (!gy) return; ST.h = Math.max(140, Math.min(C.sec.clientHeight - 220, gy.h - (e.clientY - gy.y))); dock.style.setProperty('--dkh', ST.h + 'px'); window.dispatchEvent(new Event('resize')); });
  $a('#sgGrip').addEventListener('pointerup', () => { if (gy) { gy = null; try { localStorage.setItem('ana.dock2h', ST.h); } catch (e) {} renderDock(); } });

  /* ---------- 여러 사진 · 저장 · 리포트 ---------- */
  async function batch(ids) {
    ids = Array.isArray(ids) ? ids : C.selIds(); if (!ids.length || ST.busy) return; ST.busy = true; C.sec.classList.add('sgbusy'); let ok = 0; const fails = [];
    for (let i = 0; i < ids.length; i++) {
      const n = node(ids[i]); if (!n) continue; msg('(' + (i + 1) + '/' + ids.length + ') ' + n.name);
      const miss = [SG.obj.a, SG.obj.op !== 'only' ? SG.obj.b : '', SG.ref.on ? SG.ref.a : ''].filter(k => k && idxOf(n, k, -1) < 0 && !n.disp.ch.some(ch => C.chKey(ch) === k));
      if (miss.length) { fails.push(n.name + ': ' + tr('맞는 형광 채널이 없음')); continue; }
      try { await C.ready(n); const p = spec(n), r = await aj('seg_run', {id: n.id, p, stage: 'meas', c: 0, rows: 100000}); ST.res.set(n.id, resOf(n, r, p)); ok++; }
      catch (e) { fails.push(n.name + ': ' + errMsg(e)); }
    }
    ST.busy = false; C.sec.classList.remove('sgbusy'); msg(''); ST.dt = 'img'; if (!ST.open) setOpen(true); renderDock(); render(); run();
    toast(tr('분석함') + ' — ' + tr('사진') + ': ' + ok + '/' + ids.length + (fails.length ? ' · ' + fails.join(' / ') : ''));
  }
  function settingsJson() { return {format: 'micrograph-editor-analysis', version: 1, settings: SG}; }
  async function saveSettings() {
    const n = curN(); const p = await T.dialog.save({title: tr('분석 설정 저장'), defaultPath: joinP(outDir || lastDir || '', (n ? C.safeName(n.name) + '_' : '') + 'analysis.json'), filters: [{name: 'JSON', extensions: ['json']}]}); if (!p) return;
    try { await T.fs.writeFile(p, new TextEncoder().encode(JSON.stringify(settingsJson(), null, 1))); toast('분석 설정 저장함: ' + p); } catch (e) { toast(errMsg(e)); }
  }
  async function loadSettings() {
    const r = await T.dialog.open({multiple: false, title: tr('분석 설정 불러오기'), defaultPath: lastDir || undefined, filters: [{name: 'JSON', extensions: ['json']}]}); if (!r) return;
    try { const j = JSON.parse(await T.fs.readTextFile(Array.isArray(r) ? r[0] : r)); if (!j || j.format !== 'micrograph-editor-analysis' || !j.settings) throw new Error(tr('분석 설정 파일이 아님')); SG = {...SG0(), ...j.settings}; changed(); render(); toast('분석 설정 불러옴'); } catch (e) { toast(errMsg(e)); }
  }
  async function toRois() {
    const n = curN(); if (!n || !QM()) return; if (d3(n)) toast('3D: 지금 Z 면의 객체 윤곽으로 ROI를 만듦');
    try {
      const r = await aj('seg_rois', {id: n.id, p: spec(n), z: AN.pos.z, eps: 0.7, limit: 2000}); if (!r.rois.length) return toast('객체가 없음');
      for (const q of r.rois) window.__quant.addRoi(n, 'poly', {pts: q.pts}, {quiet: true, name: 'Obj ' + q.id});
      window.__quant.renumber(n); C.renderTree(); C.commit(); toast(tr('객체를 ROI로 만듦') + ': ' + r.rois.length + (r.more ? ' (' + tr('많아서 앞부분만') + ')' : '') + ' — ' + tr('정량 탭에서 측정할 수 있음'));
    } catch (e) { toast(errMsg(e)); }
  }
  async function toCopy(kind) {
    const n = curN(); if (!n) return;
    try {
      const r = await aj('seg_mask', {id: n.id, p: spec(n), kind}); const x = r.items[0];
      const m = C.addNode(x.id, x.meta, n.id, n.file, '', {name: tr(kind === 'binary' ? '분석 마스크' : '분석 객체 번호'), op: 'segmask'});
      m.disp.ch[0] = {...m.disp.ch[0], name: kind === 'binary' ? 'Mask' : 'Objects', col: [255, 255, 255], lo: 0, hi: kind === 'binary' ? 255 : Math.max(1, (ST.res.get(n.id) || {summary: {n: 1}}).summary.n), auto: false};
      C.renderTree(); C.commit(); toast('사본을 목록에 추가함: ' + m.name);
    } catch (e) { toast(errMsg(e)); }
  }
  function flat(o, pre = '', out = []) { for (const [k, v] of Object.entries(o || {})) { if (v && typeof v === 'object' && !Array.isArray(v)) flat(v, pre + k + '.', out); else out.push([pre + k, Array.isArray(v) ? JSON.stringify(v) : v]); } return out; }
  function sheets() {
    const all = [...ST.res.values()]; if (!all.length) return null;
    const ic = imgCols(all), objs = [], par = [];
    const T_ = s => tr(s);
    const R0 = all[0], oc = objCols(R0).filter(c => !/^(mean|sd|min|max|sum)\d+$/.test(c.k));
    const chn = [...new Set(all.flatMap(r => r.mch.map(m => m.name)))];
    objs.push([T_('사진'), T_('그룹'), ...oc.map(c => c.l), ...chn.flatMap(c => CHF.map(([, l]) => T_(l) + ' ' + c))]);
    for (const R of all) for (const r of R.rows) objs.push([R.name, (node(R.img) || {}).group ?? R.group, ...oc.map(c => c.f ? c.f(r) : r[c.k]), ...chn.flatMap(cn => { const m = R.mch.find(x => x.name === cn); return CHF.map(([k]) => m ? r[k + m.c] : null); })]);
    par.push([T_('사진'), 'ID', T_('면적·부피'), T_('자식 수'), T_('자식 합'), T_('자식 비율') + ' (%)', 'X', 'Y']);
    for (const R of all) for (const r of R.prows || []) par.push([R.name, r.id, r.area, r.nchild, r.carea, r.cfrac, r.x, r.y]);
    const cls = [[T_('사진'), T_('분류'), T_('객체 수'), '%']]; for (const R of all) { for (const c of R.summary.classes || []) cls.push([R.name, c.name, c.n, c.pct]); if ((R.summary.classes || []).length) cls.push([R.name, T_('미분류'), R.summary.none, null]); }
    const set = [[T_('항목'), T_('값')], [T_('계산 기준'), AN.basis === 'disp' ? T_('보이는 사진 (min·max 적용)') : T_('원래 값')], ...flat(SG)];
    return [{name: T_('사진별 요약'), rows: [ic.map(c => c.l), ...all.map(imgRow).map(r => ic.map(c => r[c.k]))]}, {name: T_('객체'), rows: objs}, par.length > 1 && {name: T_('부모 객체'), rows: par}, cls.length > 1 && {name: T_('분류'), rows: cls}, {name: T_('설정'), rows: set}].filter(Boolean);
  }
  $a('#sgXlsx').onclick = async () => {
    const sh = sheets(); if (!sh) return toast('저장할 분석 결과가 없음 (먼저 측정하세요)');
    const p = await T.dialog.save({title: tr('Excel로 저장'), defaultPath: joinP(outDir || lastDir || '', 'Analysis.xlsx'), filters: [{name: 'XLSX', extensions: ['xlsx']}]}); if (!p) return;
    try { await T.fs.writeFile(p, window.__quant.xlsx(sh)); toast(tr('Excel 리포트 저장함') + ' (' + tr('시트') + ' ' + sh.length + '): ' + p); } catch (e) { toast(errMsg(e)); }
  };
  $a('#sgCsv').onclick = async () => {
    const n = curN(), R = n && ST.res.get(n.id); let rows = null;
    if (ST.dt === 'obj' && R) { const cols = objCols(R); rows = [cols.map(c => c.l), ...sorted(R.rows, cols).map(r => cols.map(c => c.f ? c.f(r) : r[c.k]))]; }
    else if (ST.dt === 'sum' && R) rows = [[tr('항목'), tr('값')], ...sumRows(R).map(r => [r.k, r.v])];
    else if (ST.dt === 'par' && R && R.prows) rows = [['ID', 'area', 'nchild', 'carea', 'cfrac', 'x', 'y'], ...R.prows.map(r => [r.id, r.area, r.nchild, r.carea, r.cfrac, r.x, r.y])];
    else if (ST.dt === 'img') { const all = [...ST.res.values()], ic = imgCols(all); if (all.length) rows = [ic.map(c => c.l), ...all.map(imgRow).map(r => ic.map(c => r[c.k]))]; }
    if (!rows) return toast('저장할 결과가 없음');
    const esc = v => { if (v == null || (typeof v === 'number' && !isFinite(v))) return ''; const s = String(v); return /[",\n\r]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s; };
    const p = await T.dialog.save({title: tr('CSV로 저장'), defaultPath: joinP(outDir || lastDir || '', 'Analysis_' + ST.dt + '.csv'), filters: [{name: 'CSV', extensions: ['csv']}]}); if (!p) return;
    try { await T.fs.writeFile(p, new TextEncoder().encode('\ufeff' + rows.map(r => r.map(esc).join(',')).join('\r\n') + '\r\n')); toast('저장함: ' + p); } catch (e) { toast(errMsg(e)); }
  };

  /* ---------- 앱과 연결 ---------- */
  window.__anaS = {
    overlay, vec, down: H.down, move: H.move, up: H.up, dbl: H.dbl, key: H.key, ctx: H.ctx,
    onSelect(n) { ST.dr = null; ST.sel = 0; ST.okVer = -1; if (C.atab() === 'anal') { render(); renderDock(); run(); } },
    onTab(t) { const on = t === 'anal'; dock.classList.toggle('hide', !on); dock.classList.toggle('min', !ST.open); C.wrapA.classList.toggle('qdraw', on && ST.step === 6 && !!ST.tool); if (on) { render(); renderDock(); run(); } else { ST.dr = null; msg(''); } window.dispatchEvent(new Event('resize')); },
    onPlane() { const n = curN(); if (C.atab() !== 'anal' || !n) return; if (!d3(n) && SG.proj === 'none') { ST.okVer = -1; run(); } else C.draw(); },
    onLevels(all) { if (C.atab() !== 'anal' || !curN()) return; if (all || AN.basis === 'disp' || Object.values(SG.ch).some(c => c.thr.m === 'disp')) changed(); },
    onRemove(ids) { for (const i of ids) ST.res.delete(i); if (C.atab() === 'anal') renderDock(); },
    snap: () => SG,
    restore(o) { if (o) SG = JSON.parse(JSON.stringify(o)); ST.okVer = -1; if (C.atab() === 'anal') { render(); run(); } },
    save: () => ({settings: SG}),
    load(a) { SG = a && a.settings ? {...SG0(), ...a.settings} : SG0(); ST.res.clear(); },
    exportSpec(n) { return ST.res.has(n.id) || (ST.last && ST.last.n === n.id && ST.last.stage !== 'thr') ? {p: spec(n), by: SG.classes.length ? 'class' : 'obj'} : null; },
  };
  window.__seg = {SG: () => SG, set: o => { SG = {...SG0(), ...o}; changed(); render(); }, ST, spec, run, render, renderDock, batch, sheets, setStep: k => { ST.step = k; render(); run(); }, setTool: t => { ST.tool = t; render(); }, addEdit};
  render(); setOpen(ST.open);
})();
