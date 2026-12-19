/* ===== 분석 작업 공간 (데스크톱 앱 전용): .lif·OME-TIFF 등 다차원 사진 읽기 · 보기 · 처리(Process) · 저장 =====
   원본은 바꾸지 않고 처리할 때마다 사본을 만듦 (계산은 앱의 Rust 엔진). 표시 설정(색·밝기 범위·감마)은 화면에만 적용 */
(() => {
  const aj = (cmd, args = {}) => T.core.invoke('ana_json', {cmd, args});
  const ab = async (cmd, args = {}) => { const r = await T.core.invoke('ana_bin', {cmd, args}); return r instanceof ArrayBuffer ? r : r && r.buffer ? r.buffer : new Uint8Array(r || []).buffer; };
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; return e; };
  const hex = c => '#' + c.map(v => (v | 0).toString(16).padStart(2, '0')).join('');
  const unhex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) || 0);
  const nf = (v, d = 3) => v == null || !isFinite(v) ? '-' : Math.abs(v) >= 1000 ? Math.round(v).toLocaleString() : (+v.toPrecision(Math.max(d, 1))).toString();
  const nv = v => v == null || !isFinite(v) ? '' : String(+(+v).toPrecision(6));   // 입력 칸용 (천 단위 쉼표 없음)
  const errMsg = e => String(e && e.message || e || '').replace(/^Error:\s*/, '');

  /* ---------- 채널 이름: 들뜸 파장(LED) 기준 표 ---------- */
  const CHP = [
    {wl: 395, alt: [390, 400, 405], em: 460, short: 'DAPI', dyes: 'DAPI, Hoechst', cn: 'UV / Blue', col: [70, 110, 255], kw: /dapi|hoechst/i},
    {wl: 438, alt: [440, 445, 458], em: 480, short: 'CFP', dyes: 'CFP, Cerulean, mTurquoise', cn: 'Cyan', col: [0, 220, 255], kw: /\bcfp|cerulean|turquoise/i},
    {wl: 475, alt: [470, 480, 488, 490], em: 520, short: 'GFP', dyes: 'FITC, GFP, Alexa Fluor 488', cn: 'Green', col: [0, 255, 0], kw: /gfp|fitc|af ?488|alexa ?(fluor ?)?488|kaede/i},
    {wl: 511, alt: [510, 514, 515], em: 540, short: 'YFP', dyes: 'YFP, Venus, Citrine', cn: 'Yellow', col: [255, 255, 0], kw: /yfp|venus|citrine/i},
    {wl: 555, alt: [550, 558, 560, 561], em: 580, short: 'Cy3', dyes: 'TRITC, Cy3, Alexa Fluor 555 / 568', cn: 'Orange/Red', col: [255, 150, 0], kw: /tritc|cy3|af ?55[5]|alexa ?(fluor ?)?(555|568)|dsred|tdtomato|\brfp/i},
    {wl: 575, alt: [570, 580, 590, 594], em: 615, short: 'TXR', dyes: 'Texas Red, mCherry, Alexa Fluor 594', cn: 'Red', col: [255, 40, 40], kw: /txr|texas|mcherry|af ?594|alexa ?(fluor ?)?594/i},
    {wl: 635, alt: [628, 633, 640, 647], em: 670, short: 'Cy5', dyes: 'Cy5, Alexa Fluor 647', cn: 'Far Red', col: [255, 0, 255], kw: /cy5|af ?647|alexa ?(fluor ?)?647/i},
    {wl: 730, alt: [740, 747, 750], em: 780, short: 'Cy7', dyes: 'Cy7, Alexa Fluor 750, nIR', cn: 'Near-Infrared', col: [200, 200, 200], kw: /cy7|af ?750|alexa ?(fluor ?)?750|\bnir\b/i},
  ];
  const presetLabel = p => p.wl + ' nm — ' + p.dyes + ' (' + p.cn + ')';
  const presetName = p => p.wl + ' · ' + p.short;
  function presetOf(ch) {   // 파일 정보(들뜸 파장 → 염료 이름) → 표의 한 줄
    if (ch.ex > 300) { let best = null, bd = 13; for (const p of CHP) for (const w of [p.wl, ...p.alt]) { const d = Math.abs(w - ch.ex); if (d < bd) { bd = d; best = p; } } if (best) return best; }
    const s = (ch.name || '') + ' ' + (ch.hint || '');
    for (const k of [7, 6, 4, 5, 3, 2, 1, 0]) if (CHP[k].kw.test(s)) return CHP[k];
    return null;
  }
  let chNames = {}; try { chNames = JSON.parse(localStorage.getItem('ana.chnames') || '{}'); } catch (e) {}
  const saveChNames = () => { try { localStorage.setItem('ana.chnames', JSON.stringify(chNames)); } catch (e) {} };

  /* ---------- 상태 ---------- */
  const AN = {mode: 'edit', files: [], nodes: new Map(), cur: 0, sel: new Set(), anchor: 0, job: 0, busy: false, collapsed: new Set(), pos: {z: 0, t: 0, m: 0}, v: {s: 1, cx: 0, cy: 0}, rect: null, rectOn: false};
  try { AN.mode = localStorage.getItem('ana.mode') === 'ana' ? 'ana' : 'edit'; } catch (e) {}
  const node = id => AN.nodes.get(id);
  const curN = () => node(AN.cur);
  const OPN = {crop: '자르기', rot90: '90° 회전', rotate: '회전', flip: '뒤집기', resample: '크기 바꾸기', bin: 'Binning', chans: '채널 고르기', split: '채널 나누기', merge: '채널 합치기', calc: '계산', convert: '형식 바꾸기', unmix: '염료 분리', zproj: 'Z 투영', edof: 'EDOF', gauss: '가우스', median: '중앙값', mean: '평균 필터', min: '최소 필터', max: '최대 필터', variance: '분산 필터', unsharp: '선명하게', sobel: '가장자리', log: 'LoG', morph: '형태학', rollball: '배경 빼기', decon: 'Deconvolution', clear: 'Clearing', bleach: '탈색 보정', drift: '흔들림 보정', stitch: '타일 합치기', open: '열기'};

  /* ---------- 화면 만들기 ---------- */
  const H = $('header'), h1 = H.querySelector('h1');
  const seg = el('div', 'seg modeSeg'); seg.id = 'modeSeg'; seg.setAttribute('role', 'group');
  seg.innerHTML = '<button data-m="ana" title="LAS X 대신: .lif 등 형광 사진 처리·분석·데이터 저장">분석</button><button data-m="edit" title="스케일바·글씨·레이아웃 그림 편집">그림 편집</button>';
  h1.after(seg);
  const sec = el('section', 'ana hide'); sec.id = 'ana';
  sec.innerHTML = `
  <div class="alst">
    <h2>데이터 <small id="aCount"></small><span style="flex:1"></span><button id="aOpen" title="파일 열기: .lif · OME-TIFF · TIFF · PNG · JPEG (여러 개 가능)">열기</button></h2>
    <div class="atree" id="aTree" tabindex="0" role="tree" aria-label="데이터 목록"></div>
    <div class="ainfo" id="aInfo"></div>
  </div>
  <div class="apnl">
    <div class="adisp" id="aDisp"></div>
    <div class="tabs atabs" role="tablist">
      <button role="tab" data-at="proc">처리</button><button role="tab" data-at="quant">정량</button><button role="tab" data-at="anal">분석</button><button role="tab" data-at="exp">내보내기</button>
    </div>
    <div class="tabbody">
      <div class="apane" data-ap="proc">
        <select class="aop" id="aOp" aria-label="처리 고르기"></select>
        <p class="adesc" id="aDesc"></p>
        <div class="aform" id="aForm"></div>
        <label class="chk hide" id="aBatchRow" style="display:flex;align-items:center;gap:8px;font-size:13.5px;margin:8px 0"><input type="checkbox" id="aBatch" checked style="width:18px;height:18px;accent-color:var(--acc)"> <span id="aBatchTxt"></span></label>
        <div class="arun"><button class="go" id="aRun">처리해서 사본 만들기</button></div>
        <div class="aprog hide" id="aProg"><div class="bar"><i id="aBar"></i></div><span id="aPct"></span><button id="aCancel">취소</button></div>
        <p class="note">원본은 그대로 두고 처리 결과를 목록에 사본으로 추가함. 처리 단계는 사본마다 기록됨.</p>
      </div>
      <div class="apane" data-ap="quant"><p class="note">정량(ROI · 선 프로파일 · 히스토그램 · Colocalization · CSV/Excel 저장)은 2단계에서 추가함.</p></div>
      <div class="apane" data-ap="anal"><p class="note">분석(2D 객체 분석 · 3D 부피/표면적)은 3단계에서 추가함.</p></div>
      <div class="apane" data-ap="exp">
        <div class="exbox"><h4>데이터 저장 (OME-TIFF)</h4><p class="note">값을 그대로 저장 (16-bit·32-bit 유지). 채널 이름·색, 화소 크기, 대물렌즈, 처리 이력을 함께 기록해 Fiji 등에서도 열림.</p><div class="btns"><button id="aSave">고른 사진 저장</button></div></div>
        <div class="exbox"><h4>그림으로 보내기</h4><p class="note">지금 보이는 채널·색·밝기 범위 그대로 원본 크기 그림을 만들어 그림 편집으로 보냄. 화소 크기가 같이 넘어가 스케일바가 바로 맞음.</p>
          <div class="btns"><button id="aSend">보이는 그대로 보내기</button><button id="aSendCh">채널마다 따로 보내기</button></div>
          <label class="chk" style="display:flex;align-items:center;gap:8px;font-size:13px;margin-top:6px"><input type="checkbox" id="aSendGray" style="width:17px;height:17px;accent-color:var(--acc)"> 채널마다 보낼 때 흑백으로</label>
          <div class="btns"><button id="aSaveRgb">보이는 그대로 TIFF 파일로 저장</button></div></div>
        <div class="exbox"><h4>처리 단계 다시 쓰기</h4><p class="note">지금 사진을 만든 처리 단계를, 목록에서 함께 고른 다른 사진(원본)에도 차례대로 똑같이 적용함.</p><div class="btns"><button id="aReplay">고른 사진에 같은 처리 적용</button></div></div>
      </div>
    </div>
  </div>
  <div class="astage">
    <div class="tools">
      <button class="tg" id="aFit" title="화면 맞춤 (더블클릭)">맞춤</button><button class="tg" id="a11" title="원본 화소 1:1">1:1</button>
      <label class="sl hide" id="aZr">Z <input type="range" id="aZ" min="0" max="0" value="0"><b id="aZt"></b></label>
      <label class="sl hide" id="aTr">T <input type="range" id="aT" min="0" max="0" value="0"><b id="aTt"></b></label>
      <label class="sl hide" id="aMr">타일 <input type="range" id="aM" min="0" max="0" value="0"><b id="aMt"></b></label>
      <span style="flex:1"></span>
      <button class="tg" id="aSat" aria-pressed="false" title="포화된 화소(최댓값)를 빨간색으로 표시">포화 표시</button>
      <span id="aZoom" style="color:var(--stink2);font-size:13px;min-width:50px;text-align:right"></span>
    </div>
    <div class="wrap" id="aWrap"><canvas id="aView"></canvas><div class="aempty" id="aEmpty">.lif · OME-TIFF · TIFF 파일을 끌어다 놓거나 “열기”를 누름<br><small>THUNDER 등 Leica 파일의 채널·배율·타일 위치를 그대로 읽음</small></div></div>
    <div class="status"><span>위치 <b id="aPos">-</b></span><span>값 <b id="aVal" data-noi18n>-</b></span><span id="aMsg"></span></div>
  </div>`;
  $('main').after(sec);
  const cv = $('#aView'), wrapA = $('#aWrap'), ctx = cv.getContext('2d');

  /* ---------- 모드 전환 (그림 편집 ↔ 분석) ---------- */
  function setMode(m, save = true) {
    AN.mode = m; if (save) try { localStorage.setItem('ana.mode', m); } catch (e) {}
    seg.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.m === m ? 'true' : 'false'));
    $('main').classList.toggle('hide', m === 'ana'); sec.classList.toggle('hide', m !== 'ana');
    $('#layBtn').classList.toggle('hide', m === 'ana'); $('#fname').classList.toggle('hide', m === 'ana');
    $('#openBtn').textContent = m === 'ana' ? '데이터 열기' : '사진 추가';
    if (m === 'ana') { requestAnimationFrame(() => { sizeCanvas(); draw(); }); }
    else window.dispatchEvent(new Event('resize'));
  }
  seg.addEventListener('click', e => { const b = e.target.closest('button[data-m]'); if (b) setMode(b.dataset.m); });
  const openOrig = $('#openBtn').onclick;
  $('#openBtn').onclick = e => AN.mode === 'ana' ? openDialog() : openOrig && openOrig(e);

  /* ---------- 열기 ---------- */
  async function openDialog() {
    let r = null; try { r = await T.dialog.open({multiple: true, title: tr('현미경 데이터 열기'), defaultPath: lastDir || undefined, filters: [{name: tr('현미경 데이터'), extensions: ['lif', 'tif', 'tiff', 'png', 'jpg', 'jpeg']}]}); } catch (e) {}
    if (r) await openPaths(Array.isArray(r) ? r : [r]);
  }
  $('#aOpen').onclick = openDialog;
  async function openPaths(ps) {
    if (AN.mode !== 'ana') setMode('ana');
    let first = 0, fails = [];
    for (const p of ps) {
      if (AN.files.some(f => f.path === p)) { toast('이미 열려 있음: ' + nameOf(p)); continue; }
      msg('여는 중… ' + nameOf(p));
      try {
        const r = await aj('open', {path: p});
        AN.files.push({path: p, name: nameOf(p), kind: r.kind});
        for (const x of r.items) { const n = addNode(x.id, x.meta, null, p, x.series); if (!first) first = n.id; }
        setLastDir(dirOf(p));
      } catch (e) { fails.push(nameOf(p) + ': ' + errMsg(e)); }
    }
    msg('');
    renderTree(); if (first) await select(first, true);
    if (fails.length) toast('열지 못함 — ' + fails.join(' / '));
    return first;
  }

  /* ---------- 표시 설정 ---------- */
  function defaultDisp(meta, from) {
    const ch = meta.chans.map((c, i) => {
      const f = from && from[i];
      if (f) return {...f, lo: f.lo, hi: f.hi, auto: true};
      const p = presetOf(c);
      const nm = p ? (chNames[p.wl] || presetName(p)) : (c.name || 'Ch' + (i + 1));
      const col = p && !(meta.chans.length === 3 && /^(Red|Green|Blue)$/.test(c.name)) ? p.col : c.color;
      return {on: true, col: col.slice(), lo: 0, hi: 1, g: 1, name: nm, wl: p ? p.wl : 0, auto: true};
    });
    return {ch, sat: false};
  }
  function addNode(id, meta, parent, file, series, extra = {}) {
    const par = parent ? node(parent) : null;
    let from = null;
    if (par && par.meta.chans.length === meta.chans.length) from = par.disp.ch;
    const n = {id, meta, parent, file, series: series || '', name: extra.name || meta.name || ('#' + id), disp: defaultDisp(meta, from), group: par ? par.group : '', stats: null, op: extra.op || ''};
    if (extra.disp) n.disp = extra.disp;
    AN.nodes.set(id, n); return n;
  }
  async function autoContrast(n, only) {
    const d = n.meta.dims, st = n.stats || (n.stats = []);
    for (let c = 0; c < d.c; c++) {
      if (only != null && c !== only) continue;
      try {
        const s = await aj('stats', {id: n.id, c, m: AN.pos.m, t: Math.min(AN.pos.t, d.t - 1), z: Math.min(AN.pos.z, d.z - 1), stack: true, bins: 128});
        st[c] = s; const ch = n.disp.ch[c];
        if (s && s.n) { ch.lo = s.p001; ch.hi = s.p999 > s.p001 ? s.p999 : s.max > s.min ? s.max : s.min + 1; ch.auto = false; }
      } catch (e) {}
    }
  }

  function renderDisp() {
    const box = $('#aDisp'); box.textContent = ''; const n = curN();
    const h = el('h3'); h.append(el('span', '', '표시 설정')); const sp = el('span', 'sp'); h.append(sp);
    if (n) {
      const all = el('button', '', '모두 자동'); all.title = '채널마다 밝기 범위를 자동(0.1~99.9%)으로'; all.onclick = async () => { await autoContrast(n); renderDisp(); draw(); };
      h.append(all);
    }
    box.append(h);
    if (!n) { box.append(el('p', 'note', '사진을 열면 채널마다 색·밝기 범위·감마를 정할 수 있음 (계산 값은 바뀌지 않음).')); return; }
    n.disp.ch.forEach((ch, c) => {
      const row = el('div', 'achan' + (ch.on ? '' : ' off'));
      const l1 = el('div', 'l1');
      const on = el('input'); on.type = 'checkbox'; on.checked = ch.on; on.title = '이 채널 보이기'; on.onchange = () => { ch.on = on.checked; row.classList.toggle('off', !ch.on); draw(); };
      const col = el('input'); col.type = 'color'; col.value = hex(ch.col); col.title = '표시 색'; col.oninput = () => { ch.col = unhex(col.value); draw(); drawHist(c); };
      const nm = el('input'); nm.type = 'text'; nm.value = ch.name; nm.setAttribute('data-noi18n', ''); nm.title = '채널 이름 (같은 파장의 채널에는 다음 파일에도 이 이름을 씀)';
      nm.onchange = () => { ch.name = nm.value.trim() || ch.name; if (ch.wl) { chNames[ch.wl] = ch.name; saveChNames(); } renderInfo(); };
      const ps = el('select'); ps.title = '들뜸 파장(LED)으로 채널 정하기';
      ps.append(new Option(ch.wl ? ch.wl + ' nm' : '파장…', ''));
      for (const p of CHP) ps.append(new Option(presetLabel(p), p.wl));
      ps.value = ''; ps.onchange = () => { const p = CHP.find(q => q.wl === +ps.value); if (!p) return; ch.wl = p.wl; ch.name = chNames[p.wl] || presetName(p); ch.col = p.col.slice(); renderDisp(); draw(); };
      l1.append(on, col, nm, ps); row.append(l1);
      const l2 = el('div', 'l2');
      const hc = el('canvas'); hc.width = 240; hc.height = 56; hc.dataset.c = c; hc.title = '히스토그램: 클릭=최소, Shift+클릭=최대';
      hc.onclick = e => { const s = n.stats && n.stats[c]; if (!s) return; const r = hc.getBoundingClientRect(), v = s.hlo + (s.hhi - s.hlo) * (e.clientX - r.left) / r.width; if (e.shiftKey) ch.hi = Math.max(v, ch.lo + 1e-6); else ch.lo = Math.min(v, ch.hi - 1e-6); lo.value = nv(ch.lo); hi.value = nv(ch.hi); drawHist(c); draw(); };
      const lo = el('input'); lo.type = 'number'; lo.step = 'any'; lo.title = '최소 (이 값 이하는 검게)'; lo.value = nv(ch.lo);
      const hi = el('input'); hi.type = 'number'; hi.step = 'any'; hi.title = '최대 (이 값 이상은 가장 밝게)'; hi.value = nv(ch.hi);
      const g = el('input'); g.type = 'number'; g.step = '0.05'; g.min = '0.1'; g.max = '5'; g.title = '감마 (1 = 그대로, 1보다 작으면 어두운 부분이 밝아짐)'; g.value = ch.g;
      lo.onchange = () => { ch.lo = +lo.value; drawHist(c); draw(); }; hi.onchange = () => { ch.hi = +hi.value; drawHist(c); draw(); }; g.onchange = () => { ch.g = Math.min(5, Math.max(0.1, +g.value || 1)); draw(); };
      const au = el('button', '', '자동'); au.title = '이 채널 자동 범위'; au.onclick = async () => { await autoContrast(n, c); lo.value = nv(ch.lo); hi.value = nv(ch.hi); drawHist(c); draw(); };
      l2.append(hc, lo, hi, g, au); row.append(l2);
      const s = n.stats && n.stats[c];
      if (s && s.sat > 0 && s.satLevel) { const w = el('div', 'sat', '포화 화소 ' + nf(s.satPct, 2) + '% (≥ ' + Math.round(s.satLevel) + ') — 정량할 때 주의'); row.append(w); }
      box.append(row); drawHist(c);
    });
  }
  function drawHist(c) {
    const n = curN(); if (!n) return; const hc = $('#aDisp').querySelector('canvas[data-c="' + c + '"]'); if (!hc) return;
    const g = hc.getContext('2d'), W = hc.width, Hh = hc.height, s = n.stats && n.stats[c], ch = n.disp.ch[c];
    g.clearRect(0, 0, W, Hh); if (!s || !s.hist) return;
    const mx = Math.max(1, ...s.hist.map(v => Math.log1p(v)));
    g.fillStyle = hex(ch.col.map(v => Math.max(60, v)));
    s.hist.forEach((v, i) => { const x = i * W / s.hist.length, hh = Math.log1p(v) / mx * (Hh - 4); g.fillRect(x, Hh - hh, Math.max(1, W / s.hist.length - 0.5), hh); });
    const X = v => (v - s.hlo) / (s.hhi - s.hlo) * W;
    g.strokeStyle = getComputedStyle(document.body).getPropertyValue('--ink') || '#000'; g.lineWidth = 2;
    for (const v of [ch.lo, ch.hi]) { g.beginPath(); g.moveTo(X(v), 0); g.lineTo(X(v), Hh); g.stroke(); }
  }

  /* ---------- 목록(나무) ---------- */
  function subOf(m) {
    const d = m.dims, a = [d.x + '×' + d.y];
    if (d.z > 1) a.push('Z' + d.z); a.push(d.c + 'ch'); if (d.t > 1) a.push('T' + d.t); if (d.m > 1) a.push('타일 ' + d.m);
    a.push(m.dtype === 'f32' ? '32-bit' : m.dtype === 'u16' ? (m.bits < 16 ? m.bits + '-bit' : '16-bit') : '8-bit');
    return a.join(' · ');
  }
  function treeOrder() {   // 화면에 보이는 순서 (파일 → 시리즈 → 사본)
    const out = [], kids = new Map();
    for (const n of AN.nodes.values()) { const k = n.parent || 0; if (!kids.has(k)) kids.set(k, []); kids.get(k).push(n); }
    const walk = (n, dep) => { out.push({n, dep}); if (AN.collapsed.has(n.id)) return; for (const c of kids.get(n.id) || []) walk(c, dep + 1); };
    for (const f of AN.files) { out.push({file: f}); if (AN.collapsed.has(f.path)) continue; for (const n of (kids.get(0) || []).filter(n => n.file === f.path)) walk(n, 1); }
    return {out, kids};
  }
  function renderTree() {
    const box = $('#aTree'); box.textContent = ''; const {out, kids} = treeOrder();
    $('#aCount').textContent = AN.nodes.size ? AN.nodes.size + '' : '';
    for (const r of out) {
      if (r.file) {
        const f = r.file, d = el('div', 'anode file'); d.dataset.file = f.path; d.title = f.path;
        const tw = el('span', 'tw', AN.collapsed.has(f.path) ? '▸' : '▾'); tw.onclick = e => { e.stopPropagation(); AN.collapsed.has(f.path) ? AN.collapsed.delete(f.path) : AN.collapsed.add(f.path); renderTree(); };
        const nm = el('span', 'nm', f.name); nm.setAttribute('data-noi18n', '');
        const x = el('button', 'x', '×'); x.title = '이 파일 닫기 (사본 포함)'; x.onclick = e => { e.stopPropagation(); closeFile(f.path); };
        d.append(tw, nm, x); box.append(d); continue;
      }
      const n = r.n, d = el('div', 'anode'); d.dataset.id = n.id; d.style.paddingLeft = (6 + (r.dep - 1) * 16) + 'px';
      d.setAttribute('role', 'treeitem'); d.setAttribute('aria-selected', AN.sel.has(n.id) ? 'true' : 'false'); if (n.id === AN.cur) d.setAttribute('aria-current', 'true');
      const has = (kids.get(n.id) || []).length;
      const tw = el('span', 'tw', has ? (AN.collapsed.has(n.id) ? '▸' : '▾') : ''); if (has) tw.onclick = e => { e.stopPropagation(); AN.collapsed.has(n.id) ? AN.collapsed.delete(n.id) : AN.collapsed.add(n.id); renderTree(); };
      const body = el('span', 'nm'); const t1 = el('span', '', n.name); t1.setAttribute('data-noi18n', ''); body.append(t1, el('span', 'sub', subOf(n.meta)));
      d.append(tw, body);
      if (n.group) { const g = el('span', 'gtag', n.group); g.setAttribute('data-noi18n', ''); d.append(g); }
      if (n.parent) { const x = el('button', 'x', '×'); x.title = '이 사본 지우기 (아래 사본 포함)'; x.onclick = e => { e.stopPropagation(); removeNode(n.id); }; d.append(x); }
      d.ondblclick = e => { if (e.target.closest('.x,.tw')) return; const v = prompt(tr('사본 이름'), n.name); if (v && v.trim()) { n.name = v.trim(); renderTree(); renderInfo(); } };
      box.append(d);
    }
    if (!AN.nodes.size) box.append(el('p', 'note', '아직 연 데이터가 없음'));
  }
  $('#aTree').addEventListener('click', e => {
    const d = e.target.closest('.anode[data-id]'); if (!d) return; const id = +d.dataset.id, ord = treeOrder().out.filter(r => r.n).map(r => r.n.id);
    if (e.shiftKey && AN.anchor) { const a = ord.indexOf(AN.anchor), b = ord.indexOf(id); if (!(e.ctrlKey || e.metaKey)) AN.sel.clear(); for (let k = Math.min(a, b); k <= Math.max(a, b); k++) if (k >= 0) AN.sel.add(ord[k]); select(id, false, true); return; }
    if (e.ctrlKey || e.metaKey) { if (AN.sel.has(id) && AN.sel.size > 1) AN.sel.delete(id); else AN.sel.add(id); AN.anchor = id; select(id, false, true); return; }
    AN.sel = new Set([id]); AN.anchor = id; select(id);
  });
  $('#aTree').addEventListener('keydown', e => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Delete' && e.key !== 'Backspace') return;
    e.preventDefault(); const ord = treeOrder().out.filter(r => r.n).map(r => r.n.id); const i = ord.indexOf(AN.cur);
    if (e.key === 'Delete' || e.key === 'Backspace') { const n = curN(); if (n && n.parent) removeNode(n.id); return; }
    const j = Math.max(0, Math.min(ord.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1))); if (ord[j]) { AN.sel = new Set([ord[j]]); AN.anchor = ord[j]; select(ord[j]); }
  });
  async function removeNode(id) {
    const {kids} = treeOrder(); const all = [], walk = i => { all.push(i); for (const c of kids.get(i) || []) walk(c.id); }; walk(id);
    for (const i of all) { aj('close', {id: i}).catch(() => {}); AN.nodes.delete(i); AN.sel.delete(i); }
    if (!AN.nodes.has(AN.cur)) AN.cur = 0;
    const n0 = [...AN.nodes.values()][0]; renderTree(); if (!curN() && n0) await select(n0.id); else if (!curN()) showEmpty(); else { renderAll(); }
  }
  async function closeFile(path) {
    for (const n of [...AN.nodes.values()].filter(n => n.file === path)) { aj('close', {id: n.id}).catch(() => {}); AN.nodes.delete(n.id); AN.sel.delete(n.id); }
    AN.files = AN.files.filter(f => f.path !== path);
    const n0 = [...AN.nodes.values()][0]; if (!curN()) { AN.cur = 0; if (n0) await select(n0.id); else showEmpty(); } renderTree();
  }
  function showEmpty() { AN.cur = 0; AN.sel.clear(); renderTree(); renderDisp(); renderInfo(); renderForm(); sliders(); draw(); }

  async function select(id, fit = false, keepSel = false) {
    const n = node(id); if (!n) return; const prev = curN();
    AN.cur = id; if (!keepSel) { if (!AN.sel.has(id)) AN.sel = new Set([id]); }
    const d = n.meta.dims; AN.pos.z = Math.min(AN.pos.z, d.z - 1); AN.pos.t = Math.min(AN.pos.t, d.t - 1); AN.pos.m = Math.min(AN.pos.m, d.m - 1);
    if (!prev || fit || prev.meta.dims.x !== d.x || prev.meta.dims.y !== d.y) fitView(n);
    renderTree(); sliders(); renderInfo(); renderForm();
    if (!n.stats) { renderDisp(); await autoContrast(n); }
    renderDisp(); draw();
  }
  function renderAll() { renderTree(); sliders(); renderInfo(); renderDisp(); renderForm(); draw(); }

  /* ---------- 정보 · 이력 ---------- */
  function renderInfo() {
    const box = $('#aInfo'); box.textContent = ''; const n = curN(); if (!n) return; const m = n.meta, d = m.dims;
    const kv = el('div', 'kv'); const add = (k, v) => { kv.append(el('span', '', k)); const s = el('span', '', v); s.setAttribute('data-noi18n', ''); kv.append(s); };
    add('크기', tr(d.x + ' × ' + d.y + ' px' + (d.z > 1 ? ' · Z ' + d.z : '') + ' · 채널 ' + d.c + (d.t > 1 ? ' · T ' + d.t : '') + (d.m > 1 ? ' · 타일 ' + d.m : '')));
    add('형식', tr(m.dtype === 'f32' ? '32-bit 실수' : m.dtype === 'u16' ? '16-bit' + (m.bits < 16 ? ' (' + m.bits + '-bit 값)' : '') : '8-bit'));
    add('화소', m.sx > 0 ? nf(m.sx, 4) + ' µm' + (d.z > 1 && m.sz > 0 ? ' · Z ' + nf(m.sz, 4) + ' µm' : '') : tr('모름'));
    if (d.t > 1) add('시간 간격', m.dt > 0 ? nf(m.dt, 4) + ' s' : tr('모름'));
    add('현미경', tr(m.scope === 'widefield' ? '광시야' : m.scope === 'confocal' ? '공초점' : '-') + (m.system ? ' · ' + m.system : ''));
    if (m.objective || m.na) add('대물렌즈', (m.objective || '') + (m.na ? ' · NA ' + m.na : '') + (m.ri ? ' · n ' + m.ri : ''));
    add('채널', n.disp.ch.map((c, i) => c.name + (m.chans[i] && m.chans[i].ex ? ' (Ex ' + Math.round(m.chans[i].ex) + ')' : '')).join(', '));
    if (m.tiles) add('타일 위치', m.tiles.list.length + ' ' + tr('(스테이지 좌표)'));
    box.append(kv);
    // 화소 크기·그룹 고치기
    const r1 = el('div', 'pair'); r1.style.margin = '6px 0';
    const px = el('input'); px.type = 'number'; px.step = 'any'; px.min = '0'; px.placeholder = 'µm/px'; px.value = m.sx > 0 ? nv(m.sx) : ''; px.title = '화소 크기 (µm) — 모르면 입력';
    const pz = el('input'); pz.type = 'number'; pz.step = 'any'; pz.min = '0'; pz.placeholder = 'Z µm'; pz.value = m.sz > 0 ? nv(m.sz) : ''; pz.title = 'Z 간격 (µm)';
    const ok = el('button', '', '화소 크기 바꾸기'); ok.onclick = async () => { try { const nm = await aj('setmeta', {id: n.id, sx: +px.value || 0, sz: +pz.value || 0}); n.meta = nm; renderInfo(); renderForm(); toast('화소 크기를 바꿈 (이 사진의 계산에 씀)'); } catch (e) { toast(errMsg(e)); } };
    r1.append(px); if (d.z > 1) r1.append(pz); r1.append(ok); box.append(r1);
    const r2 = el('div', 'pair'); const gi = el('input'); gi.type = 'text'; gi.placeholder = '그룹 (예: PBS, PFF)'; gi.value = n.group; gi.setAttribute('list', 'aGroups'); gi.title = '그룹 이름 — 2단계 정량에서 그룹별 요약표에 씀';
    gi.onchange = () => { const v = gi.value.trim(); for (const id of AN.sel.size > 1 ? AN.sel : [n.id]) { const x = node(id); if (x) x.group = v; } renderTree(); groupsList(); };
    r2.append(el('span', '', '그룹'), gi); box.append(r2); groupsList();
    const steps = m.hist.filter(h => h.op !== 'open');
    if (steps.length) { box.append(el('div', '', '처리 단계')); const ol = el('ol', 'hist'); for (const h of steps) { const li = el('li', '', tr(OPN[h.op] || h.op) + ' ' + stepTxt(h)); li.setAttribute('data-noi18n', ''); li.title = JSON.stringify(h.p); ol.append(li); } box.append(ol); }
  }
  function groupsList() { let dl = $('#aGroups'); if (!dl) { dl = el('datalist'); dl.id = 'aGroups'; document.body.append(dl); } dl.textContent = ''; for (const g of new Set([...AN.nodes.values()].map(n => n.group).filter(Boolean))) dl.append(new Option(g, g)); }
  function stepTxt(h) {
    const p = h.p || {}, ks = Object.keys(p).filter(k => !['out'].includes(k) && typeof p[k] !== 'object');
    return ks.length ? '(' + ks.slice(0, 5).map(k => k + '=' + (typeof p[k] === 'number' ? nf(p[k], 4) : p[k])).join(', ') + ')' : '';
  }

  /* ---------- 보기 (Z·T·타일, 확대) ---------- */
  function sliders() {
    const n = curN(), d = n ? n.meta.dims : {z: 1, t: 1, m: 1};
    for (const [k, id, nmax] of [['z', 'Z', d.z], ['t', 'T', d.t], ['m', 'M', d.m]]) {
      const r = $('#a' + id + 'r'), s = $('#a' + id); r.classList.toggle('hide', nmax <= 1); s.max = Math.max(0, nmax - 1); s.value = AN.pos[k];
      $('#a' + id + 't').textContent = (AN.pos[k] + 1) + ' / ' + nmax + (k === 'z' && n && n.meta.sz > 0 ? ' (' + nf(AN.pos[k] * n.meta.sz, 3) + ' µm)' : '');
    }
  }
  for (const [k, id] of [['z', 'Z'], ['t', 'T'], ['m', 'M']]) $('#a' + id).addEventListener('input', e => { AN.pos[k] = +e.target.value; sliders(); draw(); });
  function sizeCanvas() { const dpr = window.devicePixelRatio || 1; cv.width = Math.max(1, Math.round(wrapA.clientWidth * dpr)); cv.height = Math.max(1, Math.round(wrapA.clientHeight * dpr)); }
  function fitView(n) { n = n || curN(); if (!n) return; const d = n.meta.dims, W = wrapA.clientWidth || 800, Hh = wrapA.clientHeight || 600; AN.v.s = Math.min(W / d.x, Hh / d.y) * 0.96; AN.v.cx = d.x / 2; AN.v.cy = d.y / 2; zoomTxt(); }
  const zoomTxt = () => { $('#aZoom').textContent = Math.round(AN.v.s * 100) + '%'; };
  $('#aFit').onclick = () => { fitView(); draw(); };
  $('#a11').onclick = () => { AN.v.s = 1 / (window.devicePixelRatio || 1); zoomTxt(); draw(); };
  $('#aSat').onclick = () => { const n = curN(); if (!n) return; n.disp.sat = !n.disp.sat; $('#aSat').setAttribute('aria-pressed', n.disp.sat ? 'true' : 'false'); draw(); };
  window.addEventListener('resize', () => { if (AN.mode === 'ana') { sizeCanvas(); draw(); } });
  const rq = {busy: false, dirty: false, img: null, rect: null};
  const dispArgs = n => n.disp.ch.map(c => ({on: c.on, c: c.col, lo: c.lo, hi: c.hi, g: c.g}));
  function viewRect() { const W = wrapA.clientWidth, Hh = wrapA.clientHeight, s = AN.v.s; return [AN.v.cx - W / 2 / s, AN.v.cy - Hh / 2 / s, W / s, Hh / s]; }
  function quick() {   // 새 그림이 오기 전: 지난 그림을 옮겨 그림
    if (!rq.img || !rq.rect) return; const dpr = window.devicePixelRatio || 1, [x, y, w, h] = viewRect(), [px, py, pw, ph] = rq.rect;
    ctx.fillStyle = getComputedStyle(sec).getPropertyValue('--stage') || '#111'; ctx.fillRect(0, 0, cv.width, cv.height);
    const sx = cv.width / w; ctx.imageSmoothingEnabled = false; ctx.drawImage(rq.img, (px - x) * sx, (py - y) * sx, pw * sx, ph * (cv.height / h)); overlay();
  }
  async function draw() {
    $('#aSat').setAttribute('aria-pressed', curN() && curN().disp.sat ? 'true' : 'false');
    $('#aEmpty').classList.toggle('hide', !!curN());
    if (AN.mode !== 'ana') return;
    if (rq.busy) { rq.dirty = true; quick(); return; }
    const n = curN(); if (cv.width !== Math.round(wrapA.clientWidth * (window.devicePixelRatio || 1))) sizeCanvas();
    if (!n) { ctx.clearRect(0, 0, cv.width, cv.height); return; }
    rq.busy = true; const rect = viewRect();
    try {
      const buf = await ab('render', {id: n.id, z: AN.pos.z, t: AN.pos.t, m: AN.pos.m, ch: dispArgs(n), rect, ow: cv.width, oh: cv.height, sat: !!n.disp.sat});
      if (buf.byteLength === cv.width * cv.height * 4) {
        const im = new ImageData(new Uint8ClampedArray(buf), cv.width, cv.height);
        const oc = rq.img && rq.img.width === cv.width && rq.img.height === cv.height ? rq.img : Object.assign(document.createElement('canvas'), {width: cv.width, height: cv.height});
        oc.getContext('2d').putImageData(im, 0, 0); rq.img = oc; rq.rect = rect;
        ctx.putImageData(im, 0, 0); overlay();
      }
    } catch (e) { msg(errMsg(e)); }
    rq.busy = false; if (rq.dirty) { rq.dirty = false; draw(); }
  }
  function overlay() {   // 자르기 상자 등
    const r = AN.rect; if (!r || !AN.rectOn && !(curOp() === 'crop')) return;
    const dpr = window.devicePixelRatio || 1, [x, y] = viewRect(), s = AN.v.s * dpr;
    ctx.save(); ctx.strokeStyle = '#58c3d3'; ctx.lineWidth = 2; ctx.setLineDash([6, 4]); ctx.strokeRect((r.x - x) * s, (r.y - y) * s, r.w * s, r.h * s); ctx.restore();
  }
  // 끌어서 옮기기 · 휠 확대 · 자르기 상자 그리기
  let drag = null;
  wrapA.addEventListener('pointerdown', e => {
    if (!curN()) return; wrapA.setPointerCapture(e.pointerId); const [x, y] = viewRect(), r = wrapA.getBoundingClientRect();
    const ix = x + (e.clientX - r.left) / AN.v.s, iy = y + (e.clientY - r.top) / AN.v.s;
    drag = AN.rectOn ? {rect: true, x0: ix, y0: iy} : {sx: e.clientX, sy: e.clientY, cx: AN.v.cx, cy: AN.v.cy};
    wrapA.classList.add(AN.rectOn ? 'rect' : 'pan');
  });
  wrapA.addEventListener('pointermove', e => {
    const n = curN(); if (!n) return; const [x, y] = viewRect(), r = wrapA.getBoundingClientRect();
    const ix = x + (e.clientX - r.left) / AN.v.s, iy = y + (e.clientY - r.top) / AN.v.s;
    if (drag && drag.rect) { const d = n.meta.dims, x0 = Math.max(0, Math.min(drag.x0, ix)), y0 = Math.max(0, Math.min(drag.y0, iy)), x1 = Math.min(d.x, Math.max(drag.x0, ix)), y1 = Math.min(d.y, Math.max(drag.y0, iy)); AN.rect = {x: Math.round(x0), y: Math.round(y0), w: Math.max(1, Math.round(x1 - x0)), h: Math.max(1, Math.round(y1 - y0))}; quick(); overlay(); rectToForm(); return; }
    if (drag) { AN.v.cx = drag.cx - (e.clientX - drag.sx) / AN.v.s; AN.v.cy = drag.cy - (e.clientY - drag.sy) / AN.v.s; quick(); draw(); return; }
    posVal(ix, iy);
  });
  wrapA.addEventListener('pointerup', () => { drag = null; wrapA.classList.remove('pan', 'rect'); if (AN.rectOn) wrapA.classList.add('rect'); });
  wrapA.addEventListener('dblclick', () => { if (!AN.rectOn) { fitView(); draw(); } });
  wrapA.addEventListener('wheel', e => {
    if (!curN()) return; e.preventDefault(); const r = wrapA.getBoundingClientRect(), [x, y] = viewRect();
    const ix = x + (e.clientX - r.left) / AN.v.s, iy = y + (e.clientY - r.top) / AN.v.s, f = Math.exp(-e.deltaY * 0.0015);
    const ns = Math.min(64, Math.max(0.005, AN.v.s * f)); AN.v.cx = ix - (ix - AN.v.cx) * AN.v.s / ns; AN.v.cy = iy - (iy - AN.v.cy) * AN.v.s / ns; AN.v.s = ns; zoomTxt(); quick(); draw();
  }, {passive: false});
  let vq = 0;
  function posVal(ix, iy) {
    const n = curN(); if (!n) return; const d = n.meta.dims; if (ix < 0 || iy < 0 || ix >= d.x || iy >= d.y) { $('#aPos').textContent = '-'; $('#aVal').textContent = '-'; return; }
    $('#aPos').textContent = Math.floor(ix) + ', ' + Math.floor(iy) + ' px' + (n.meta.sx > 0 ? ' (' + nf(ix * n.meta.sx, 4) + ', ' + nf(iy * n.meta.sy, 4) + ' µm)' : '');
    const k = ++vq; setTimeout(async () => { if (k !== vq) return; try { const v = await aj('values', {id: n.id, x: ix, y: iy, z: AN.pos.z, t: AN.pos.t, m: AN.pos.m}); if (k === vq && v) $('#aVal').textContent = v.map((x, c) => n.disp.ch[c].name + ' ' + nf(x, 5)).join(' · '); } catch (e) {} }, 40);
  }
  wrapA.addEventListener('keydown', e => { if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { const n = curN(); if (!n) return; AN.pos.z = Math.max(0, Math.min(n.meta.dims.z - 1, AN.pos.z + (e.key === 'ArrowUp' ? 1 : -1))); sliders(); draw(); e.preventDefault(); } });
  wrapA.tabIndex = 0;
  function msg(t) { $('#aMsg').textContent = t || ''; }

  /* ---------- 처리 목록과 입력 칸 ---------- */
  const GROUPS = [
    ['복원', [['decon', 'Deconvolution (이론 PSF · Richardson–Lucy)'], ['clear', 'Clearing (초점 밖 흐림 빼기)'], ['rollball', '배경 빼기 (Rolling ball)']]],
    ['투영 · 초점', [['zproj', 'Z 투영 (최대 · 평균 · 최소 · 합)'], ['edof', 'EDOF (초점 맞은 부분 모으기)']]],
    ['맞추기', [['stitch', '타일 합치기 (Stitching)'], ['drift', '흔들림 보정 (Drift)'], ['bleach', '탈색 보정 (Bleaching)']]],
    ['채널', [['chans', '채널 고르기 · 순서 바꾸기'], ['split', '채널 나누기'], ['merge', '채널 합치기 (Merge)'], ['unmix', '염료 분리 (Dye separation)']]],
    ['크기 · 방향', [['crop', '자르기 (XY · Z · T · 채널)'], ['rot90', '90° 회전'], ['rotate', '각도 회전'], ['flip', '뒤집기'], ['resample', '크기 바꾸기 (Resample)'], ['bin', 'Binning']]],
    ['필터', [['gauss', '가우스 흐림'], ['median', '중앙값'], ['mean', '평균'], ['min', '최소'], ['max', '최대'], ['variance', '분산'], ['unsharp', '선명하게 (Unsharp mask)'], ['sobel', '가장자리 (Sobel)'], ['log', 'LoG (점 · 윤곽 강조)']]],
    ['형태학', [['morph', '열기 · 닫기 · 침식 · 팽창 · Top-hat']]],
    ['계산', [['calc', '계산기 (두 사진 · 상수)'], ['convert', '화소 형식 바꾸기']]],
  ];
  const opSel = $('#aOp');
  for (const [g, ops] of GROUPS) { const og = document.createElement('optgroup'); og.label = g; for (const [v, l] of ops) og.append(new Option(l, v)); opSel.append(og); }
  try { opSel.value = localStorage.getItem('ana.op') || 'decon'; } catch (e) {}
  if (!opSel.value) opSel.value = 'decon';
  const curOp = () => opSel.value;
  opSel.onchange = () => { try { localStorage.setItem('ana.op', opSel.value); } catch (e) {} AN.rectOn = false; wrapA.classList.remove('rect'); renderForm(); draw(); };
  const SINGLE = new Set(['crop', 'rot90', 'rotate', 'flip', 'resample', 'bin', 'chans', 'split', 'convert', 'unmix', 'zproj', 'edof', 'gauss', 'median', 'mean', 'min', 'max', 'variance', 'unsharp', 'sobel', 'log', 'morph', 'rollball', 'decon', 'clear', 'bleach', 'drift']);
  const stageTiles = n => n.meta.dims.m > 1 && n.meta.tiles && n.meta.tiles.list.length === n.meta.dims.m && AN.sel.size <= 1;
  const RANK = [{k: 'r', t: 'num', lab: '반지름 (px)', def: 2, min: 0.5, step: 0.5}, {k: 'shape', t: 'sel', lab: '모양', def: 'disk', opts: [['disk', '원 (ImageJ와 같은 커널)'], ['square', '네모']]}];
  const chanOpts = (n, sum = '모든 채널 합') => [['', sum], ...n.disp.ch.map((c, i) => [String(i), (i + 1) + '. ' + c.name])];
  // 처리마다 입력 칸 정의 (def가 함수면 지금 사진 n을 받아 기본값)
  const DEF = {
    decon: {desc: '이론 PSF(스칼라 회절 모델)로 Richardson–Lucy 복원. 광시야(THUNDER)와 공초점 PSF를 고를 수 있고 Z가 있으면 3D로 계산함. 초점 밖 흐림이 많으면 Clearing을 먼저 하면 좋음.', f: [
      {k: 'iters', t: 'num', lab: '반복 횟수', def: 20, min: 1, max: 300, step: 1},
      {k: 'scope', t: 'sel', lab: '현미경', def: n => n.meta.scope === 'confocal' ? 'confocal' : 'widefield', opts: [['widefield', '광시야 (THUNDER 등)'], ['confocal', '공초점']]},
      {k: 'na', t: 'num', lab: '대물 NA', def: n => n.meta.na || 1.3, min: 0.05, max: 1.7, step: 0.01},
      {k: 'ri', t: 'num', lab: '담금액 굴절률', def: n => n.meta.ri || ((n.meta.na || 1.3) > 1 ? 1.518 : 1.0), min: 1, max: 2, step: 0.001},
      {k: 'em', t: 'perch', lab: '방출 파장 (nm)', def: (n, c) => { const m = n.meta.chans[c], ch = n.disp.ch[c], p = CHP.find(q => q.wl === ch.wl); return Math.round(m.em > 300 ? m.em : p ? p.em : 520); }},
      {k: 'dims', t: 'sel', lab: '계산 방식', def: 'auto', opts: [['auto', '3D (Z가 있으면 Z 전체로)'], ['2d', '2D (면마다 따로)']], show: n => n.meta.dims.z > 1},
      {k: 'out', t: 'sel', lab: '결과 형식', def: 'f32', opts: [['f32', '32-bit 실수 (권장)'], ['same', '원본 형식']]},
      {t: 'note', text: n => '화소 ' + (n.meta.sx > 0 ? nf(n.meta.sx, 4) + ' µm' : '모름 — 왼쪽 정보에서 입력') + (n.meta.dims.z > 1 ? ' · Z 간격 ' + (n.meta.sz > 0 ? nf(n.meta.sz, 4) + ' µm' : '모름') : '') + '. 큰 사진은 조각으로 나눠 계산함.'}]},
    clear: {desc: '초점 밖에서 퍼진 흐림(넓게 변하는 배경)을 빼서 초점 맞은 구조만 남김 (THUNDER의 Computational Clearing과 같은 목적). 남길 구조보다 조금 큰 크기를 넣음.', f: [
      {k: 'scale', t: 'num', lab: '구조 크기 (지름)', def: 1.0, min: 0.05, step: 0.05, unit: n => n.meta.sx > 0 ? 'µm' : 'px'},
      {k: 'strength', t: 'num', lab: '빼는 정도 (%)', def: 100, min: 0, max: 100, step: 5},
      {k: 'bg', t: 'chk', lab: '뺄 배경만 결과로 보기', def: false},
      {t: 'note', text: n => n.meta.sx > 0 ? '' : '화소 크기를 몰라 px 단위로 씀.'}]},
    rollball: {desc: 'ImageJ의 Subtract Background(rolling ball)와 같은 방식으로 고르지 않은 배경을 뺌.', f: [
      {k: 'r', t: 'num', lab: '공 반지름 (px)', def: 50, min: 1, step: 1}, {k: 'light', t: 'chk', lab: '밝은 배경', def: false}, {k: 'smooth', t: 'chk', lab: '미리 3×3 평균으로 흐림 (ImageJ 기본)', def: true}, {k: 'bg', t: 'chk', lab: '배경만 만들기', def: false}]},
    zproj: {desc: 'Z 방향으로 한 장에 모음. 평균·합은 32-bit 실수로 저장 (ImageJ와 같음).', f: [
      {k: 'mode', t: 'sel', lab: '방식', def: 'max', opts: [['max', '최대 (Max)'], ['avg', '평균 (Average)'], ['min', '최소 (Min)'], ['sum', '합 (Sum)']]}, {k: 'z', t: 'range', lab: 'Z 범위', dim: 'z'}]},
    edof: {desc: '화소마다 가장 선명한 Z를 골라 초점이 다 맞은 한 장을 만듦. 모든 채널에 같은 깊이를 씀.', f: [
      {k: 'ref', t: 'sel', lab: '기준 채널', def: '', opts: n => chanOpts(n)}, {k: 'win', t: 'num', lab: '선명도 창 반지름 (px)', def: 4, min: 1, max: 50, step: 1}, {k: 'smooth', t: 'num', lab: '깊이 지도 다듬기 (px)', def: 3, min: 0, max: 30, step: 1}, {k: 'depth', t: 'chk', lab: '깊이 지도를 채널로 추가 (32-bit)', def: false}]},
    stitch: {desc: '스테이지 좌표(또는 행·열·겹침)로 놓은 뒤 겹친 부분의 모양으로 위치를 다시 맞추고 경계를 자연스럽게 섞음. 채널·Z·T는 그대로 유지.', f: [
      {t: 'note', text: n => n.meta.dims.m > 1 ? (n.meta.tiles ? '타일 ' + n.meta.dims.m + '개 · 파일의 스테이지 좌표 사용 (방향은 자동으로 찾음)' : '타일 ' + n.meta.dims.m + '개 · 위치 정보 없음 → 아래 행·열 입력') : '타일 스캔이 아니면 목록에서 타일 사진 여러 장을 Ctrl/⌘으로 함께 고르고 열 수·겹침을 입력'},
      {k: 'cols', t: 'num', lab: '열 수', def: 2, min: 1, step: 1, show: n => !stageTiles(n)},
      {k: 'overlap', t: 'num', lab: '겹침 (%)', def: 10, min: 0, max: 60, step: 0.5, show: n => !stageTiles(n)},
      {k: 'order', t: 'sel', lab: '타일 순서', def: 'row', opts: [['row', '행마다 왼쪽→오른쪽'], ['snake', '행마다 지그재그'], ['col', '열마다 위→아래'], ['snakecol', '열마다 지그재그']], show: n => !stageTiles(n)},
      {k: 'chan', t: 'sel', lab: '맞출 때 쓸 채널', def: '', opts: n => chanOpts(n)},
      {k: 'refine', t: 'chk', lab: '겹친 모양으로 위치 다시 맞추기', def: true},
      {k: 'blend', t: 'sel', lab: '경계', def: 'linear', opts: [['linear', '부드럽게 섞기'], ['none', '섞지 않기 (가운데 타일 우선)']]},
      {k: 'equalize', t: 'chk', lab: '타일 밝기 맞추기', def: false}]},
    drift: {desc: '시간(또는 Z)에 따라 옆으로 밀린 것을 위상 상관으로 찾아 되돌림 (2D 이동, 0.05 px 정밀도).', f: [
      {k: 'axis', t: 'sel', lab: '축', def: n => n.meta.dims.t > 1 ? 't' : 'z', opts: [['t', '시간 (T)'], ['z', 'Z']]}, {k: 'ref', t: 'sel', lab: '기준', def: 'first', opts: [['first', '첫 장'], ['prev', '바로 앞 장 (누적)']]},
      {k: 'chan', t: 'sel', lab: '기준 채널', def: '', opts: n => chanOpts(n)}, {k: 'crop', t: 'chk', lab: '모든 장에 공통인 영역만 남기기', def: false}, {k: 'interp', t: 'sel', lab: '보간', def: 'bilinear', opts: [['bilinear', '이중선형'], ['bicubic', '삼차'], ['nearest', '최근접']]}]},
    bleach: {desc: '시간(또는 Z)에 따라 어두워지는 것을 보정함.', f: [
      {k: 'mode', t: 'sel', lab: '방식', def: 'exp', opts: [['exp', '지수 곡선 맞춤'], ['ratio', '단순 비율 (평균 맞춤)'], ['hist', '히스토그램 맞춤']]}, {k: 'axis', t: 'sel', lab: '축', def: n => n.meta.dims.t > 1 ? 't' : 'z', opts: [['t', '시간 (T)'], ['z', 'Z']]}, {k: 'bg', t: 'num', lab: '배경값 (단순 비율)', def: 0, step: 'any'}]},
    chans: {desc: '남길 채널을 고르고 순서를 바꿈.', f: [{k: 'sel', t: 'order', lab: '채널'}]},
    split: {desc: '채널마다 따로 사본을 만듦.', f: []},
    merge: {desc: '목록에서 Ctrl/⌘으로 함께 고른 사진들의 채널을 하나로 합침 (가로·세로·Z·T 크기가 같아야 함).', f: [{k: 'sel', t: 'mergesel', lab: '합칠 채널'}]},
    unmix: {desc: '채널 사이에 새어 든 신호(겹치는 형광)를 염료별로 나눔 (음수 없는 선형 분해). 염료마다 채널별 상대 세기(지문)가 필요함.', f: [{k: 'mix', t: 'mix', lab: '염료 지문'}, {k: 'method', t: 'sel', lab: '풀이', def: 'nnls', opts: [['nnls', '음수 없는 최소제곱 (권장)'], ['ls', '일반 최소제곱']]}]},
    crop: {desc: '가로·세로 영역, Z·T·타일 범위, 채널을 골라 잘라 냄.', f: [{k: 'rect', t: 'rect', lab: '영역'}, {k: 'z', t: 'range', lab: 'Z 범위', dim: 'z'}, {k: 't', t: 'range', lab: 'T 범위', dim: 't'}, {k: 'm', t: 'range', lab: '타일 범위', dim: 'm'}, {k: 'chans', t: 'chans', lab: '채널'}]},
    rot90: {desc: '90° 단위로 돌림 (화소 값 그대로).', f: [{k: 'k', t: 'sel', lab: '방향', def: '1', opts: [['1', '시계 방향 90°'], ['2', '180°'], ['3', '반시계 방향 90°']]}]},
    rotate: {desc: '임의 각도로 돌림.', f: [{k: 'deg', t: 'num', lab: '각도 (° 시계 방향)', def: 0, step: 0.1}, {k: 'interp', t: 'sel', lab: '보간', def: 'bilinear', opts: [['bilinear', '이중선형'], ['bicubic', '삼차'], ['nearest', '최근접']]}, {k: 'expand', t: 'chk', lab: '잘리지 않게 크기 넓히기', def: true}]},
    flip: {desc: '뒤집음.', f: [{k: 'axis', t: 'sel', lab: '방향', def: 'h', opts: [['h', '좌우'], ['v', '상하'], ['z', 'Z 순서']]}]},
    resample: {desc: '가로·세로(·Z) 크기를 바꾸고 화소 크기를 그에 맞게 고침.', f: [{k: 'fx', t: 'num', lab: '가로·세로 배율', def: 0.5, min: 0.01, max: 16, step: 0.01}, {k: 'fz', t: 'num', lab: 'Z 배율', def: 1, min: 0.01, max: 16, step: 0.01, show: n => n.meta.dims.z > 1}, {k: 'interp', t: 'sel', lab: '보간', def: 'area', opts: [['area', '면적 평균 (줄일 때 권장)'], ['bilinear', '이중선형'], ['bicubic', '삼차'], ['nearest', '최근접']]}, {t: 'note', text: n => '결과: ' + Math.round(n.meta.dims.x * (+fv('fx') || 1)) + ' × ' + Math.round(n.meta.dims.y * (+fv('fx') || 1)) + ' px' + (n.meta.sx > 0 ? ' · 화소 ' + nf(n.meta.sx / (+fv('fx') || 1), 4) + ' µm' : '')}]},
    bin: {desc: 'n×n 화소를 하나로 묶음 (평균 또는 합).', f: [{k: 'n', t: 'num', lab: '가로·세로 묶음', def: 2, min: 1, max: 64, step: 1}, {k: 'nz', t: 'num', lab: 'Z 묶음', def: 1, min: 1, step: 1, show: n => n.meta.dims.z > 1}, {k: 'mode', t: 'sel', lab: '방식', def: 'mean', opts: [['mean', '평균 (원본 형식)'], ['sum', '합 (32-bit)']]}]},
    gauss: {desc: '가우스 흐림 (가장자리는 가장자리 화소 반복).', f: [{k: 'sigma', t: 'num', lab: 'σ (px)', def: 2, min: 0.1, step: 0.1}, {k: 'sigmaZ', t: 'num', lab: 'Z 방향 σ (장)', def: 0, min: 0, step: 0.1, show: n => n.meta.dims.z > 1}]},
    median: {desc: '중앙값 필터 (잡음 점 제거).', f: RANK}, mean: {desc: '평균 필터.', f: RANK}, min: {desc: '최소 필터 (어두운 쪽으로 넓힘).', f: RANK}, max: {desc: '최대 필터 (밝은 쪽으로 넓힘).', f: RANK}, variance: {desc: '분산 필터 (결과는 32-bit).', f: RANK},
    unsharp: {desc: 'ImageJ Unsharp Mask와 같은 식: (원본 − w × 흐림) / (1 − w).', f: [{k: 'sigma', t: 'num', lab: 'σ (px)', def: 1.5, min: 0.1, step: 0.1}, {k: 'weight', t: 'num', lab: '마스크 무게 w', def: 0.6, min: 0.1, max: 0.9, step: 0.05}]},
    sobel: {desc: 'Sobel 가장자리 세기.', f: [{k: 'out', t: 'sel', lab: '결과 형식', def: 'f32', opts: [['f32', '32-bit 실수'], ['same', '원본 형식']]}]},
    log: {desc: 'Laplacian of Gaussian (점·윤곽 강조, 결과는 32-bit).', f: [{k: 'sigma', t: 'num', lab: 'σ (px)', def: 2, min: 0.3, step: 0.1}]},
    morph: {desc: '회색조 형태학 (원 모양 커널은 ImageJ와 같음).', f: [{k: 'op', t: 'sel', lab: '연산', def: 'open', opts: [['open', '열기 (작은 밝은 점 제거)'], ['close', '닫기 (작은 어두운 틈 메우기)'], ['erode', '침식'], ['dilate', '팽창'], ['tophat', 'Top-hat (작은 밝은 구조만)'], ['blackhat', 'Black-hat (작은 어두운 구조만)']]}, ...RANK]},
    calc: {desc: '두 사진(같은 크기) 또는 사진과 상수를 계산함. 두 번째 사진의 채널·Z가 하나면 모든 채널·Z에 씀.', f: [
      {k: 'op', t: 'sel', lab: '계산', def: 'sub', opts: [['add', '더하기 (A + B)'], ['sub', '빼기 (A − B)'], ['mul', '곱하기 (A × B)'], ['div', '나누기 (A ÷ B)'], ['diff', '차이의 절댓값'], ['avg', '평균'], ['min', '작은 값'], ['max', '큰 값'], ['and', 'AND'], ['or', 'OR'], ['xor', 'XOR'], ['addk', '상수 더하기'], ['subk', '상수 빼기'], ['mulk', '상수 곱하기'], ['divk', '상수 나누기'], ['mink', '상수보다 크면 상수로'], ['maxk', '상수보다 작으면 상수로'], ['abs', '절댓값'], ['sqrt', '제곱근'], ['sqr', '제곱'], ['log', '자연로그'], ['invert', '반전 (최댓값 − 값)']]},
      {k: 'with', t: 'item', lab: '두 번째 사진 (B)', show: () => /^(add|sub|mul|div|diff|avg|min|max|and|or|xor)$/.test(fv('op'))},
      {k: 'k', t: 'num', lab: '상수', def: 1, step: 'any', show: () => /k$/.test(fv('op'))},
      {k: 'out', t: 'sel', lab: '결과 형식', def: 'auto', opts: [['auto', '자동 (나누기·곱하기는 32-bit)'], ['same', '원본 형식'], ['f32', '32-bit 실수']]}]},
    convert: {desc: '화소 형식(8·16·32-bit)을 바꿈.', f: [{k: 'dtype', t: 'sel', lab: '새 형식', def: 'u16', opts: [['u8', '8-bit'], ['u16', '16-bit'], ['f32', '32-bit 실수']]}, {k: 'scale', t: 'sel', lab: '값', def: 'clip', opts: [['clip', '그대로 (넘치면 자름)'], ['stretch', '전체 최소~최대를 새 범위로 늘림']]}]},
  };
  const form = $('#aForm');
  const fv = k => { const e = form.querySelector('[data-ak="' + k + '"]'); return e ? (e.type === 'checkbox' ? e.checked : e.value) : undefined; };
  let mixState = null;
  function renderForm() {
    const n = curN(), op = curOp(), D = DEF[op] || {f: []}; form.textContent = '';
    $('#aDesc').textContent = D.desc || '';
    $('#aRun').disabled = !n || AN.busy;
    const multi = AN.sel.size > 1 && SINGLE.has(op);
    $('#aBatchRow').classList.toggle('hide', !multi); $('#aBatchTxt').textContent = '고른 사진 모두에 같은 처리 (각각 사본): ' + AN.sel.size + '개';
    if (!n) return;
    const val = (f, c) => typeof f.def === 'function' ? f.def(n, c) : f.def;
    for (const f of D.f) {
      if (f.show && !f.show(n)) continue;
      if (f.t === 'note') { const t = f.text(n); if (t) form.append(el('p', 'note', t)); continue; }
      const row = el('div', 'row'); const lab = el('label', '', f.lab); row.append(lab); let inp = null;
      if (f.t === 'num') { inp = el('input'); inp.type = 'number'; inp.step = f.step ?? 'any'; if (f.min != null) inp.min = f.min; if (f.max != null) inp.max = f.max; inp.value = val(f); }
      else if (f.t === 'sel') { inp = el('select'); for (const [v, l] of (typeof f.opts === 'function' ? f.opts(n) : f.opts)) inp.append(new Option(l, v)); inp.value = String(val(f) ?? ''); if (f.k === 'ref' || f.k === 'chan') inp.setAttribute('data-noi18n', ''); }
      else if (f.t === 'chk') { const lb = el('label', 'chk'); const c = el('input'); c.type = 'checkbox'; c.checked = !!val(f); c.dataset.ak = f.k; lb.append(c, el('span', '', f.lab)); form.append(lb); c.onchange = () => renderFormSoft(); continue; }
      else if (f.t === 'perch') { inp = el('div', 'perch'); n.disp.ch.forEach((ch, c) => { const l = el('label'); const s = el('span', '', ch.name); s.setAttribute('data-noi18n', ''); const i = el('input'); i.type = 'number'; i.step = '1'; i.value = val(f, c); i.dataset.pc = f.k; i.dataset.c = c; l.append(s, i); inp.append(l); }); row.append(inp); form.append(row); row.style.gridTemplateColumns = '1fr'; continue; }
      else if (f.t === 'range') { const d = n.meta.dims[f.dim]; if (d <= 1) continue; inp = el('div', 'pair'); const a = el('input'), b = el('input'); a.type = b.type = 'number'; a.min = b.min = 1; a.max = b.max = d; a.value = 1; b.value = d; a.dataset.ak = f.k + '0'; b.dataset.ak = f.k + '1'; inp.append(a, el('span', '', '~'), b); row.append(inp); form.append(row); continue; }
      else if (f.t === 'rect') {
        inp = el('div'); const p1 = el('div', 'pair'); for (const k of ['x', 'y', 'w', 'h']) { const i = el('input'); i.type = 'number'; i.min = 0; i.step = 1; i.dataset.ak = 'r' + k; i.placeholder = k; i.title = {x: '왼쪽 X (px)', y: '위 Y (px)', w: '가로 (px)', h: '세로 (px)'}[k]; i.onchange = formToRect; p1.append(i); }
        const p2 = el('div', 'pair'); p2.style.marginTop = '5px'; const dr = el('button', '', '화면에서 그리기'); dr.setAttribute('aria-pressed', AN.rectOn ? 'true' : 'false'); dr.onclick = () => { AN.rectOn = !AN.rectOn; dr.setAttribute('aria-pressed', AN.rectOn ? 'true' : 'false'); wrapA.classList.toggle('rect', AN.rectOn); quick(); overlay(); };
        const full = el('button', '', '전체'); full.onclick = () => { const d = n.meta.dims; AN.rect = {x: 0, y: 0, w: d.x, h: d.y}; rectToForm(); quick(); overlay(); };
        p2.append(dr, full); inp.append(p1, p2); row.append(inp); form.append(row); if (!AN.rect) { const d = n.meta.dims; AN.rect = {x: 0, y: 0, w: d.x, h: d.y}; } rectToForm(); continue;
      }
      else if (f.t === 'chans' || f.t === 'order') {
        inp = el('div', 'chl'); const ord = n.disp.ch.map((c, i) => i);
        const draw1 = () => { inp.textContent = ''; ord.forEach((c, j) => { const l = el('label'); const cb = el('input'); cb.type = 'checkbox'; cb.checked = true; cb.dataset.ch = c; const s = el('span', '', (c + 1) + '. ' + n.disp.ch[c].name); s.setAttribute('data-noi18n', ''); l.append(cb, s); if (f.t === 'order') { const up = el('button', '', '↑'), dn = el('button', '', '↓'); up.title = '위로'; dn.title = '아래로'; up.onclick = e => { e.preventDefault(); if (j > 0) { [ord[j - 1], ord[j]] = [ord[j], ord[j - 1]]; draw1(); } }; dn.onclick = e => { e.preventDefault(); if (j < ord.length - 1) { [ord[j + 1], ord[j]] = [ord[j], ord[j + 1]]; draw1(); } }; l.append(up, dn); } inp.append(l); }); };
        draw1(); inp.dataset.ak = f.k; row.append(inp); form.append(row); continue;
      }
      else if (f.t === 'mergesel') {
        inp = el('div', 'chl'); const ids = selIds(); if (ids.length < 2) { form.append(el('p', 'note warn', '목록에서 합칠 사진을 2개 이상 Ctrl/⌘으로 함께 고르세요.')); continue; }
        ids.forEach((id, i) => { const x = node(id); x.disp.ch.forEach((c, ci) => { const l = el('label'); const cb = el('input'); cb.type = 'checkbox'; cb.checked = true; cb.dataset.mi = i; cb.dataset.mc = ci; const s = el('span', '', x.name + ' — ' + c.name); s.setAttribute('data-noi18n', ''); l.append(cb, s); inp.append(l); }); });
        row.append(inp); form.append(row); row.style.gridTemplateColumns = '1fr'; continue;
      }
      else if (f.t === 'item') { inp = el('select'); inp.setAttribute('data-noi18n', ''); for (const x of AN.nodes.values()) if (x.id !== n.id) inp.append(new Option(x.name + ' [' + subOf(x.meta) + ']', x.id)); const s2 = [...AN.sel].find(i => i !== n.id); if (s2) inp.value = s2; }
      else if (f.t === 'mix') { form.append(mixEditor(n)); continue; }
      if (inp) { inp.dataset.ak = f.k; inp.onchange = () => renderFormSoft(); row.append(inp); const u = typeof f.unit === 'function' ? f.unit(n) : f.unit; if (u) { const p = el('div', 'pair'); row.removeChild(inp); p.append(inp, el('span', 'u', u)); row.append(p); } form.append(row); }
    }
  }
  function renderFormSoft() {   // 값은 두고 보이기 조건·설명만 다시 (예: 계산기 종류에 따라 칸 보이기)
    const keep = {}; form.querySelectorAll('[data-ak]').forEach(e => keep[e.dataset.ak] = e.type === 'checkbox' ? e.checked : e.value);
    const pcs = {}; form.querySelectorAll('[data-pc]').forEach(e => pcs[e.dataset.pc + e.dataset.c] = e.value);
    renderForm();
    form.querySelectorAll('[data-ak]').forEach(e => { const v = keep[e.dataset.ak]; if (v !== undefined) { if (e.type === 'checkbox') e.checked = v; else if (e.tagName !== 'DIV') e.value = v; } });
    form.querySelectorAll('[data-pc]').forEach(e => { const v = pcs[e.dataset.pc + e.dataset.c]; if (v !== undefined) e.value = v; });
    const D = DEF[curOp()]; if (D) for (const f of D.f) if (f.t === 'note') { /* 설명 갱신 */ }
  }
  function rectToForm() { const r = AN.rect; if (!r) return; for (const k of ['x', 'y', 'w', 'h']) { const i = form.querySelector('[data-ak="r' + k + '"]'); if (i) i.value = r[k]; } }
  function formToRect() { const g = k => +(form.querySelector('[data-ak="r' + k + '"]') || {}).value || 0; AN.rect = {x: g('x'), y: g('y'), w: g('w'), h: g('h')}; quick(); overlay(); }
  const selIds = () => treeOrder().out.filter(r => r.n && AN.sel.has(r.n.id)).map(r => r.n.id);

  // 염료 지문 표 (염료 × 채널, 행마다 합 100%)
  function mixEditor(n) {
    const nc = n.meta.dims.c, box = el('div');
    if (!mixState || mixState.id !== n.id || mixState.rows[0].v.length !== nc) mixState = {id: n.id, rows: n.disp.ch.map((c, i) => ({name: c.name, v: Array.from({length: nc}, (_, j) => j === i ? 100 : 0)}))};
    const tb = el('table', 'mix'), hd = el('tr'); hd.append(el('th', '', '염료 / 채널')); n.disp.ch.forEach(c => { const th = el('th', '', c.name); th.setAttribute('data-noi18n', ''); hd.append(th); }); hd.append(el('th', '', '')); tb.append(hd);
    mixState.rows.forEach((r, i) => {
      const tr_ = el('tr'), tdn = el('td'), ni = el('input'); ni.className = 'nm'; ni.type = 'text'; ni.value = r.name; ni.setAttribute('data-noi18n', ''); ni.onchange = () => r.name = ni.value; tdn.append(ni); tr_.append(tdn);
      r.v.forEach((v, j) => { const td = el('td'), x = el('input'); x.type = 'number'; x.step = 'any'; x.min = 0; x.value = +v.toFixed(2); x.onchange = () => r.v[j] = +x.value || 0; td.append(x); tr_.append(td); });
      const td = el('td'), rm = el('button', '', '×'); rm.title = '이 염료 빼기'; rm.style.height = '26px'; rm.onclick = e => { e.preventDefault(); if (mixState.rows.length > 1) { mixState.rows.splice(i, 1); renderFormSoft(); } }; td.append(rm); tr_.append(td);
      tb.append(tr_);
    });
    box.append(tb);
    const b = el('div', 'btns');
    const auto = el('button', '', '이 사진에서 자동 추정'); auto.title = '채널마다 그 채널이 가장 강한 밝은 화소들의 비율로 지문을 추정'; auto.onclick = async e => { e.preventDefault(); try { const r = await aj('info', {what: 'fingerprint', id: n.id, auto: true, z: AN.pos.z, t: AN.pos.t, m: AN.pos.m}); r.fp.forEach((fp, i) => { if (mixState.rows[i]) mixState.rows[i].v = fp.map(v => v * 100); }); renderFormSoft(); toast('지문을 추정함 (단일 염색 대조군이 있으면 그쪽이 더 정확함)'); } catch (er) { toast(errMsg(er)); } };
    const ref = el('button', '', '대조군 사진에서 가져오기'); ref.title = '목록에서 함께 고른 다른 사진(단일 염색 대조군)마다 가장 밝은 채널 기준 지문을 구함'; ref.onclick = async e => {
      e.preventDefault(); const others = selIds().filter(i => i !== n.id); if (!others.length) return toast('목록에서 단일 염색 대조군 사진을 Ctrl/⌘으로 함께 고르세요');
      try { mixState.rows = []; for (const id of others) { const x = node(id); if (x.meta.dims.c !== nc) { toast('채널 수가 다른 사진은 건너뜀: ' + x.name); continue; } const r = await aj('info', {what: 'fingerprint', id, frac: 0.02}); mixState.rows.push({name: x.name, v: r.fp[0].map(v => v * 100)}); } if (!mixState.rows.length) mixState = null; renderFormSoft(); } catch (er) { toast(errMsg(er)); }
    };
    const addr = el('button', '', '염료 추가'); addr.onclick = e => { e.preventDefault(); if (mixState.rows.length < nc) { mixState.rows.push({name: 'Dye ' + (mixState.rows.length + 1), v: Array(nc).fill(0)}); renderFormSoft(); } };
    b.append(auto, ref, addr); box.append(b);
    box.append(el('p', 'note', '행마다 한 염료가 각 채널에 나타나는 비율(%). 염료 수는 채널 수 이하.'));
    return box;
  }

  // 입력값 → 처리 매개변수
  function collect(n, op) {
    const p = {}, D = DEF[op] || {f: []};
    for (const f of D.f) {
      if (f.show && !f.show(n)) continue;
      if (f.t === 'num') { const v = fv(f.k); if (v !== undefined && v !== '') p[f.k] = +v; }
      else if (f.t === 'sel') { const v = fv(f.k); if (v === undefined) continue; if ((f.k === 'ref' || f.k === 'chan') ) { if (v !== '') p[f.k] = +v; } else if (f.k === 'k') p.k = +v; else if (f.k === 'out' && v === 'auto') {} else p[f.k] = v; }
      else if (f.t === 'chk') p[f.k] = !!fv(f.k);
      else if (f.t === 'perch') p[f.k] = [...form.querySelectorAll('[data-pc="' + f.k + '"]')].map(e => +e.value || 0);
      else if (f.t === 'range') { const a = fv(f.k + '0'), b = fv(f.k + '1'); if (a !== undefined) { p[f.k + '0'] = Math.max(0, (+a || 1) - 1); p[f.k + '1'] = Math.max(0, (+b || 1) - 1); } }
      else if (f.t === 'rect') { const r = AN.rect; if (r) Object.assign(p, {x: r.x, y: r.y, w: r.w, h: r.h}); }
      else if (f.t === 'chans' || f.t === 'order') { const v = [...form.querySelectorAll('[data-ak="' + f.k + '"] input[data-ch]')].filter(e => e.checked).map(e => +e.dataset.ch); p[f.k] = v; }
      else if (f.t === 'mergesel') p.sel = [...form.querySelectorAll('input[data-mi]')].filter(e => e.checked).map(e => [+e.dataset.mi, +e.dataset.mc]);
      else if (f.t === 'item') { const v = fv(f.k); if (v) p.__with = +v; }
      else if (f.t === 'mix') { p.mix = mixState.rows.map(r => r.v.map(x => Math.max(0, x))); p.names = mixState.rows.map(r => r.name); }
    }
    if (op === 'rot90' && p.k) p.k = +p.k;
    if (op === 'resample' && p.fx) p.fy = p.fx;
    if (op === 'stitch' && stageTiles(n)) { delete p.cols; delete p.overlap; delete p.order; }
    return p;
  }

  /* ---------- 실행 ---------- */
  T.event && T.event.listen('ana-progress', e => { const q = e.payload || {}; if (q.job === AN.job) setProg(q.p); });
  function setProg(p) { $('#aBar').style.width = Math.round((p || 0) * 100) + '%'; $('#aPct').textContent = Math.round((p || 0) * 100) + '%'; }
  function busyUI(on, label) { AN.busy = on; $('#aProg').classList.toggle('hide', !on); $('#aRun').disabled = on || !curN(); if (on) { setProg(0); msg(label || '처리 중…'); } else msg(''); }
  $('#aCancel').onclick = () => { T.core.invoke('ana_cancel', {job: AN.job}).catch(() => {}); msg('취소하는 중…'); };
  async function runOne(ids, op, p, label) {
    AN.job = (AN.job + 1) % 1e9 || 1; const r = await aj('op', {ids, op, p, job: AN.job});
    const par = ids[0], src = node(par), out = [];
    r.items.forEach((x, i) => {
      let nm = op === 'split' ? autoName(op, p, src, i) : tr(autoName(op, p, src, i));
      const n = addNode(x.id, x.meta, par, src.file, '', {name: nm, op});
      if (op === 'split' && src.disp.ch[i]) n.disp.ch[0] = {...src.disp.ch[i]};
      if (op === 'chans' && p.sel) n.disp.ch = p.sel.map(c => ({...src.disp.ch[c]}));
      if (op === 'crop' && p.chans && p.chans.length) n.disp.ch = p.chans.map(c => ({...src.disp.ch[c]}));
      if (op === 'merge' && p.sel) n.disp.ch = p.sel.map(([mi, mc]) => ({...node(ids[mi]).disp.ch[mc]}));
      if (op === 'unmix' && p.names) n.disp.ch.forEach((c, k) => { if (p.names[k]) c.name = p.names[k]; });
      if (op === 'edof' && p.depth) { const dc = n.disp.ch[n.disp.ch.length - 1]; dc.name = '깊이'; dc.col = [255, 255, 255]; dc.on = false; }
      out.push(n);
    });
    return out;
  }
  function autoName(op, p, src, i) {   // 사본 이름: 처리 이름 + 핵심 값
    const b = OPN[op] || op, q = p || {};
    switch (op) {
      case 'zproj': return 'Z 투영 (' + ({max: '최대', avg: '평균', min: '최소', sum: '합'}[q.mode] || '최대') + ')';
      case 'decon': return b + ' · ' + (q.iters || 20) + '회 반복' + (q.dims === '2d' ? ' · 2D' : '');
      case 'clear': return b + ' (' + (q.scale || 1) + (src.meta.sx > 0 ? ' µm' : ' px') + ')';
      case 'rollball': return b + ' (r ' + (q.r || 50) + ')';
      case 'gauss': return b + ' (σ ' + (q.sigma || 2) + ')';
      case 'median': case 'mean': case 'min': case 'max': case 'variance': return b + ' (r ' + (q.r || 2) + ')';
      case 'morph': return ({open: '열기', close: '닫기', erode: '침식', dilate: '팽창', tophat: 'Top-hat', blackhat: 'Black-hat'}[q.op] || b) + ' (r ' + (q.r || 2) + ')';
      case 'split': return src.disp.ch[i] ? src.disp.ch[i].name : 'Ch' + (i + 1);
      case 'chans': return '채널 ' + (q.sel || []).map(c => c + 1).join('·');
      case 'resample': return b + ' (×' + (q.fx || 1) + ')';
      case 'bin': return b + ' ' + (q.n || 2) + '×' + (q.n || 2);
      case 'rot90': return ({1: '시계 방향 90°', 2: '180° 회전', 3: '반시계 방향 90°'})[q.k] || b;
      case 'rotate': return b + ' ' + (q.deg || 0) + '°';
      case 'flip': return ({h: '좌우 뒤집기', v: '상하 뒤집기', z: 'Z 순서 뒤집기'})[q.axis] || b;
      case 'calc': return b + ' (' + (q.op || '') + ')';
      case 'convert': return ({u8: '8-bit', u16: '16-bit', f32: '32-bit'})[q.dtype] || b;
      case 'bleach': return b + ' (' + ({exp: '지수', ratio: '비율', hist: '히스토그램'}[q.mode] || '') + ')';
      default: return b;
    }
  }
  $('#aRun').onclick = async () => {
    const n = curN(); if (!n || AN.busy) return; const op = curOp(); let p;
    try { p = collect(n, op); } catch (e) { return toast(errMsg(e)); }
    let jobs = [];
    if (op === 'merge') { const ids = selIds(); if (ids.length < 2) return toast('합칠 사진을 2개 이상 함께 고르세요'); if (!p.sel || !p.sel.length) return toast('합칠 채널을 고르세요'); jobs = [[ids, p]]; }
    else if (op === 'stitch') { const ids = AN.sel.size > 1 ? selIds() : [n.id]; jobs = [[ids, p]]; }
    else if (op === 'calc') { const w = p.__with; delete p.__with; const two = /^(add|sub|mul|div|diff|avg|min|max|and|or|xor)$/.test(p.op); if (two && !w) return toast('두 번째 사진(B)을 고르세요'); jobs = [[two ? [n.id, w] : [n.id], p]]; }
    else { const ids = AN.sel.size > 1 && $('#aBatch').checked ? selIds() : [n.id]; jobs = ids.map(id => [[id], p]); }
    busyUI(true, (OPN[op] || op) + ' 처리 중…'); let last = null, fails = [];
    const t0 = performance.now();
    for (let i = 0; i < jobs.length; i++) {
      const [ids, pp] = jobs[i]; if (jobs.length > 1) msg('(' + (i + 1) + '/' + jobs.length + ') ' + (OPN[op] || op) + ' — ' + node(ids[0]).name);
      try { const out = await runOne(ids, op, pp); last = out[out.length - 1] || last; renderTree(); }
      catch (e) { const m = errMsg(e); fails.push(node(ids[0]).name + ': ' + m); if (/취소/.test(m)) break; }
    }
    busyUI(false); renderTree();
    if (last) { await select(last.id); toast((OPN[op] || op) + ' 완료 · ' + nf((performance.now() - t0) / 1000, 2) + ' s' + (jobs.length > 1 ? ' · ' + (jobs.length - fails.length) + '/' + jobs.length : '')); }
    if (fails.length) toast(fails.join(' / '));
  };

  /* ---------- 내보내기 ---------- */
  const safeName = s => String(s || 'image').replace(/[\\/:*?"<>|]+/g, '_').replace(/\s+/g, ' ').trim().slice(0, 120) || 'image';
  const fullName = n => { const parts = []; let x = n; while (x) { parts.unshift(x.name); x = x.parent ? node(x.parent) : null; } return parts.join(' - '); };
  $('#aSave').onclick = async () => {
    const ids = selIds(); if (!ids.length) return;
    let targets = [];
    if (ids.length === 1) { const n = node(ids[0]); const p = await T.dialog.save({title: tr('OME-TIFF로 저장'), defaultPath: joinP(outDir || lastDir || '', safeName(fullName(n)) + '.ome.tif'), filters: [{name: 'OME-TIFF', extensions: ['ome.tif', 'tif', 'tiff']}]}); if (!p) return; targets = [[n, p]]; }
    else { const d = await T.dialog.open({directory: true, title: tr('저장할 폴더 선택'), defaultPath: outDir || lastDir || undefined}); if (!d) return; const used = new Set(); targets = ids.map(id => { const n = node(id); let b = safeName(fullName(n)), k = 2, f = b; while (used.has(f.toLowerCase())) f = b + '_' + k++; used.add(f.toLowerCase()); return [n, joinP(Array.isArray(d) ? d[0] : d, f + '.ome.tif')]; }); }
    busyUI(true, 'OME-TIFF 저장 중…'); let ok = 0;
    for (const [n, p] of targets) { try { AN.job = (AN.job + 1) % 1e9 || 1; await aj('save', {id: n.id, path: p, names: n.disp.ch.map(c => c.name), colors: n.disp.ch.map(c => c.col), name: n.name, job: AN.job}); ok++; } catch (e) { toast(n.name + ': ' + errMsg(e)); } }
    busyUI(false); if (ok) toast('OME-TIFF 저장함 (' + ok + '개)' + (targets.length === 1 ? ': ' + targets[0][1] : ''));
  };
  async function sendRGB(n, ch, label) {
    const nm = safeName(n.name + (n.meta.dims.z > 1 ? '_Z' + (AN.pos.z + 1) : '') + (n.meta.dims.t > 1 ? '_T' + (AN.pos.t + 1) : '') + (label ? '_' + label : ''));
    const r = await aj('rgb', {id: n.id, z: AN.pos.z, t: AN.pos.t, m: AN.pos.m, ch, name: nm}); return r.path;
  }
  $('#aSend').onclick = async () => {
    const n = curN(); if (!n) return; busyUI(true, '그림 만드는 중…');
    try { const p = await sendRGB(n, dispArgs(n)); busyUI(false); setMode('edit'); await loadPaths([p]); toast('그림 편집으로 보냄 · 화소 크기 ' + (n.meta.sx > 0 ? nf(n.meta.sx * 1000, 4) + ' nm' : '모름')); } catch (e) { busyUI(false); toast(errMsg(e)); }
  };
  $('#aSendCh').onclick = async () => {
    const n = curN(); if (!n) return; const gray = $('#aSendGray').checked, ps = []; busyUI(true, '채널별 그림 만드는 중…');
    try { for (let c = 0; c < n.disp.ch.length; c++) { if (!n.disp.ch[c].on) continue; const ch = dispArgs(n).map((x, k) => ({...x, on: k === c, c: gray ? [255, 255, 255] : x.c})); ps.push(await sendRGB(n, ch, n.disp.ch[c].name)); } busyUI(false); if (!ps.length) return toast('보이는 채널이 없음'); setMode('edit'); await loadPaths(ps); toast('그림 편집으로 보낸 채널: ' + ps.length + '개'); } catch (e) { busyUI(false); toast(errMsg(e)); }
  };
  $('#aSaveRgb').onclick = async () => {
    const n = curN(); if (!n) return; const p = await T.dialog.save({title: tr('그림 저장'), defaultPath: joinP(outDir || lastDir || '', safeName(fullName(n)) + '.tif'), filters: [{name: 'TIFF', extensions: ['tif', 'tiff']}]}); if (!p) return;
    busyUI(true, '저장 중…'); try { await aj('rgb', {id: n.id, z: AN.pos.z, t: AN.pos.t, m: AN.pos.m, ch: dispArgs(n), path: p}); toast('저장함: ' + p); } catch (e) { toast(errMsg(e)); } busyUI(false);
  };
  $('#aReplay').onclick = async () => {
    const n = curN(); if (!n) return; const steps = n.meta.hist.filter(h => h.op !== 'open');
    if (!steps.length) return toast('이 사진에는 처리 단계가 없음 (원본)');
    const bad = steps.filter(h => !SINGLE.has(h.op)); if (bad.length) return toast('여러 사진을 쓰는 단계는 다시 쓸 수 없음: ' + bad.map(h => OPN[h.op] || h.op).join(', '));
    const targets = selIds().filter(id => id !== n.id); if (!targets.length) return toast('목록에서 적용할 사진을 Ctrl/⌘으로 함께 고르세요');
    busyUI(true, '같은 처리 적용 중…'); let done = 0, last = null;
    for (const id of targets) { let cur = id; try { for (const h of steps) { msg(node(id).name + ' — ' + (OPN[h.op] || h.op)); const out = await runOne([cur], h.op, h.p || {}); cur = out[out.length - 1].id; last = cur; } done++; } catch (e) { toast(node(id).name + ': ' + errMsg(e)); if (/취소/.test(errMsg(e))) break; } renderTree(); }
    busyUI(false); if (last) await select(last); toast('같은 처리 적용함 — 사진 수: ' + done + ', 단계 수: ' + steps.length);
  };

  /* ---------- 탭 ---------- */
  let atab = 'proc';
  sec.querySelectorAll('.atabs button').forEach(b => b.onclick = () => { atab = b.dataset.at; sec.querySelectorAll('.atabs button').forEach(x => x.setAttribute('aria-selected', x === b ? 'true' : 'false')); sec.querySelectorAll('.apane').forEach(p => p.classList.toggle('on', p.dataset.ap === atab)); });
  sec.querySelector('.atabs button').click();

  /* ---------- 키보드: 분석 화면에서는 그림 편집 단축키(되돌리기·사진 넘기기·지우기 등)가 동작하지 않게 ---------- */
  sec.addEventListener('keydown', e => e.stopPropagation());
  window.addEventListener('keydown', e => {
    if (AN.mode !== 'ana') return; const t = e.target;
    if (t && t.closest && (t.closest('#ana') || t.closest('.modal,header'))) return;
    if (document.querySelector('.modal:not(.hide)')) return;
    e.stopImmediatePropagation();
  }, true);

  /* ---------- 작업 파일(.mgproj) 저장·열기: 원본은 위치만, 처리한 사본은 OME-TIFF로 옆 폴더에 ---------- */
  anaHook = {
    has: () => AN.nodes.size > 0,
    wrap: () => AN.mode === 'ana' ? wrapA : null,
    drop: ps => { const lif = ps.some(p => /\.lif$/i.test(p)); if (AN.mode === 'ana' || lif) { openPaths(ps); return true; } return false; },
    save: async projPath => {
      const dir = projPath.replace(/\.mgproj$/i, '') + '_data', dname = nameOf(dir), out = {ver: 1, dir: dname, files: AN.files.map(f => ({path: f.path, name: f.name})), nodes: [], cur: AN.cur};
      const keyOf = new Map(); let k = 0; const {out: ord} = treeOrder();
      for (const r of ord) if (r.n) keyOf.set(r.n.id, ++k);
      let saved = 0;
      for (const r of ord) {
        if (!r.n) continue; const n = r.n, rec = {key: keyOf.get(n.id), parent: n.parent ? keyOf.get(n.parent) : 0, file: n.file, series: n.series, name: n.name, op: n.op, group: n.group, disp: n.disp, cur: n.id === AN.cur};
        if (n.parent) { const fn = String(rec.key).padStart(3, '0') + '_' + safeName(n.name).replace(/\s+/g, '_') + '.ome.tif'; msg('사본 저장 중… ' + n.name); AN.job = (AN.job + 1) % 1e9 || 1; await aj('save', {id: n.id, path: joinP(dir, fn), names: n.disp.ch.map(c => c.name), colors: n.disp.ch.map(c => c.col), name: n.name, job: AN.job}); rec.data = fn; saved++; }
        out.nodes.push(rec);
      }
      msg(''); out.saved = saved; return out;
    },
    load: async (A, projPath) => {
      if (!A || !Array.isArray(A.nodes)) return;
      for (const n of AN.nodes.values()) aj('close', {id: n.id}).catch(() => {}); AN.nodes.clear(); AN.files = []; AN.sel.clear(); AN.cur = 0;
      const dir = joinP(dirOf(projPath), A.dir || nameOf(projPath.replace(/\.mgproj$/i, '') + '_data')), idOf = new Map(), miss = [];
      for (const f of A.files || []) {
        try { const r = await aj('open', {path: f.path}); AN.files.push({path: f.path, name: f.name || nameOf(f.path), kind: r.kind}); for (const rec of A.nodes.filter(x => !x.parent && x.file === f.path)) { const it = r.items.find(x => x.series === rec.series) || r.items[0]; if (!it) continue; const n = addNode(it.id, it.meta, null, f.path, it.series, {name: rec.name, disp: rec.disp}); n.group = rec.group || ''; idOf.set(rec.key, it.id); } }
        catch (e) { miss.push(nameOf(f.path)); }
      }
      for (const rec of A.nodes.filter(x => x.parent)) {
        const par = idOf.get(rec.parent); if (!par || !rec.data) { miss.push(rec.name); continue; }
        try { const r = await aj('open', {path: joinP(dir, rec.data)}); const it = r.items[0]; const n = addNode(it.id, it.meta, par, node(par).file, '', {name: rec.name, op: rec.op, disp: rec.disp}); n.group = rec.group || ''; idOf.set(rec.key, it.id); }
        catch (e) { miss.push(rec.name); }
      }
      const c = A.nodes.find(x => x.cur); renderTree(); if (AN.nodes.size) { setMode('ana'); await select(idOf.get(c && c.key) || [...AN.nodes.keys()][0], true); }
      toast('분석 데이터 복원: ' + AN.nodes.size + '개' + (miss.length ? ' · 찾지 못한 것: ' + miss.join(', ') : ''));
    },
  };

  setMode(AN.mode, false); renderTree(); renderDisp(); renderInfo(); renderForm();
  window.__ana = {AN, openPaths, select, setMode, runOne, collect, renderForm, draw, node};
})();
