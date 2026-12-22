/* ===== 분석 작업 공간 (데스크톱 앱 전용): .lif·OME-TIFF 등 다차원 사진 읽기 · 보기 · 처리(Process) · 저장 =====
   원본은 바꾸지 않고 처리할 때마다 사본을 만듦 (계산은 앱의 Rust 엔진). 표시 설정(색·밝기 범위·감마)은 화면에만 적용
   정량(Quantify)은 anaq.js가 이 파일이 내놓는 window.__anaCore를 써서 붙음 */
(() => {
  const aj = (cmd, args = {}) => T.core.invoke('ana_json', {cmd, args});
  const ab = async (cmd, args = {}) => { const r = await T.core.invoke('ana_bin', {cmd, args}); return r instanceof ArrayBuffer ? r : r && r.buffer ? r.buffer : new Uint8Array(r || []).buffer; };
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; return e; };
  const tip = (e, t) => { if (t) e.dataset.tip = t; else delete e.dataset.tip; return e; };
  const hex = c => '#' + c.map(v => (v | 0).toString(16).padStart(2, '0')).join('');
  const unhex = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) || 0);
  const nf = (v, d = 3) => v == null || !isFinite(v) ? '-' : Math.abs(v) >= 1000 ? Math.round(v).toLocaleString() : (+v.toPrecision(Math.max(d, 1))).toString();
  const nv = v => v == null || !isFinite(v) ? '' : String(+(+v).toPrecision(6));   // 입력 칸용 (천 단위 쉼표 없음)
  const errMsg = e => String(e && e.message || e || '').replace(/^Error:\s*/, '');
  const Q = () => window.__anaQ || null;   // 정량 모듈 (anaq.js)
  const S = () => window.__anaS || null;   // 분석 모듈 (anaa.js)
  // CSS 색 변수(light-dark 포함)를 캔버스에 쓸 수 있는 실제 색으로
  let probe = null;
  const cssColor = (k, fb = '#888') => { if (!probe) { probe = document.createElement('i'); probe.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none'; (document.getElementById('ana') || document.body).append(probe); } probe.style.color = ''; probe.style.color = 'var(' + k + ')'; return getComputedStyle(probe).color || fb; };

  /* ---------- 마우스를 올리면 보이는 설명 (data-tip) ---------- */
  const TIP = el('div', 'atip'); TIP.setAttribute('data-noi18n', ''); TIP.setAttribute('role', 'tooltip'); document.body.append(TIP);
  let tipEl = null, tipT = 0;
  const hideTip = () => { clearTimeout(tipT); tipEl = null; TIP.classList.remove('on'); };
  function showTip(t) {
    const s = t.dataset.tip; if (!s || !document.body.contains(t)) return;
    TIP.textContent = tr(s); TIP.classList.add('on');
    const r = t.getBoundingClientRect(), w = TIP.offsetWidth, h = TIP.offsetHeight, vw = innerWidth, vh = innerHeight, side = t.closest('.dpop,.alut,.qtools');
    let x = side ? r.right + 8 : r.left, y = side ? r.top : r.bottom + 6;
    if (x + w > vw - 6) x = side ? r.left - w - 8 : vw - w - 6; if (x < 6) x = 6;
    if (y + h > vh - 6) y = side ? vh - h - 6 : r.top - h - 6; if (y < 6) y = 6;
    TIP.style.left = x + 'px'; TIP.style.top = y + 'px';
  }
  document.addEventListener('mouseover', e => {
    const t = e.target && e.target.closest ? e.target.closest('[data-tip]') : null; if (t === tipEl) return;
    hideTip(); if (!t) return; tipEl = t; tipT = setTimeout(() => showTip(t), t.closest('.dpop') ? 150 : 450);
  });
  document.addEventListener('pointerdown', hideTip, true); document.addEventListener('keydown', hideTip, true); window.addEventListener('wheel', hideTip, {passive: true});

  /* ---------- 고르기 칸: 항목마다 설명을 보여 주는 펼침 목록 ---------- */
  let popOpen = null;
  function closePop() { if (popOpen) { popOpen.pop.remove(); popOpen.box.setAttribute('aria-expanded', 'false'); popOpen = null; } }
  document.addEventListener('pointerdown', e => { if (popOpen && !popOpen.pop.contains(e.target) && !popOpen.box.contains(e.target)) closePop(); }, true);
  window.addEventListener('resize', closePop); window.addEventListener('scroll', e => { if (popOpen && !popOpen.pop.contains(e.target)) closePop(); }, true);
  function mkSel(opts, value, onChange, cls) {
    // opts: [값, 이름, 설명] 또는 {hdr: '묶음 이름'}
    const items = opts.map(o => Array.isArray(o) ? {v: String(o[0]), l: o[1], tip: o[2]} : o.hdr ? o : {...o, v: String(o.v)});
    const box = el('div', 'dsel' + (cls ? ' ' + cls : '')); box.tabIndex = 0; box.setAttribute('role', 'combobox'); box.setAttribute('aria-expanded', 'false');
    const lab = el('span', 'dl'), car = el('span', 'dc', '▾'); box.append(lab, car);
    const sel = items.filter(i => !i.hdr);
    let cur = sel.some(i => i.v === String(value)) ? String(value) : (sel[0] || {}).v;
    const set = (v, fire) => { const it = sel.find(i => i.v === String(v)); if (!it) return; const ch = cur !== it.v; cur = it.v; lab.textContent = it.l; tip(box, it.tip || box.dataset.ftip || ''); if (fire && ch) { box.dispatchEvent(new Event('change')); if (onChange) onChange(cur); } };
    Object.defineProperty(box, 'value', {get: () => cur, set: v => set(v, false)});
    set(cur, false);
    function open() {
      if (popOpen && popOpen.box === box) return closePop(); closePop(); hideTip();
      const pop = el('div', 'dpop'); pop.setAttribute('role', 'listbox');
      for (const it of items) {
        if (it.hdr) { pop.append(el('div', 'dh', it.hdr)); continue; }
        const o = el('div', 'do' + (it.v === cur ? ' on' : ''), it.l); o.setAttribute('role', 'option'); o.dataset.v = it.v; tip(o, it.tip);
        o.onclick = () => { closePop(); set(it.v, true); box.focus(); };
        pop.append(o);
      }
      document.body.append(pop); const r = box.getBoundingClientRect();
      pop.style.minWidth = r.width + 'px'; pop.style.left = Math.min(r.left, innerWidth - pop.offsetWidth - 6) + 'px';
      const below = innerHeight - r.bottom - 8, above = r.top - 8;
      if (below >= Math.min(pop.offsetHeight, 260) || below >= above) { pop.style.top = r.bottom + 2 + 'px'; pop.style.maxHeight = below + 'px'; }
      else { pop.style.maxHeight = above + 'px'; pop.style.top = Math.max(6, r.top - 2 - Math.min(pop.offsetHeight, above)) + 'px'; }
      const on = pop.querySelector('.do.on'); if (on) on.scrollIntoView({block: 'nearest'});
      popOpen = {box, pop}; box.setAttribute('aria-expanded', 'true');
    }
    box.addEventListener('click', open);
    box.addEventListener('keydown', e => {
      const i = sel.findIndex(x => x.v === cur);
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); const j = Math.max(0, Math.min(sel.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1))); set(sel[j].v, true); if (popOpen) { popOpen.pop.querySelectorAll('.do').forEach(o => o.classList.toggle('on', o.dataset.v === cur)); } }
      else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); if (popOpen) closePop(); else open(); }
      else if (e.key === 'Escape' && popOpen) { e.preventDefault(); closePop(); }
    });
    return box;
  }

  /* ---------- 오른쪽 클릭 메뉴 ---------- */
  let ctxOpen = null;
  function ctxClose(save = true) { if (ctxOpen) { const m = ctxOpen; ctxOpen = null; try { if (m._close) m._close(save); } finally { m.remove(); } } }
  document.addEventListener('pointerdown', e => { if (ctxOpen && !ctxOpen.contains(e.target)) ctxClose(); }, true);
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && ctxOpen) { e.preventDefault(); ctxClose(false); } }, true);
  window.addEventListener('blur', ctxClose); window.addEventListener('resize', ctxClose);
  // items: {label, tip, on} · '-' · 입력 칸 {field: 'name'|'memo', label, value, ph}. 입력 칸은 메뉴를 닫을 때 opt.onSave({name, memo})로 저장 (Esc는 취소)
  function ctxMenu(x, y, items, opt = {}) {
    ctxClose(); hideTip(); const m = el('div', 'actx'); m.setAttribute('role', 'menu'); const fields = [];
    for (const it of items.filter(Boolean)) {
      if (it === '-') { m.append(el('div', 'sep')); continue; }
      if (it.field) {
        const w = el('div', 'cfield'), lb = el('label', '', it.label), inp = el(it.field === 'memo' ? 'textarea' : 'input'); if (it.field !== 'memo') inp.type = 'text';
        inp.value = it.value || ''; if (it.ph) inp.placeholder = it.ph; inp.setAttribute('aria-label', it.label);
        inp.addEventListener('keydown', e => { e.stopPropagation(); if (e.key === 'Enter' && !e.isComposing && (it.field !== 'memo' || !e.shiftKey)) { e.preventDefault(); ctxClose(true); } });
        w.append(lb, inp); m.append(w); fields.push([it.field, inp, it.value || '']); m.classList.add('wide'); continue;
      }
      const b = el('button', '', it.label); b.setAttribute('role', 'menuitem'); tip(b, it.tip); if (it.disabled) b.disabled = true;
      b.onclick = () => { ctxClose(true); it.on(); }; m.append(b);
    }
    if (fields.length && opt.onSave) m._close = save => { if (!save) return; const v = {}; let ch = false; for (const [k, inp, v0] of fields) { v[k] = k === 'memo' ? inp.value.replace(/\s+$/, '') : inp.value.trim(); if (v[k] !== v0) ch = true; } if (ch) opt.onSave(v); };
    document.body.append(m); m.style.left = Math.max(4, Math.min(x, innerWidth - m.offsetWidth - 4)) + 'px'; m.style.top = Math.max(4, Math.min(y, innerHeight - m.offsetHeight - 4)) + 'px';
    ctxOpen = m; const fi = fields.find(f => f[0] === opt.focus); if (fi) { fi[1].focus(); fi[1].select(); } else { const f = m.querySelector('button:not(:disabled)'); if (f) f.focus(); }
    m.addEventListener('keydown', e => { const bs = [...m.querySelectorAll('button:not(:disabled)')], i = bs.indexOf(document.activeElement); if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); const j = (i + (e.key === 'ArrowDown' ? 1 : bs.length - 1)) % bs.length; bs[j].focus(); } });
  }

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
  const AN = {mode: 'edit', files: [], nodes: new Map(), cur: 0, sel: new Set(), anchor: 0, job: 0, busy: false, collapsed: new Set(), pos: {z: 0, t: 0, m: 0}, v: {s: 1, cx: 0, cy: 0}, rect: null, rectOn: false, lc: 0, lfit: false};
  try { AN.mode = localStorage.getItem('ana.mode') === 'ana' ? 'ana' : 'edit'; AN.lfit = localStorage.getItem('ana.lfit') === '1'; } catch (e) {}
  let atab = 'proc';   // 지금 탭 (처리·정량·분석·내보내기)
  const node = id => AN.nodes.get(id);
  const curN = () => node(AN.cur);
  const OPN = {crop: '자르기', rot90: '90° 회전', rotate: '각도 회전', flip: '뒤집기', resample: '크기 바꾸기', bin: 'Binning', chans: '채널 고르기', split: '채널 나누기', merge: '채널 합치기', calc: '계산기', convert: '형식 바꾸기', unmix: '염료 분리', zproj: 'Z 투영', edof: 'EDOF', gauss: 'Gaussian', median: 'Median', mean: 'Mean', min: 'Minimum', max: 'Maximum', variance: 'Variance', unsharp: 'Unsharp mask', sobel: 'Sobel', log: 'LoG', morph: '형태학 연산', rollball: 'Rolling ball', decon: 'Deconvolution', clear: 'Clearing', bleach: 'Bleach correction', drift: 'Drift correction', stitch: '타일 합치기', open: '열기'};

  /* ---------- 화면 만들기 ---------- */
  const H = $('header'), h1 = H.querySelector('h1');
  const seg = el('div', 'seg modeSeg'); seg.id = 'modeSeg'; seg.setAttribute('role', 'group');
  seg.innerHTML = '<button data-m="ana" data-tip="LAS X 대신: .lif 등 형광 사진 처리·분석·데이터 저장">분석</button><button data-m="edit" data-tip="스케일바·글씨·레이아웃 그림 편집">그림 편집</button>';
  h1.after(seg);
  const sec = el('section', 'ana hide'); sec.id = 'ana';
  sec.innerHTML = `
  <div class="alst">
    <h2 data-tip="목록에서 오른쪽 클릭: 메모·이름 바꾸기 · 같은 형광끼리 min·max 맞추기 · 사본 지우기">데이터 <small id="aCount"></small><span style="flex:1"></span><button id="aOpen" data-tip="파일 열기: .lif · OME-TIFF · TIFF · PNG · JPEG (여러 개 가능)">열기</button></h2>
    <div class="atree" id="aTree" tabindex="0" role="tree" aria-label="데이터 목록"></div>
    <div class="ainfo" id="aInfo"></div>
  </div>
  <div class="apnl">
    <div class="adisp" id="aDisp"></div>
    <div class="tabs atabs" role="tablist">
      <button role="tab" data-at="proc">처리</button><button role="tab" data-at="quant">정량</button><button role="tab" data-at="anal">분석</button><button role="tab" data-at="exp">내보내기</button>
    </div>
    <div class="tabbody">
      <div class="aprog hide" id="aProg"><div class="bar"><i id="aBar"></i></div><span id="aPct"></span><button id="aCancel">취소</button></div>
      <div class="abasis hide" id="aBasisRow"><label data-tip="정량·분석을 어떤 값으로 계산할지 정함">계산 기준</label></div>
      <div class="apane" data-ap="proc">
        <div id="aOpBox"></div>
        <div class="aform" id="aForm"></div>
        <div class="arun"><button class="go" id="aRun" data-noi18n></button></div>
        <p class="note">원본은 그대로 두고 처리 결과를 목록에 사본으로 추가함. 처리 단계는 사본마다 기록됨.</p>
      </div>
      <div class="apane" data-ap="quant" id="aQuant"></div>
      <div class="apane" data-ap="anal" id="aAnal"></div>
      <div class="apane" data-ap="exp">
        <div class="exbox"><h4>그림으로 내보내기</h4>
          <p class="note">그림에 넣을 채널을 고르고 ‘등록’을 누름. 등록한 줄마다 그림 한 장이 됨 (색·밝기는 지금 보이는 그대로, 크기는 원본).</p>
          <div class="expick" id="aExpCh" role="group" aria-label="그림에 넣을 채널"></div>
          <div class="btns"><button id="aExpAdd">등록</button></div>
          <div class="explist" id="aExpList"></div>
          <div class="exmark" id="aExpMark"><label class="chk" id="aSendRoiL" data-tip="사진의 ROI 윤곽을 ROI 색으로 그림에 넣음"><input type="checkbox" id="aSendRoi"> ROI 윤곽 넣기</label><label class="chk" id="aSendObjL" data-tip="분석 탭에서 찾은 객체 윤곽을 그림에 넣음 (분류가 있으면 분류 색)"><input type="checkbox" id="aSendObj"> 분석 객체 윤곽 넣기</label></div>
          <div class="exfmt"><label>사진 유형</label><div class="seg" id="aExpFmt" role="group" aria-label="사진 유형"><button data-f="tiff" data-tip="화소 크기를 함께 기록. 논문 그림·다시 편집할 때 알맞음">TIFF</button><button data-f="png" data-tip="화질 손실 없이 작은 파일">PNG</button><button data-f="jpeg" data-tip="가장 작은 파일 (화질이 조금 줄어듦)">JPEG</button></div></div>
          <p class="note" id="aExpSum" data-noi18n></p>
          <div class="btns"><button id="aExpSave">이미지 저장</button><button id="aExpZip" data-tip="그림을 모두 ZIP 파일 하나로 묶어 저장">ZIP으로 저장</button></div>
          <div class="btns"><button class="go" id="aExpSend" data-tip="그림을 만들어 바로 그림 편집을 시작함 (스케일바에 쓸 화소 크기와 그룹도 함께 넘어감)">그림 편집으로 보내기</button></div></div>
        <div class="exbox"><h4>데이터 저장</h4><p class="note">화소 값 그대로 OME-TIFF로 저장 (Fiji 등에서 다시 계산할 때). 여기서 이어서 작업하려면 위쪽 ‘작업 저장’이면 됨.</p><div class="btns"><button id="aSave" data-noi18n></button></div></div>
      </div>
    </div>
  </div>
  <div class="astage">
    <div class="tools">
      <button class="tg" id="aFit" data-tip="화면 맞춤 (더블클릭)">맞춤</button><button class="tg" id="a11" data-tip="원본 화소 1:1">1:1</button><button class="tg ib" id="aUndo" aria-label="뒤로" data-tip="뒤로 (Ctrl+Z)" disabled><svg viewBox="0 0 24 24"><path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/></svg></button><button class="tg ib" id="aRedo" aria-label="앞으로" data-tip="앞으로 (Ctrl+Shift+Z 또는 Ctrl+Y)" disabled><svg viewBox="0 0 24 24"><path d="m15 14 5-5-5-5"/><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13"/></svg></button><div class="seg vseg" id="aViewSeg" role="group" aria-label="보기"><button data-v="merge" data-tip="채널을 합쳐 한 칸에">합쳐 보기</button><button data-v="split" data-tip="보이는 채널마다 칸을 나눠 나란히 봄 (확대·이동은 함께). 칸을 누르면 그 채널의 min·max 막대로 바뀜">나눠 보기</button></div><label class="chk hide" id="aSmergeL" data-tip="나눠 보기에 합친 사진 칸도 넣음"><input type="checkbox" id="aSmerge"> 합친 사진도</label>
      <label class="sl hide" id="aZr">Z <input type="range" id="aZ" min="0" max="0" value="0"><b id="aZt"></b></label>
      <label class="sl hide" id="aTr">T <input type="range" id="aT" min="0" max="0" value="0"><b id="aTt"></b></label>
      <label class="sl hide" id="aMr">타일 <input type="range" id="aM" min="0" max="0" value="0"><b id="aMt"></b></label>
      <span style="flex:1"></span>
      <button class="tg" id="aSat" aria-pressed="false" data-tip="포화된 화소(최댓값)를 빨간색으로 표시">포화 표시</button>
      <span id="aZoom" style="color:var(--stink2);font-size:13px;min-width:50px;text-align:right"></span>
    </div>
    <div class="aview">
      <div class="alut hide" id="aLut">
        <input type="number" class="lv" id="aLhi" step="any" aria-label="최대" data-tip="최대: 이 값 이상은 가장 밝게">
        <div class="lbar"><canvas id="aLcv" aria-label="밝기 범위 막대" data-tip="위쪽 손잡이 = 최대, 아래쪽 손잡이 = 최소. 두 손잡이 사이를 끌면 범위를 함께 옮김"></canvas></div>
        <input type="number" class="lv" id="aLlo" step="any" aria-label="최소" data-tip="최소: 이 값 이하는 검게">
        <div class="lg"><span>γ</span><input type="number" id="aLg" step="0.05" min="0.1" max="5" aria-label="Gamma" data-tip="Gamma: 1이면 그대로, 1보다 작으면 어두운 부분이 밝아짐"></div>
        <div class="lb"><button id="aLauto" data-tip="이 채널 자동 범위 (0.1–99.9%)">자동</button><button id="aLfit" aria-pressed="false" aria-label="막대 범위" data-tip="막대를 이 사진 값의 범위에 맞춰 늘림 (끄면 화소 형식의 전체 범위)">⤢</button></div>
      </div>
      <div class="wrap" id="aWrap"><canvas id="aView"></canvas><div class="aempty" id="aEmpty">.lif · OME-TIFF · TIFF 파일을 끌어다 놓거나 “열기”를 누름<br><small>Leica THUNDER 파일의 채널·배율·타일 위치를 그대로 읽음</small></div></div>
    </div>
    <div class="adock hide" id="aDock"></div><div class="adock hide" id="aDock2"></div>
    <div class="status"><span>위치 <b id="aPos">-</b></span><span>값 <b id="aVal" data-noi18n>-</b></span><span id="aRoiInfo" data-noi18n></span><span id="aMsg"></span></div>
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
    if (m === 'ana') { requestAnimationFrame(() => { sizeCanvas(); draw(); drawLut(); }); }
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
    const n = {id, meta, parent, file, series: series || '', name: extra.name || meta.name || ('#' + id), disp: defaultDisp(meta, from), group: par ? par.group : '', stats: null, op: extra.op || '', rois: [], roiSeq: 0};
    if (extra.disp) n.disp = extra.disp;
    AN.nodes.set(id, n); return n;
  }
  // 채널마다 통계(히스토그램·포화 화소). 범위는 아직 손대지 않은 채널(auto)만, force면 모든 채널을 자동으로
  async function autoContrast(n, only, force) {
    const d = n.meta.dims, st = n.stats || (n.stats = []);
    for (let c = 0; c < d.c; c++) {
      if (only != null && c !== only) continue;
      try {
        const s = await aj('stats', {id: n.id, c, m: AN.pos.m, t: Math.min(AN.pos.t, d.t - 1), z: Math.min(AN.pos.z, d.z - 1), stack: true, bins: 256});
        st[c] = s; const ch = n.disp.ch[c];
        if (s && s.n && (force || ch.auto)) { ch.lo = s.p001; ch.hi = s.p999 > s.p001 ? s.p999 : s.max > s.min ? s.max : s.min + 1; if (n.meta.dtype !== 'f32') { ch.lo = Math.round(ch.lo); ch.hi = Math.max(ch.lo + 1, Math.round(ch.hi)); } ch.auto = false; }   // 정수 사진은 화면에 보이는 숫자(정수)와 같게
      } catch (e) {}
    }
  }
  /* ---------- 함께 고른 사진: 표시 설정은 같은 형광 채널끼리 똑같이, 단추에는 장 수를 보임 ---------- */
  const cntTxt = k => { k = k ?? AN.sel.size; return k > 1 ? ' (' + tr('{n}장').replace('{n}', k) + ')' : ''; };
  function syncDisp(n, c, f) { if (AN.sel.size < 2 || !AN.sel.has(n.id)) return; const k = chKey(n.disp.ch[c]); for (const id of AN.sel) { const x = id === n.id ? null : node(id); if (x) x.disp.ch.forEach(ch => { if (chKey(ch) === k) f(ch); }); } }
  function syncLv(n, c) { const s = n.disp.ch[c]; syncDisp(n, c, x => { x.lo = s.lo; x.hi = s.hi; x.g = s.g; x.auto = false; }); }
  const ready = async n => { if (n && !n.stats) await autoContrast(n); };   // 아직 열어 보지 않은 사진도 min·max를 정해 둠
  /* ---------- 계산 기준: 화면에 보이는 대로(min·max 적용) 또는 원래 값 ---------- */
  try { AN.basis = localStorage.getItem('ana.basis') === 'raw' ? 'raw' : 'disp'; } catch (e) { AN.basis = 'disp'; }
  const lvArgs = n => AN.basis === 'disp' ? {lv: n.disp.ch.map(c => [c.lo, c.hi])} : {};
  const lvOf = (n, c) => AN.basis === 'disp' ? [n.disp.ch[c].lo, n.disp.ch[c].hi] : null;
  const lvTxt = v => v ? 'min ' + nf(v[0], 5) + ' · max ' + nf(v[1], 5) : tr('원래 값');
  const onLevels = all => { if (S()) S().onLevels(all); };
  const basisSel = mkSel([['disp', '보이는 사진 (min·max 적용)', '화면에 보이는 대로 계산함: min 이하는 0, max 이상은 max. 값 = 원래 값 − min (gamma는 넣지 않음). 처리한 사본을 고르면 그 사본의 값을 씀'], ['raw', '원래 값', 'min·max와 상관없이 사진에 저장된 값 그대로 계산함']], AN.basis, v => { AN.basis = v; try { localStorage.setItem('ana.basis', v); } catch (e) {} onLevels(true); });
  basisSel.setAttribute('aria-label', '계산 기준'); $('#aBasisRow').append(basisSel);
  function setBasis(v) { AN.basis = v === 'raw' ? 'raw' : 'disp'; basisSel.value = AN.basis; }
  const isIntN = n => n && n.meta.dtype !== 'f32';
  const fmtV = (n, v) => isIntN(n) ? String(Math.round(v)) : nv(v);
  const rangeTxt = (n, ch) => fmtV(n, ch.lo) + ' – ' + fmtV(n, ch.hi) + (Math.abs(ch.g - 1) > 1e-6 ? ' · γ ' + nv(ch.g) : '');

  function renderDisp() {
    const box = $('#aDisp'); box.textContent = ''; const n = curN();
    const h = el('h3'); const ht = el('span', '', tr('표시 설정') + cntTxt()); ht.setAttribute('data-noi18n', ''); if (AN.sel.size > 1) tip(ht, '함께 고른 사진의 같은 형광 채널에 똑같이 적용됨'); h.append(ht); const sp = el('span', 'sp'); h.append(sp);
    if (n) {
      const all = el('button', '', '모두 자동'); tip(all, '채널마다 밝기 범위를 자동(0.1–99.9%)으로'); all.onclick = async () => { await autoContrast(n, null, true); n.disp.ch.forEach((ch, c) => syncLv(n, c)); renderDisp(); draw(); onLevels(); commit(); };
      h.append(all);
    }
    box.append(h);
    if (!n) { box.append(el('p', 'note', '사진을 열면 채널마다 색·밝기 범위·gamma를 정할 수 있음 (계산 값은 바뀌지 않음).')); renderLut(); return; }
    if (AN.lc >= n.disp.ch.length) AN.lc = 0;
    n.disp.ch.forEach((ch, c) => {
      const row = el('div', 'achan' + (ch.on ? ' on' : ' off')); row.dataset.c = c; row.tabIndex = 0; row.setAttribute('role', 'button'); row.setAttribute('aria-pressed', ch.on ? 'true' : 'false');
      tip(row, '눌러서 이 채널을 보이거나 숨김 (파란 테두리 = 보임)');
      const l1 = el('div', 'l1');
      const col = el('input'); col.type = 'color'; col.value = hex(ch.col); tip(col, '표시 색'); col.oninput = () => { ch.col = unhex(col.value); syncDisp(n, c, x => { x.col = ch.col.slice(); }); draw(); drawLut(); schedule(); };
      const nm = el('input'); nm.type = 'text'; nm.value = ch.name; nm.setAttribute('data-noi18n', ''); tip(nm, '채널 이름 — 같은 파장의 채널에는 다음 파일에도 이 이름을 씀');
      nm.onchange = () => { ch.name = nm.value.trim() || ch.name; if (ch.wl) { chNames[ch.wl] = ch.name; saveChNames(); } renderInfo(); repaint(); commit(); };
      const ps = el('select'); tip(ps, '들뜸 파장(LED)으로 채널 정하기');
      ps.append(new Option(ch.wl ? ch.wl + ' nm' : '파장…', ''));
      for (const p of CHP) ps.append(new Option(presetLabel(p), p.wl));
      ps.value = ''; ps.onchange = () => { const p = CHP.find(q => q.wl === +ps.value); if (!p) return; ch.wl = p.wl; ch.name = chNames[p.wl] || presetName(p); ch.col = p.col.slice(); renderDisp(); draw(); commit(); };
      l1.append(col, nm, ps); row.append(l1);
      const l2 = el('div', 'l2'); const mb = el('button', 'mmb', 'min·max'); mb.setAttribute('data-noi18n', ''); mb.setAttribute('aria-pressed', c === AN.lc ? 'true' : 'false'); tip(mb, '사진 왼쪽 막대에서 이 채널의 min·max를 조절함'); mb.onclick = () => setLc(c);
      const rt = el('span', 'rng', rangeTxt(n, ch)); rt.setAttribute('data-noi18n', ''); l2.append(mb, rt);
      const s = n.stats && n.stats[c];
      if (s && s.sat > 0 && s.satLevel) { const w = el('span', 'sat', '포화 화소 ' + nf(s.satPct, 2) + '% (≥ ' + Math.round(s.satLevel) + ')'); tip(w, '정량할 때 주의: 정량 탭에서 포화 화소를 뺄 수 있음'); l2.append(w); }
      row.append(l2);
      const flip = () => { const v = !ch.on; ch.on = v; syncDisp(n, c, x => { x.on = v; }); if (v) AN.lc = c; else if (AN.lc === c) { const k = n.disp.ch.findIndex(x => x.on); if (k >= 0) AN.lc = k; } renderDisp(); if (AN.split) fitView(); draw(); commit(); };
      row.addEventListener('click', e => { if (!e.target.closest('input,select,button')) flip(); });
      row.addEventListener('keydown', e => { if (e.target === row && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); flip(); const x = $('#aDisp').querySelector('.achan[data-c="' + c + '"]'); if (x) x.focus(); } });
      box.append(row);
    });
    renderLut();
  }
  function setLc(c) { AN.lc = c; $('#aDisp').querySelectorAll('.achan').forEach(r => { const b = r.querySelector('.mmb'); if (b) b.setAttribute('aria-pressed', +r.dataset.c === c ? 'true' : 'false'); }); renderLut(); if (AN.split) repaint(); }
  function updRange(c) { const n = curN(), r = $('#aDisp').querySelector('.achan[data-c="' + c + '"] .rng'); if (n && r) r.textContent = rangeTxt(n, n.disp.ch[c]); }

  /* ---------- 사진 왼쪽 세로 밝기 막대 (위 = 최대, 아래 = 최소) ---------- */
  const lcv = $('#aLcv'), lgx = lcv.getContext('2d'), LP = 9;
  function lutRange(n, c) {
    const s = n.stats && n.stats[c], ch = n.disp.ch[c]; let lo = 0, hi = 255;
    if (s && s.n) {
      if (AN.lfit) { lo = s.min; hi = s.max > s.min ? s.max : s.min + 1; }
      else { lo = s.hlo; hi = s.hhi; if (n.meta.dtype === 'u16' && !(n.meta.bits < 16)) { let k = 8; while (k < 16 && (2 ** k) - 1 < s.max) k++; hi = Math.min(hi, 2 ** k - 1); } }   // 유효 비트를 모르는 16-bit: 값이 들어 있는 만큼(4095·16383 …)
    }
    else if (!isIntN(n)) { lo = Math.min(ch.lo, 0); hi = Math.max(ch.hi, 1); }
    if (!(hi > lo)) hi = lo + 1;
    return [Math.min(lo, ch.lo), Math.max(hi, ch.hi)];
  }
  function renderLut() {
    const n = curN(), box = $('#aLut'); box.classList.toggle('hide', !n); if (!n) return;
    if (AN.lc >= n.disp.ch.length) AN.lc = 0;
    const ch = n.disp.ch[AN.lc];
    $('#aLhi').value = fmtV(n, ch.hi); $('#aLlo').value = fmtV(n, ch.lo); $('#aLg').value = nv(ch.g);
    $('#aLfit').setAttribute('aria-pressed', AN.lfit ? 'true' : 'false');
    requestAnimationFrame(drawLut);
  }
  function drawLut() {
    const n = curN(); if (!n || AN.mode !== 'ana') return; const c = AN.lc, ch = n.disp.ch[c]; if (!ch) return;
    const dpr = window.devicePixelRatio || 1, W = lcv.clientWidth, Hh = lcv.clientHeight; if (!W || !Hh) return;
    if (lcv.width !== Math.round(W * dpr) || lcv.height !== Math.round(Hh * dpr)) { lcv.width = Math.round(W * dpr); lcv.height = Math.round(Hh * dpr); }
    const g = lgx; g.setTransform(dpr, 0, 0, dpr, 0, 0); g.clearRect(0, 0, W, Hh);
    const [r0, r1] = lutRange(n, c), span = Hh - 2 * LP, y = v => LP + (1 - (v - r0) / (r1 - r0)) * span, val = py => r0 + (1 - (py - LP) / span) * (r1 - r0);
    const sx = 5, sw = 16;
    for (let py = Math.floor(LP); py < Hh - LP; py++) {
      let t = (val(py + 0.5) - ch.lo) / (ch.hi - ch.lo); t = Math.pow(Math.min(1, Math.max(0, t)), ch.g);
      g.fillStyle = 'rgb(' + ch.col.map(x => Math.round(x * t)).join(',') + ')'; g.fillRect(sx, py, sw, 1);
    }
    g.strokeStyle = cssColor('--stbl'); g.lineWidth = 1; g.strokeRect(sx - 0.5, LP - 0.5, sw + 1, span + 1);
    const s = n.stats && n.stats[c];
    if (s && s.hist && s.hist.length && s.hhi > s.hlo) {
      const mx = Math.max(1, ...s.hist.map(v => Math.log1p(v))), hx = sx + sw + 3, hw = W - hx - 2;
      g.fillStyle = cssColor('--stmute'); g.globalAlpha = 0.55;
      s.hist.forEach((v, i) => { if (!v) return; const ya = y(s.hlo + (s.hhi - s.hlo) * i / s.hist.length), yb = y(s.hlo + (s.hhi - s.hlo) * (i + 1) / s.hist.length); g.fillRect(hx, Math.min(ya, yb), Math.max(1, Math.log1p(v) / mx * hw), Math.max(1, Math.abs(ya - yb))); });
      g.globalAlpha = 1;
    }
    for (const v of [ch.hi, ch.lo]) { const yy = y(v); g.beginPath(); g.moveTo(sx - 2, yy); g.lineTo(sx + sw + 2, yy); g.strokeStyle = '#fff'; g.lineWidth = 1.5; g.stroke(); g.beginPath(); g.arc(sx + sw / 2, yy, 6, 0, 2 * Math.PI); g.fillStyle = '#fff'; g.fill(); g.lineWidth = 2; g.strokeStyle = '#111'; g.stroke(); }
  }
  let ld = null;
  const lutGeom = () => { const n = curN(), r = lcv.getBoundingClientRect(), [r0, r1] = lutRange(n, AN.lc), span = r.height - 2 * LP; return {r, y: v => LP + (1 - (v - r0) / (r1 - r0)) * span, val: py => r0 + (1 - (py - LP) / span) * (r1 - r0), r0, r1}; };
  function setLevels(lo, hi) {
    const n = curN(), ch = n.disp.ch[AN.lc], [r0, r1] = lutRange(n, AN.lc), eps = isIntN(n) ? 1 : (r1 - r0) * 1e-4, snap = v => isIntN(n) ? Math.round(v) : +v.toPrecision(5);
    if (lo != null) ch.lo = snap(lo); if (hi != null) ch.hi = snap(hi); if (ch.hi - ch.lo < eps) { if (hi != null && lo == null) ch.hi = ch.lo + eps; else ch.lo = ch.hi - eps; }
    ch.auto = false; syncLv(n, AN.lc); $('#aLhi').value = fmtV(n, ch.hi); $('#aLlo').value = fmtV(n, ch.lo); drawLut(); updRange(AN.lc); draw(); onLevels(); schedule();
  }
  lcv.addEventListener('pointerdown', e => {
    const n = curN(); if (!n) return; const ch = n.disp.ch[AN.lc], G = lutGeom(), py = e.clientY - G.r.top;
    const dh = Math.abs(py - G.y(ch.hi)), dl = Math.abs(py - G.y(ch.lo));
    const mode = dh <= 9 && dh <= dl ? 'hi' : dl <= 9 ? 'lo' : py > G.y(ch.hi) && py < G.y(ch.lo) ? 'both' : dh < dl ? 'hi' : 'lo';
    ld = {mode, py0: py, lo0: ch.lo, hi0: ch.hi, G}; lcv.setPointerCapture(e.pointerId);
    if (mode === 'hi') setLevels(null, Math.max(G.val(py), ch.lo)); else if (mode === 'lo') setLevels(Math.min(G.val(py), ch.hi), null);
  });
  lcv.addEventListener('pointermove', e => {
    if (!ld) return; const G = ld.G, py = e.clientY - G.r.top, v = Math.min(G.r1, Math.max(G.r0, G.val(py))), ch = curN().disp.ch[AN.lc];
    if (ld.mode === 'hi') setLevels(null, Math.max(v, ch.lo)); else if (ld.mode === 'lo') setLevels(Math.min(v, ch.hi), null);
    else { let dv = G.val(py) - G.val(ld.py0); dv = Math.max(G.r0 - ld.lo0, Math.min(G.r1 - ld.hi0, dv)); setLevels(ld.lo0 + dv, ld.hi0 + dv); }
  });
  lcv.addEventListener('pointerup', () => { ld = null; }); lcv.addEventListener('pointercancel', () => { ld = null; });
  $('#aLhi').onchange = () => { const v = +$('#aLhi').value; if (isFinite(v)) setLevels(null, v); };
  $('#aLlo').onchange = () => { const v = +$('#aLlo').value; if (isFinite(v)) setLevels(v, null); };
  $('#aLg').onchange = () => { const n = curN(); if (!n) return; const ch = n.disp.ch[AN.lc]; ch.g = Math.min(5, Math.max(0.1, +$('#aLg').value || 1)); $('#aLg').value = nv(ch.g); syncLv(n, AN.lc); drawLut(); updRange(AN.lc); draw(); commit(); };
  $('#aLauto').onclick = async () => { const n = curN(); if (!n) return; await autoContrast(n, AN.lc, true); syncLv(n, AN.lc); renderDisp(); draw(); onLevels(); commit(); };
  $('#aLfit').onclick = () => { AN.lfit = !AN.lfit; try { localStorage.setItem('ana.lfit', AN.lfit ? '1' : '0'); } catch (e) {} renderLut(); };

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
  function allIds() { const out = [], kids = new Map(); for (const n of AN.nodes.values()) { const k = n.parent || 0; if (!kids.has(k)) kids.set(k, []); kids.get(k).push(n); } const walk = n => { out.push(n.id); for (const c of kids.get(n.id) || []) walk(c); }; for (const f of AN.files) for (const n of (kids.get(0) || []).filter(n => n.file === f.path)) walk(n); return out; }
  function renderTree() {
    const box = $('#aTree'); box.textContent = ''; const {out, kids} = treeOrder();
    $('#aCount').textContent = AN.nodes.size ? AN.nodes.size + '' : '';
    for (const r of out) {
      if (r.file) {
        const f = r.file, d = el('div', 'anode file'); d.dataset.file = f.path; tip(d, f.path);
        const tw = el('span', 'tw', AN.collapsed.has(f.path) ? '▸' : '▾'); tw.onclick = e => { e.stopPropagation(); AN.collapsed.has(f.path) ? AN.collapsed.delete(f.path) : AN.collapsed.add(f.path); renderTree(); };
        const nm = el('span', 'nm', f.name); nm.setAttribute('data-noi18n', ''); if (f.memo) { const mo = el('span', 'memo', f.memo); mo.setAttribute('data-noi18n', ''); nm.append(mo); }
        const x = el('button', 'x', '×'); tip(x, '이 파일 닫기 (사본 포함)'); x.setAttribute('aria-label', '이 파일 닫기'); x.onclick = e => { e.stopPropagation(); closeFile(f.path); };
        d.append(tw, nm, x); box.append(d); continue;
      }
      const n = r.n, d = el('div', 'anode'); d.dataset.id = n.id; d.style.paddingLeft = (6 + (r.dep - 1) * 16) + 'px';
      d.setAttribute('role', 'treeitem'); d.setAttribute('aria-selected', AN.sel.has(n.id) ? 'true' : 'false'); if (n.id === AN.cur) d.setAttribute('aria-current', 'true');
      const has = (kids.get(n.id) || []).length;
      const tw = el('span', 'tw', has ? (AN.collapsed.has(n.id) ? '▸' : '▾') : ''); if (has) tw.onclick = e => { e.stopPropagation(); AN.collapsed.has(n.id) ? AN.collapsed.delete(n.id) : AN.collapsed.add(n.id); renderTree(); };
      const body = el('span', 'nm'); const t1 = el('span', '', n.name); t1.setAttribute('data-noi18n', ''); body.append(t1, el('span', 'sub', subOf(n.meta)));
      if (n.memo) { const mo = el('span', 'memo', n.memo); mo.setAttribute('data-noi18n', ''); body.append(mo); }
      if (n.rois && n.rois.length) { const rc = el('span', 'rchips'); n.rois.slice(0, 16).forEach((r, k) => { const c = el('span', 'rchip', r.name); c.dataset.k = k; c.setAttribute('data-noi18n', ''); tip(c, '누르면 이 ROI를 고름 · 오른쪽 클릭: 이름 바꾸기·지우기'); rc.append(c); }); if (n.rois.length > 16) rc.append(el('span', 'rmore', '+' + (n.rois.length - 16))); body.append(rc); }
      d.append(tw, body);
      if (n.group) { const g = el('span', 'gtag'); g.setAttribute('data-noi18n', ''); grpMark(d, g, n.group); d.append(g); }
      if (n.parent) { const x = el('button', 'x', '×'); tip(x, '이 사본 지우기 (아래 사본 포함)'); x.setAttribute('aria-label', '이 사본 지우기'); x.onclick = e => { e.stopPropagation(); removeNode(n.id); }; d.append(x); }
      d.ondblclick = e => { if (e.target.closest('.x,.tw,.rchip')) return; const r = d.getBoundingClientRect(); openMemo({n}, r.left + 20, r.bottom, true); };
      box.append(d);
    }
    if (!AN.nodes.size) box.append(el('p', 'note', '아직 연 데이터가 없음'));
  }
  /* 메모·이름 (그림 편집의 사진 정보 창과 같은 모양) */
  const MB = el('div', 'memobox hide'); MB.id = 'aMemoBox'; MB.setAttribute('role', 'dialog'); MB.setAttribute('aria-label', '사진 이름·메모');
  MB.innerHTML = '<h3 id="aMemoTitle">사진 정보</h3><label class="mlab" for="aMemoName">이름</label><input type="text" id="aMemoName" aria-label="이름"><label class="mlab" for="aMemoTa">메모</label><textarea id="aMemoTa" placeholder="간단한 메모 (예: 샘플 조건, 대표 사진 후보)" aria-label="메모 내용"></textarea><div class="btns"><button class="pri" id="aMemoOk">저장</button><button id="aMemoDel">메모 지우기</button><span class="sp"></span><button id="aMemoNo">취소</button></div><p>Enter: 저장 · Shift+Enter: 줄바꿈 · Esc: 취소</p>';
  document.body.append(MB);
  let memoT = null;
  function openMemo(tg, x, y, focusName) {
    memoT = tg; const o = tg.n || tg.f; $('#aMemoTitle').textContent = tr(tg.f ? '파일 정보' : '사진 정보'); $('#aMemoName').value = o.name; $('#aMemoTa').value = o.memo || '';
    MB.classList.remove('hide'); const w = MB.offsetWidth, h = MB.offsetHeight;
    MB.style.left = Math.min(Math.max(8, x), window.innerWidth - w - 8) + 'px'; MB.style.top = Math.min(Math.max(8, y), window.innerHeight - h - 8) + 'px';
    const f = focusName ? $('#aMemoName') : $('#aMemoTa'); f.focus(); if (focusName) f.select();
  }
  function closeMemo(save, clear) {
    const tg = memoT; if (!tg) return; memoT = null; MB.classList.add('hide'); if (!save) return;
    const o = tg.n || tg.f, nm = $('#aMemoName').value.trim() || o.name, mm = clear ? '' : $('#aMemoTa').value.replace(/\s+$/, '');
    if (nm === o.name && mm === (o.memo || '')) return;
    o.name = nm; o.memo = mm; renderTree(); renderInfo(); commit();
  }
  $('#aMemoOk').onclick = () => closeMemo(true); $('#aMemoDel').onclick = () => closeMemo(true, true); $('#aMemoNo').onclick = () => closeMemo(false);
  for (const id of ['#aMemoName', '#aMemoTa']) $(id).addEventListener('keydown', e => { e.stopPropagation(); if (e.key === 'Escape') { e.preventDefault(); closeMemo(false); } else if (e.key === 'Enter' && !e.isComposing && (id === '#aMemoName' || !e.shiftKey)) { e.preventDefault(); closeMemo(true); } });
  document.addEventListener('pointerdown', e => { if (memoT && !e.target.closest('#aMemoBox')) closeMemo(true); }, true);
  function saveNameMemo(o, v) { const nm = (v.name ?? o.name) || o.name, mm = v.memo ?? (o.memo || ''); if (nm === o.name && mm === (o.memo || '')) return; o.name = nm; o.memo = mm; renderTree(); renderInfo(); commit(); }
  function renameNode(n) { const r = ($('#aTree').querySelector('.anode[data-id="' + n.id + '"]') || $('#aTree')).getBoundingClientRect(); openMemo({n}, r.left + 20, r.bottom, true); }
  $('#aTree').addEventListener('click', e => {
    const d = e.target.closest('.anode[data-id]'); if (!d) return;
    const chip = e.target.closest('.rchip'); if (chip) { const id = +d.dataset.id; (async () => { if (AN.cur !== id) { AN.sel = new Set([id]); AN.anchor = id; await select(id); } if (Q()) Q().pickRoi(+chip.dataset.k); })(); return; } const id = +d.dataset.id, ord = treeOrder().out.filter(r => r.n).map(r => r.n.id);
    if (e.shiftKey && AN.anchor) { const a = ord.indexOf(AN.anchor), b = ord.indexOf(id); if (!(e.ctrlKey || e.metaKey)) AN.sel.clear(); for (let k = Math.min(a, b); k <= Math.max(a, b); k++) if (k >= 0) AN.sel.add(ord[k]); select(id, false, true); return; }
    if (e.ctrlKey || e.metaKey) {   // 고른 사진을 다시 누르면 고르기에서 빼고, 보고 있던 사진이면 남은 사진으로 옮김
      AN.anchor = id; if (AN.sel.has(id) && AN.sel.size > 1) { AN.sel.delete(id); select(AN.cur === id ? selIds().pop() : AN.cur, false, true); return; }
      AN.sel.add(id); select(id, false, true); return;
    }
    AN.sel = new Set([id]); AN.anchor = id; select(id);
  });
  $('#aTree').addEventListener('keydown', e => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Delete' && e.key !== 'Backspace') return;
    e.preventDefault(); const ord = treeOrder().out.filter(r => r.n).map(r => r.n.id); const i = ord.indexOf(AN.cur);
    if (e.key === 'Delete' || e.key === 'Backspace') { const n = curN(); if (n && n.parent) removeNode(n.id); return; }
    const j = Math.max(0, Math.min(ord.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1))); if (ord[j]) { AN.sel = new Set([ord[j]]); AN.anchor = ord[j]; select(ord[j]); }
  });
  // 오른쪽 클릭: 같은 형광(파장)끼리 표시 설정 맞추기 · 이름 · 지우기
  $('#aTree').addEventListener('contextmenu', async e => {
    e.preventDefault(); const fd = e.target.closest('.anode.file');
    if (fd) { const f = AN.files.find(x => x.path === fd.dataset.file); return ctxMenu(e.clientX, e.clientY, [{field: 'name', label: '이름', value: f.name}, '-', {label: '파일 닫기', tip: '이 파일과 사본을 목록에서 닫음 (뒤로로 되돌릴 수 있음)', on: () => closeFile(fd.dataset.file)}, '-', {field: 'memo', label: '메모', value: f.memo || '', ph: '간단한 메모 (예: 샘플 조건, 대표 사진 후보)'}], {focus: 'name', onSave: v => saveNameMemo(f, v)}); }
    const d = e.target.closest('.anode[data-id]'); if (!d) return; const id = +d.dataset.id;
    const chip = e.target.closest('.rchip');
    if (chip) { if (AN.cur !== id) { AN.sel = new Set([id]); AN.anchor = id; await select(id); } const k = +chip.dataset.k; if (Q()) Q().pickRoi(k); return ctxMenu(e.clientX, e.clientY, [{label: '이름 바꾸기', on: () => Q() && Q().renameRoiAt(k)}, {label: '이 ROI 지우기', on: () => Q() && Q().delRoiAt(k)}]); }
    if (!AN.sel.has(id)) { AN.sel = new Set([id]); AN.anchor = id; }
    if (AN.cur !== id) await select(id, false, true); else renderTree();
    const n = node(id), others = selIds().filter(i => i !== id);
    ctxMenu(e.clientX, e.clientY, [
      {field: 'name', label: '이름', value: n.name},
      '-',
      {label: '모든 사진에 같은 min·max 적용', tip: '이 사진의 min·max·gamma를 목록의 모든 사진에 맞춤 (같은 형광 채널끼리 — 들뜸 파장이 같은 채널, 파장을 모르면 이름이 같은 채널)', on: () => applyDisp(n, allIds())},
      others.length && {label: '고른 사진에만 같은 min·max 적용', tip: '목록에서 함께 고른 사진에만 맞춤 (같은 형광 채널끼리)', on: () => applyDisp(n, others)},
      {label: '색까지 모든 사진에 맞추기', tip: 'min·max·gamma와 함께 채널 색·켜기/끄기도 같은 형광끼리 맞춤', on: () => applyDisp(n, allIds(), true)},
      '-',
      {field: 'memo', label: '메모', value: n.memo || '', ph: '간단한 메모 (예: 샘플 조건, 대표 사진 후보)'},
      n.parent && '-',
      n.parent && {label: '이 사본 지우기', tip: '아래 사본도 함께 지움 (뒤로로 되돌릴 수 있음)', on: () => removeNode(n.id)},
    ], {focus: 'name', onSave: v => saveNameMemo(n, v)});
  });
  const chKey = ch => ch.wl ? 'wl' + ch.wl : 'nm' + String(ch.name || '').trim().toLowerCase();
  function applyDisp(src, ids, withColor) {
    const map = new Map(); for (const ch of src.disp.ch) if (!map.has(chKey(ch))) map.set(chKey(ch), ch);
    let imgs = 0, chs = 0, miss = 0;
    for (const id of ids) {
      if (id === src.id) continue; const n = node(id); if (!n) continue; let any = false;
      for (const ch of n.disp.ch) { const s = map.get(chKey(ch)); if (!s) { miss++; continue; } ch.lo = s.lo; ch.hi = s.hi; ch.g = s.g; ch.auto = false; if (withColor) { ch.col = s.col.slice(); ch.on = s.on; } chs++; any = true; }
      if (any) imgs++;
    }
    renderDisp(); draw(); onLevels(); commit();
    toast((withColor ? '같은 표시 설정을 적용함' : '같은 min·max를 적용함') + ' (사진: ' + imgs + ', 채널: ' + chs + (miss ? ', 맞는 형광이 없는 채널: ' + miss : '') + ')');
  }
  async function removeNode(id) {
    const {kids} = treeOrder(); const all = [], walk = i => { all.push(i); for (const c of kids.get(i) || []) walk(c.id); }; walk(id);
    for (const i of all) { HI.grave.set(i, AN.nodes.get(i)); AN.nodes.delete(i); AN.sel.delete(i); }
    if (Q()) Q().onRemove(all); if (S()) S().onRemove(all);
    if (!AN.nodes.has(AN.cur)) AN.cur = 0;
    const n0 = [...AN.nodes.values()][0]; renderTree(); if (!curN() && n0) await select(n0.id); else if (!curN()) showEmpty(); else { renderAll(); }
    commit();
  }
  async function closeFile(path) {
    const gone = [...AN.nodes.values()].filter(n => n.file === path).map(n => n.id);
    for (const i of gone) { HI.grave.set(i, AN.nodes.get(i)); AN.nodes.delete(i); AN.sel.delete(i); }
    if (Q()) Q().onRemove(gone); if (S()) S().onRemove(gone);
    AN.files = AN.files.filter(f => f.path !== path);
    const n0 = [...AN.nodes.values()][0]; if (!curN()) { AN.cur = 0; if (n0) await select(n0.id); else showEmpty(); } renderTree(); commit();
  }
  function showEmpty() { AN.cur = 0; AN.sel.clear(); renderTree(); renderDisp(); renderInfo(); renderForm(); expUI(); sliders(); draw(); if (Q()) Q().onSelect(null); if (S()) S().onSelect(null); }

  async function select(id, fit = false, keepSel = false) {
    const n = node(id); if (!n) return; const prev = curN();
    AN.cur = id; if (!keepSel) { if (!AN.sel.has(id)) AN.sel = new Set([id]); }
    const d = n.meta.dims; AN.pos.z = Math.min(AN.pos.z, d.z - 1); AN.pos.t = Math.min(AN.pos.t, d.t - 1); AN.pos.m = Math.min(AN.pos.m, d.m - 1);
    if (!prev || fit || prev.meta.dims.x !== d.x || prev.meta.dims.y !== d.y) fitView(n);
    renderTree(); sliders(); renderInfo(); renderForm(); if (Q()) Q().onSelect(n); if (S()) S().onSelect(n);
    expUI();
    if (!n.stats) { renderDisp(); await autoContrast(n); }
    renderDisp(); draw();
  }
  function renderAll() { renderTree(); sliders(); renderInfo(); renderDisp(); renderForm(); expUI(); draw(); if (Q()) Q().onSelect(curN()); if (S()) S().onSelect(curN()); }

  /* ---------- 정보 · 이력 ---------- */
  function renderInfo() {
    const box = $('#aInfo'); box.textContent = ''; const n = curN(); if (!n) return; const m = n.meta, d = m.dims;
    const kv = el('div', 'kv'); const add = (k, v) => { kv.append(el('span', '', k)); const s = el('span', '', v); s.setAttribute('data-noi18n', ''); kv.append(s); };
    add('크기', tr(d.x + ' × ' + d.y + ' px' + (d.z > 1 ? ' · Z ' + d.z : '') + ' · 채널 ' + d.c + (d.t > 1 ? ' · T ' + d.t : '') + (d.m > 1 ? ' · 타일 ' + d.m : '')));
    add('화소 형식', tr(m.dtype === 'f32' ? '32-bit 실수' : m.dtype === 'u16' ? '16-bit' + (m.bits < 16 ? ' (' + m.bits + '-bit 값)' : '') : '8-bit'));
    add('화소', m.sx > 0 ? nf(m.sx, 4) + ' µm' + (d.z > 1 && m.sz > 0 ? ' · Z ' + nf(m.sz, 4) + ' µm' : '') : tr('모름'));
    if (d.t > 1) add('시간 간격', m.dt > 0 ? nf(m.dt, 4) + ' s' : tr('모름'));
    add('현미경', tr(m.scope === 'widefield' ? '광시야' : m.scope === 'confocal' ? '공초점' : '-') + (m.system ? ' · ' + m.system : ''));
    if (m.objective || m.na) add('대물렌즈', (m.objective || '') + (m.na ? ' · NA ' + m.na : '') + (m.ri ? ' · n ' + m.ri : ''));
    add('채널', n.disp.ch.map((c, i) => c.name + (m.chans[i] && m.chans[i].ex ? ' (Ex ' + Math.round(m.chans[i].ex) + ')' : '')).join(', '));
    if (m.tiles) add('타일 위치', m.tiles.list.length + ' ' + tr('(스테이지 좌표)'));
    box.append(kv);
    // 화소 크기·그룹 고치기
    const r1 = el('div', 'pair'); r1.style.margin = '6px 0';
    const px = el('input'); px.type = 'number'; px.step = 'any'; px.min = '0'; px.placeholder = 'µm/px'; px.value = m.sx > 0 ? nv(m.sx) : ''; tip(px, '화소 크기 (µm) — 파일에 없으면 입력');
    const pz = el('input'); pz.type = 'number'; pz.step = 'any'; pz.min = '0'; pz.placeholder = 'Z µm'; pz.value = m.sz > 0 ? nv(m.sz) : ''; tip(pz, 'Z 간격 (µm)');
    const ok = el('button', '', '화소 크기 바꾸기'); ok.onclick = async () => { try { const nm = await aj('setmeta', {id: n.id, sx: +px.value || 0, sz: +pz.value || 0}); n.meta = nm; renderInfo(); renderForm(); toast('화소 크기를 바꿈 (이 사진의 계산에 씀)'); } catch (e) { toast(errMsg(e)); } };
    r1.append(px); if (d.z > 1) r1.append(pz); r1.append(ok); box.append(r1);
    const r2 = el('div', 'pair'); const gi = el('input'); gi.type = 'text'; gi.placeholder = '그룹명'; gi.value = n.group; gi.setAttribute('list', 'aGroups'); tip(gi, '그룹 이름 — 정량 탭의 그룹 비교에 씀. 목록에서 여러 사진을 함께 고르고 입력하면 한 번에 바뀜');
    gi.onchange = () => { const v = gi.value.trim(); for (const id of AN.sel.size > 1 ? AN.sel : [n.id]) { const x = node(id); if (x) x.group = v; } renderTree(); groupsList(); if (Q()) Q().onGroups(); commit(); };
    r2.append(el('span', '', '그룹'), gi); box.append(r2); groupsList();
    const steps = m.hist.filter(h => h.op !== 'open');
    if (steps.length) { box.append(el('div', '', '처리 단계')); const ol = el('ol', 'hist'); for (const h of steps) { const li = el('li', '', tr(OPN[h.op] || h.op) + ' ' + stepTxt(h)); li.setAttribute('data-noi18n', ''); tip(li, JSON.stringify(h.p)); ol.append(li); } box.append(ol); }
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
  for (const [k, id] of [['z', 'Z'], ['t', 'T'], ['m', 'M']]) $('#a' + id).addEventListener('input', e => { AN.pos[k] = +e.target.value; sliders(); draw(); if (Q()) Q().onPlane(); if (S()) S().onPlane(); });
  function sizeCanvas() { const dpr = window.devicePixelRatio || 1; cv.width = Math.max(1, Math.round(wrapA.clientWidth * dpr)); cv.height = Math.max(1, Math.round(wrapA.clientHeight * dpr)); }
  /* 합쳐 보기 / 나눠 보기: 나눠 보기면 보이는 채널마다 칸 하나 (모든 칸이 같은 곳을 같은 배율로) */
  try { AN.split = localStorage.getItem('ana.split') === '1'; AN.smerge = localStorage.getItem('ana.smerge') === '1'; } catch (e) {}
  const GAP = 4;
  function panels() {   // CSS px 단위 칸 [{x, y, w, h, c}] (c = -1: 합친 사진)
    const n = curN(), W = wrapA.clientWidth || 800, Hh = wrapA.clientHeight || 600;
    if (!n || !AN.split) return [{x: 0, y: 0, w: W, h: Hh, c: -1}];
    const cs = []; n.disp.ch.forEach((ch, c) => { if (ch.on) cs.push(c); }); if (AN.smerge || !cs.length) cs.push(-1);
    const k = cs.length, d = n.meta.dims; let best = null;
    for (let cols = 1; cols <= k; cols++) { const rows = Math.ceil(k / cols), pw = (W - GAP * (cols - 1)) / cols, ph = (Hh - GAP * (rows - 1)) / rows, sc = Math.min(pw / d.x, ph / d.y); if (!best || sc > best.sc * 1.0001) best = {cols, pw, ph, sc}; }
    const pw = Math.max(1, Math.floor(best.pw)), ph = Math.max(1, Math.floor(best.ph));
    return cs.map((c, i) => ({x: (i % best.cols) * (pw + GAP), y: Math.floor(i / best.cols) * (ph + GAP), w: pw, h: ph, c}));
  }
  function fitView(n) { n = n || curN(); if (!n) return; const d = n.meta.dims, P = panels()[0]; AN.v.s = Math.min(P.w / d.x, P.h / d.y) * 0.96; AN.v.cx = d.x / 2; AN.v.cy = d.y / 2; zoomTxt(); }
  const zoomTxt = () => { $('#aZoom').textContent = Math.round(AN.v.s * 100) + '%'; };
  $('#aFit').onclick = () => { fitView(); draw(); };
  $('#a11').onclick = () => { AN.v.s = 1 / (window.devicePixelRatio || 1); zoomTxt(); draw(); };
  $('#aSat').onclick = () => { const n = curN(); if (!n) return; n.disp.sat = !n.disp.sat; $('#aSat').setAttribute('aria-pressed', n.disp.sat ? 'true' : 'false'); draw(); };
  function setSplit(on, save = true) {
    AN.split = !!on; if (save) try { localStorage.setItem('ana.split', AN.split ? '1' : '0'); } catch (e) {}
    $('#aViewSeg').querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', (b.dataset.v === 'split') === AN.split ? 'true' : 'false'));
    $('#aSmergeL').classList.toggle('hide', !AN.split); $('#aSmerge').checked = !!AN.smerge;
    rq.img = null; if (curN()) fitView(); draw();
  }
  $('#aViewSeg').addEventListener('click', e => { const b = e.target.closest('button[data-v]'); if (b) setSplit(b.dataset.v === 'split'); });
  $('#aSmerge').onchange = () => { AN.smerge = $('#aSmerge').checked; try { localStorage.setItem('ana.smerge', AN.smerge ? '1' : '0'); } catch (e) {} rq.img = null; if (curN()) fitView(); draw(); };
  const relayout = () => { if (AN.mode === 'ana') { sizeCanvas(); rq.img = null; draw(); drawLut(); } };
  window.addEventListener('resize', relayout);
  if (window.ResizeObserver) new ResizeObserver(() => { const dpr = window.devicePixelRatio || 1; if (AN.mode === 'ana' && (cv.width !== Math.round(wrapA.clientWidth * dpr) || cv.height !== Math.round(wrapA.clientHeight * dpr))) relayout(); }).observe(wrapA);
  const rq = {busy: false, dirty: false, img: null, v: null, PS: null, ov: null};
  const dispArgs = n => n.disp.ch.map(c => ({on: c.on, c: c.col, lo: c.lo, hi: c.hi, g: c.g}));
  const P0 = () => (rq.PS && rq.PS[0]) || panels()[0];
  function viewRect(P) { P = P || P0(); const s = AN.v.s; return [AN.v.cx - P.w / 2 / s, AN.v.cy - P.h / 2 / s, P.w / s, P.h / s]; }
  // 사진 좌표 → 화면 캔버스 좌표 (기기 화소), 칸 P 기준
  const toCv = P => { P = P || P0(); const dpr = window.devicePixelRatio || 1, [x, y] = viewRect(P), s = AN.v.s * dpr; return {s, x: ix => P.x * dpr + (ix - x) * s, y: iy => P.y * dpr + (iy - y) * s, dpr, P}; };
  // 마지막으로 받은 그림을 지금 보기에 맞춰 그림 (옮기는 중이면 밀거나 늘여서). 칸 배치가 바뀌었으면 false
  function paintBase() {
    const dpr = window.devicePixelRatio || 1; ctx.fillStyle = cssColor('--stage'); ctx.fillRect(0, 0, cv.width, cv.height);
    if (!rq.img || !rq.v || !rq.PS) return false; const PS = panels(); if (PS.length !== rq.PS.length) return false;
    const k = AN.v.s / rq.v.s; ctx.imageSmoothingEnabled = false;
    PS.forEach((P, i) => {
      const O = rq.PS[i]; if (O.w !== P.w || O.h !== P.h || O.c !== P.c) return;
      const ox = rq.v.cx - O.w / 2 / rq.v.s, oy = rq.v.cy - O.h / 2 / rq.v.s, [nx, ny] = viewRect(P);
      const dx = (P.x + (ox - nx) * AN.v.s) * dpr, dy = (P.y + (oy - ny) * AN.v.s) * dpr, dw = O.w * dpr * k, dh = O.h * dpr * k;
      ctx.save(); ctx.beginPath(); ctx.rect(P.x * dpr, P.y * dpr, P.w * dpr, P.h * dpr); ctx.clip();
      ctx.drawImage(rq.img, O.x * dpr, O.y * dpr, O.w * dpr, O.h * dpr, dx, dy, dw, dh);
      const ov = rq.ov; if (ov && ov.cv && (!ov.opaque || P.c === ov.c || (P.c < 0 && !AN.split))) ctx.drawImage(ov.cv, 0, 0, ov.cv.width, ov.cv.height, dx, dy, dw, dh);
      ctx.restore();
    });
    return true;
  }
  function overlayAll() {
    const PS = rq.PS || panels(), dpr = window.devicePixelRatio || 1, n = curN();
    for (const P of PS) {
      ctx.save(); ctx.beginPath(); ctx.rect(P.x * dpr, P.y * dpr, P.w * dpr, P.h * dpr); ctx.clip(); overlay(P);
      if (AN.split && n) {
        const lab = P.c < 0 ? tr('합친 사진') : n.disp.ch[P.c].name, col = P.c < 0 ? '#fff' : hex(n.disp.ch[P.c].col);
        ctx.font = (12 * dpr) + 'px system-ui,sans-serif'; ctx.textBaseline = 'middle'; const tw = ctx.measureText(lab).width;
        ctx.fillStyle = 'rgba(0,0,0,.62)'; ctx.fillRect((P.x + 4) * dpr, (P.y + 4) * dpr, tw + 10 * dpr, 18 * dpr); ctx.fillStyle = col; ctx.fillText(lab, (P.x + 9) * dpr, (P.y + 13) * dpr);
        if (P.c === AN.lc) { ctx.strokeStyle = cssColor('--acc'); ctx.lineWidth = 2 * dpr; ctx.strokeRect((P.x + 1) * dpr, (P.y + 1) * dpr, (P.w - 2) * dpr, (P.h - 2) * dpr); }
      }
      ctx.restore();
    }
  }
  function quick() { if (paintBase()) overlayAll(); }
  function repaint() { if (paintBase()) overlayAll(); else draw(); }
  async function draw() {
    $('#aSat').setAttribute('aria-pressed', curN() && curN().disp.sat ? 'true' : 'false');
    $('#aEmpty').classList.toggle('hide', !!curN());
    if (AN.mode !== 'ana') return;
    if (rq.busy) { rq.dirty = true; quick(); return; }
    const n = curN(), dpr = window.devicePixelRatio || 1; if (cv.width !== Math.round(wrapA.clientWidth * dpr) || cv.height !== Math.round(wrapA.clientHeight * dpr)) sizeCanvas();
    if (!n) { ctx.clearRect(0, 0, cv.width, cv.height); rq.img = null; return; }
    rq.busy = true; const PS = panels(), v = {...AN.v};
    try {
      const args = dispArgs(n), pz = {z: AN.pos.z, t: AN.pos.t, m: AN.pos.m};
      const reqs = PS.map(P => ({P, rect: viewRect(P), ow: Math.max(1, Math.round(P.w * dpr)), oh: Math.max(1, Math.round(P.h * dpr)), ch: P.c < 0 ? args : args.map((x, k) => ({...x, on: k === P.c}))}));
      const [bufs, ov] = await Promise.all([Promise.all(reqs.map(q => ab('render', {id: n.id, ...pz, ch: q.ch, rect: q.rect, ow: q.ow, oh: q.oh, sat: !!n.disp.sat}))), S() && atab === 'anal' ? S().overlay(n, reqs[0].rect, reqs[0].ow, reqs[0].oh).catch(() => null) : null]);
      if (curN() === n) {
        const oc = rq.img && rq.img.width === cv.width && rq.img.height === cv.height ? rq.img : Object.assign(document.createElement('canvas'), {width: cv.width, height: cv.height});
        const g = oc.getContext('2d'); g.fillStyle = cssColor('--stage'); g.fillRect(0, 0, oc.width, oc.height);
        reqs.forEach((q, i) => { if (bufs[i].byteLength === q.ow * q.oh * 4) g.putImageData(new ImageData(new Uint8ClampedArray(bufs[i]), q.ow, q.oh), Math.round(q.P.x * dpr), Math.round(q.P.y * dpr)); });
        rq.img = oc; rq.v = v; rq.PS = PS; rq.ov = ov;
        if (paintBase()) overlayAll();
      }
    } catch (e) { msg(errMsg(e)); }
    rq.busy = false; if (rq.dirty) { rq.dirty = false; draw(); }
  }
  function overlay(P) {   // 자르기 상자 · ROI · 분석 편집 중인 선
    const r = AN.rect, M = toCv(P);
    if (r && (AN.rectOn || curOp() === 'crop') && atab === 'proc') { ctx.save(); ctx.strokeStyle = '#58c3d3'; ctx.lineWidth = 2; ctx.setLineDash([6, 4]); ctx.strokeRect(M.x(r.x), M.y(r.y), r.w * M.s, r.h * M.s); ctx.restore(); }
    if (Q()) Q().overlay(ctx, M);
    if (S() && atab === 'anal') S().vec(ctx, M);
  }
  // 끌어서 옮기기 · 휠 확대 · 자르기 상자 그리기 (정량·분석 탭에서는 ROI·편집 도구가 먼저 받음)
  let drag = null, PH = null;
  function panelAt(e) { const r = wrapA.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top, PS = rq.PS || panels(); let best = PS[0], bd = Infinity; for (const P of PS) { const dd = Math.max(P.x - x, 0, x - P.x - P.w) + Math.max(P.y - y, 0, y - P.y - P.h); if (dd < bd) { bd = dd; best = P; } } return best; }
  const imgPt = (e, P) => { P = P || PH || panelAt(e); const [x, y] = viewRect(P), r = wrapA.getBoundingClientRect(); return [x + (e.clientX - r.left - P.x) / AN.v.s, y + (e.clientY - r.top - P.y) / AN.v.s]; };
  wrapA.addEventListener('pointerdown', e => {
    if (!curN()) return; PH = panelAt(e); const [ix, iy] = imgPt(e);
    if (atab === 'quant' && Q() && Q().down(e, ix, iy)) { wrapA.setPointerCapture(e.pointerId); drag = {q: true}; return; }
    if (atab === 'anal' && S() && S().down(e, ix, iy)) { wrapA.setPointerCapture(e.pointerId); drag = {a: true}; return; }
    if (e.button !== 0 && e.button !== 1) { PH = null; return; }
    if (AN.split && PH.c >= 0 && PH.c !== AN.lc) setLc(PH.c);
    wrapA.setPointerCapture(e.pointerId);
    drag = AN.rectOn && atab === 'proc' && e.button === 0 ? {rect: true, x0: ix, y0: iy} : {sx: e.clientX, sy: e.clientY, cx: AN.v.cx, cy: AN.v.cy};
    wrapA.classList.add(drag.rect ? 'rect' : 'pan');
  });
  wrapA.addEventListener('pointermove', e => {
    const n = curN(); if (!n) return; const [ix, iy] = imgPt(e);
    if (drag && drag.q) { Q().move(e, ix, iy); posVal(ix, iy); return; }
    if (drag && drag.a) { S().move(e, ix, iy); posVal(ix, iy); return; }
    if (!drag && atab === 'quant' && Q() && Q().move(e, ix, iy)) { posVal(ix, iy); return; }
    if (!drag && atab === 'anal' && S() && S().move(e, ix, iy)) { posVal(ix, iy); return; }
    if (drag && drag.rect) { const d = n.meta.dims, x0 = Math.max(0, Math.min(drag.x0, ix)), y0 = Math.max(0, Math.min(drag.y0, iy)), x1 = Math.min(d.x, Math.max(drag.x0, ix)), y1 = Math.min(d.y, Math.max(drag.y0, iy)); AN.rect = {x: Math.round(x0), y: Math.round(y0), w: Math.max(1, Math.round(x1 - x0)), h: Math.max(1, Math.round(y1 - y0))}; repaint(); rectToForm(); return; }
    if (drag) { AN.v.cx = drag.cx - (e.clientX - drag.sx) / AN.v.s; AN.v.cy = drag.cy - (e.clientY - drag.sy) / AN.v.s; quick(); draw(); return; }
    posVal(ix, iy);
  });
  wrapA.addEventListener('pointerup', e => { const [ix, iy] = imgPt(e); if (drag && drag.q) Q().up(e, ix, iy); if (drag && drag.a) S().up(e, ix, iy); drag = null; PH = null; wrapA.classList.remove('pan', 'rect'); if (AN.rectOn && atab === 'proc') wrapA.classList.add('rect'); });
  wrapA.addEventListener('pointercancel', () => { drag = null; PH = null; wrapA.classList.remove('pan', 'rect'); });
  wrapA.addEventListener('dblclick', e => { const [ix, iy] = imgPt(e, panelAt(e)); if (atab === 'quant' && Q() && Q().dbl(e, ix, iy)) return; if (atab === 'anal' && S() && S().dbl(e, ix, iy)) return; if (!AN.rectOn) { fitView(); draw(); } });
  wrapA.addEventListener('contextmenu', e => { const [ix, iy] = imgPt(e, panelAt(e)); if (atab === 'quant' && Q()) { if (Q().ctx(e, ix, iy)) e.preventDefault(); } else if (atab === 'anal' && S()) { if (S().ctx(e, ix, iy)) e.preventDefault(); } });
  wrapA.addEventListener('wheel', e => {
    if (!curN()) return; e.preventDefault(); const P = panelAt(e), [ix, iy] = imgPt(e, P), f = Math.exp(-e.deltaY * 0.0015);
    const ns = Math.min(64, Math.max(0.005, AN.v.s * f)); AN.v.cx = ix - (ix - AN.v.cx) * AN.v.s / ns; AN.v.cy = iy - (iy - AN.v.cy) * AN.v.s / ns; AN.v.s = ns; zoomTxt(); quick(); draw();
  }, {passive: false});
  let vq = 0;
  function posVal(ix, iy) {
    const n = curN(); if (!n) return; const d = n.meta.dims; if (ix < 0 || iy < 0 || ix >= d.x || iy >= d.y) { $('#aPos').textContent = '-'; $('#aVal').textContent = '-'; return; }
    $('#aPos').textContent = Math.floor(ix) + ', ' + Math.floor(iy) + ' px' + (n.meta.sx > 0 ? ' (' + nf(ix * n.meta.sx, 4) + ', ' + nf(iy * n.meta.sy, 4) + ' µm)' : '');
    const k = ++vq; setTimeout(async () => { if (k !== vq) return; try { const v = await aj('values', {id: n.id, x: ix, y: iy, z: AN.pos.z, t: AN.pos.t, m: AN.pos.m}); if (k === vq && v) $('#aVal').textContent = v.map((x, c) => n.disp.ch[c].name + ' ' + nf(x, 5)).join(' · '); } catch (e) {} }, 40);
  }
  wrapA.addEventListener('keydown', e => {
    if (atab === 'quant' && Q() && Q().key(e)) { e.preventDefault(); return; }
    if (atab === 'anal' && S() && S().key(e)) { e.preventDefault(); return; }
    if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { const n = curN(); if (!n) return; AN.pos.z = Math.max(0, Math.min(n.meta.dims.z - 1, AN.pos.z + (e.key === 'ArrowUp' ? 1 : -1))); sliders(); draw(); if (Q()) Q().onPlane(); if (S()) S().onPlane(); e.preventDefault(); }
  });
  wrapA.tabIndex = 0;

  /* ---------- 뒤로 · 앞으로 (ROI · 표시 설정 · 이름·메모·그룹 · 사본 만들기/지우기 · 파일 닫기 · 분석 설정·편집) ----------
     지운 사진은 엔진에서 바로 닫지 않고, 되돌릴 기록이 모두 없어지면 닫음 */
  const HI = {u: [], r: [], last: null, lastIds: [], cur: 0, t: 0, lock: false, grave: new Map()};
  function snapNow() {
    const nodes = [...AN.nodes.values()].map(n => ({id: n.id, name: n.name, memo: n.memo || '', group: n.group || '', disp: n.disp, rois: n.rois || [], roiSeq: n.roiSeq || 0, seg: n.segEdits || null}));
    return JSON.stringify({files: AN.files.map(f => ({path: f.path, name: f.name, kind: f.kind, memo: f.memo || ''})), nodes, seg: S() ? S().snap() : null});
  }
  function histUI() { $('#aUndo').disabled = !HI.u.length; $('#aRedo').disabled = !HI.r.length; }
  function gcGrave() { const keep = new Set(AN.nodes.keys()); for (const e of HI.u.concat(HI.r)) for (const i of e.ids) keep.add(i); for (const [id] of HI.grave) if (!keep.has(id)) { aj('close', {id}).catch(() => {}); HI.grave.delete(id); } }
  function commit() {
    clearTimeout(HI.t); if (HI.lock) return; const st = snapNow();
    if (HI.last === null) { HI.last = st; HI.lastIds = [...AN.nodes.keys()]; HI.cur = AN.cur; histUI(); return; }
    if (st === HI.last) { HI.cur = AN.cur; return; }
    HI.u.push({s: HI.last, ids: HI.lastIds, cur: HI.cur}); if (HI.u.length > 80) HI.u.shift();
    HI.r = []; HI.last = st; HI.lastIds = [...AN.nodes.keys()]; HI.cur = AN.cur; gcGrave(); histUI();
  }
  const schedule = () => { clearTimeout(HI.t); HI.t = setTimeout(commit, 450); };
  async function restoreSnap(e) {
    HI.lock = true; const o = JSON.parse(e.s), want = new Set(o.nodes.map(x => x.id));
    for (const [id, n] of [...AN.nodes]) if (!want.has(id)) { HI.grave.set(id, n); AN.sel.delete(id); }
    const m = new Map();
    for (const x of o.nodes) { const n = AN.nodes.get(x.id) || HI.grave.get(x.id); if (!n) continue; HI.grave.delete(x.id); n.name = x.name; n.memo = x.memo; n.group = x.group; n.disp = JSON.parse(JSON.stringify(x.disp)); n.rois = JSON.parse(JSON.stringify(x.rois)); n.roiSeq = x.roiSeq; n.segEdits = x.seg ? JSON.parse(JSON.stringify(x.seg)) : null; m.set(x.id, n); }
    AN.nodes = m; AN.files = o.files.map(f => ({...f}));
    for (const id of [...AN.sel]) if (!AN.nodes.has(id)) AN.sel.delete(id);
    if (S()) S().restore(o.seg);
    const cur = AN.nodes.has(e.cur) ? e.cur : AN.nodes.has(AN.cur) ? AN.cur : ([...AN.nodes.keys()][0] || 0);
    if (cur) { AN.cur = cur; if (!AN.sel.has(cur)) AN.sel = new Set([cur]); renderAll(); } else showEmpty();
    if (Q()) Q().onRemove([]); HI.lock = false; histUI();
  }
  function undo() { commit(); if (!HI.u.length) return toast('되돌릴 작업 없음'); const e = HI.u.pop(); HI.r.push({s: HI.last, ids: HI.lastIds, cur: AN.cur}); HI.last = e.s; HI.lastIds = e.ids; HI.cur = e.cur; restoreSnap(e); toast('뒤로 (남은 단계 ' + HI.u.length + ')'); }
  function redo() { commit(); if (!HI.r.length) return toast('다시 실행할 작업 없음'); const e = HI.r.pop(); HI.u.push({s: HI.last, ids: HI.lastIds, cur: AN.cur}); HI.last = e.s; HI.lastIds = e.ids; HI.cur = e.cur; restoreSnap(e); toast('앞으로'); }
  function histReset() { HI.u = []; HI.r = []; HI.last = null; for (const [id] of HI.grave) aj('close', {id}).catch(() => {}); HI.grave.clear(); commit(); }
  $('#aUndo').onclick = undo; $('#aRedo').onclick = redo;
  function msg(t) { $('#aMsg').textContent = t || ''; }

  /* ---------- 처리 목록과 입력 칸 ---------- */
  // 처리 이름은 알맞은 우리말이 있으면 우리말, 없거나 영어가 더 알맞으면 영어. 설명은 마우스를 올리면 보임
  const GROUPS = [
    ['복원', ['decon', 'clear', 'rollball']],
    ['투영 · 초점', ['zproj', 'edof']],
    ['맞추기', ['stitch', 'drift', 'bleach']],
    ['채널', ['chans', 'split', 'merge', 'unmix']],
    ['크기 · 방향', ['crop', 'rot90', 'rotate', 'flip', 'resample', 'bin']],
    ['Filter', ['gauss', 'median', 'mean', 'min', 'max', 'variance', 'unsharp', 'sobel', 'log']],
    ['형태학', ['morph']],
    ['계산', ['calc', 'convert']],
  ];
  const SINGLE = new Set(['crop', 'rot90', 'rotate', 'flip', 'resample', 'bin', 'chans', 'split', 'convert', 'unmix', 'zproj', 'edof', 'gauss', 'median', 'mean', 'min', 'max', 'variance', 'unsharp', 'sobel', 'log', 'morph', 'rollball', 'decon', 'clear', 'bleach', 'drift']);
  const stageTiles = n => n.meta.dims.m > 1 && n.meta.tiles && n.meta.tiles.list.length === n.meta.dims.m && AN.sel.size <= 1;
  const RANK = [{k: 'r', t: 'num', lab: '반지름 (px)', def: 2, min: 0.5, step: 0.5}, {k: 'shape', t: 'sel', lab: '모양', def: 'disk', opts: [['disk', '원', 'ImageJ와 같은 원 모양 kernel'], ['square', '네모', '네모 kernel']]}];
  const INTERP = [['bilinear', 'Bilinear', '이중선형 보간'], ['bicubic', 'Bicubic', '삼차 보간 (Keys)'], ['nearest', 'Nearest', '가장 가까운 화소 (값을 새로 만들지 않음)']];
  const OUTF = [['f32', '32-bit 실수', '권장: 계산 값이 잘리거나 반올림되지 않음'], ['same', '원본 형식', '원본과 같은 형식 (값이 잘리거나 반올림될 수 있음)']];
  const AXIS = [['t', '시간', '시간(T) 순서를 따라'], ['z', 'Z', 'Z 순서를 따라']];
  const chanOpts = (n, sum = '모든 채널 합') => [['', sum], ...n.disp.ch.map((c, i) => [String(i), (i + 1) + '. ' + c.name])];
  // 처리마다 입력 칸 정의 (def가 함수면 지금 사진 n을 받아 기본값). tip = 마우스를 올리면 보이는 설명
  const DEF = {
    decon: {desc: 'Richardson–Lucy 복원. 대물렌즈 NA·방출 파장·화소 크기로 이론 PSF를 만들고, Z가 있으면 3D로 계산함. 초점 밖 흐림이 많으면 Clearing을 먼저 하면 좋음.', f: [
      {k: 'iters', t: 'num', lab: '반복 횟수', def: 20, min: 1, max: 300, step: 1, tip: '많을수록 선명해지지만 잡음도 커짐 (보통 10–40)'},
      {k: 'scope', t: 'sel', lab: '현미경', def: n => n.meta.scope === 'confocal' ? 'confocal' : 'widefield', opts: [['widefield', '광시야 (THUNDER)', '광시야 PSF'], ['confocal', '공초점', '공초점 PSF (들뜸 PSF × 방출 PSF)']]},
      {k: 'na', t: 'num', lab: '대물 NA', def: 1.3, min: 0.05, max: 1.7, step: 0.01, show: n => !(n.meta.na > 0), tip: '파일에 대물렌즈 NA가 없어서 입력이 필요함'},
      {k: 'ri', t: 'num', lab: '담금액 굴절률', def: 1.518, min: 1, max: 2, step: 0.001, show: n => !(n.meta.na > 0), tip: '기름 1.518 · 글리세롤 1.47 · 물 1.333 · 공기 1.0'},
      {k: 'em', t: 'perch', lab: '방출 파장 (nm)', def: (n, c) => { const m = n.meta.chans[c], ch = n.disp.ch[c], p = CHP.find(q => q.wl === ch.wl); return Math.round(m.em > 300 ? m.em : p ? p.em : 520); }, tip: '채널마다 방출 파장 — 파일 정보, 없으면 채널 표의 값'},
      {k: 'dims', t: 'sel', lab: '계산 방식', def: 'auto', opts: [['auto', '3D', 'Z 전체를 한 번에 계산'], ['2d', '2D', '면마다 따로 계산']], show: n => n.meta.dims.z > 1},
      {k: 'out', t: 'sel', lab: '결과 형식', def: 'f32', opts: OUTF},
      {t: 'note', text: n => n.meta.sx > 0 ? '' : '화소 크기를 몰라 계산할 수 없음 — 왼쪽 정보에서 입력'}]},
    clear: {desc: '초점 밖에서 퍼진 흐림(넓게 변하는 배경)을 빼서 초점 맞은 구조만 남김. THUNDER의 Computational Clearing과 같은 목적.', f: [
      {k: 'scale', t: 'num', lab: '구조 크기', def: 1.0, min: 0.05, step: 0.05, unit: n => n.meta.sx > 0 ? 'µm' : 'px', tip: '남길 구조의 지름보다 조금 크게'},
      {k: 'strength', t: 'num', lab: '빼는 정도 (%)', def: 100, min: 0, max: 100, step: 5},
      {k: 'bg', t: 'chk', lab: '뺄 배경만 결과로 보기', def: false},
      {t: 'note', text: n => n.meta.sx > 0 ? '' : '화소 크기를 몰라 px 단위로 씀.'}]},
    rollball: {desc: 'ImageJ Subtract Background(rolling ball)와 같은 방식으로 고르지 않은 배경을 뺌.', f: [
      {k: 'r', t: 'num', lab: '공 반지름 (px)', def: 50, min: 1, step: 1, tip: '배경이 아닌 가장 큰 구조의 반지름보다 크게'}, {k: 'light', t: 'chk', lab: '밝은 배경', def: false}, {k: 'smooth', t: 'chk', lab: '미리 흐리기', def: true, tip: '3×3 평균으로 먼저 흐림 (ImageJ 기본값)'}, {k: 'bg', t: 'chk', lab: '배경만 만들기', def: false}]},
    zproj: {desc: 'Z 방향으로 한 장에 모음. 평균·합은 32-bit 실수로 저장 (ImageJ와 같음).', f: [
      {k: 'mode', t: 'sel', lab: '방식', def: 'max', opts: [['max', '최대', 'Max intensity projection'], ['avg', '평균', 'Average (32-bit)'], ['min', '최소', 'Min intensity'], ['sum', '합', 'Sum slices (32-bit)']]}, {k: 'z', t: 'range', lab: 'Z 범위', dim: 'z'}]},
    edof: {desc: '화소마다 가장 선명한 Z를 골라 초점이 다 맞은 한 장을 만듦 (Extended Depth of Focus). 모든 채널에 같은 깊이를 씀.', f: [
      {k: 'ref', t: 'sel', lab: '기준 채널', def: '', opts: n => chanOpts(n)}, {k: 'win', t: 'num', lab: '선명도 창 반지름 (px)', def: 4, min: 1, max: 50, step: 1}, {k: 'smooth', t: 'num', lab: '깊이 지도 다듬기 (px)', def: 3, min: 0, max: 30, step: 1}, {k: 'depth', t: 'chk', lab: '깊이 지도를 채널로 추가', def: false, tip: '결과가 32-bit로 바뀜'}]},
    stitch: {desc: '스테이지 좌표(또는 행·열·겹침)로 놓은 뒤 겹친 부분의 모양으로 위치를 다시 맞추고 경계를 자연스럽게 섞음. 채널·Z·T는 그대로 유지.', f: [
      {t: 'note', text: n => n.meta.dims.m > 1 ? (n.meta.tiles ? '타일 ' + n.meta.dims.m + '개 · 파일의 스테이지 좌표 사용 (방향은 자동으로 찾음)' : '타일 ' + n.meta.dims.m + '개 · 위치 정보 없음 → 아래 행·열 입력') : '타일 스캔이 아니면 목록에서 타일 사진 여러 장을 Ctrl/⌘으로 함께 고르고 열 수·겹침을 입력'},
      {k: 'cols', t: 'num', lab: '열 수', def: 2, min: 1, step: 1, show: n => !stageTiles(n)},
      {k: 'overlap', t: 'num', lab: '겹침 (%)', def: 10, min: 0, max: 60, step: 0.5, show: n => !stageTiles(n)},
      {k: 'order', t: 'sel', lab: '타일 순서', def: 'row', opts: [['row', '행마다 왼쪽→오른쪽'], ['snake', '행마다 지그재그'], ['col', '열마다 위→아래'], ['snakecol', '열마다 지그재그']], show: n => !stageTiles(n)},
      {k: 'chan', t: 'sel', lab: '맞출 때 쓸 채널', def: '', opts: n => chanOpts(n)},
      {k: 'refine', t: 'chk', lab: '겹친 모양으로 위치 다시 맞추기', def: true},
      {k: 'blend', t: 'sel', lab: '경계', def: 'linear', opts: [['linear', '부드럽게 섞기', '겹친 부분을 거리에 따라 섞음'], ['none', '섞지 않기', '겹친 부분은 가운데에 가까운 타일 값을 씀']]},
      {k: 'equalize', t: 'chk', lab: '타일 밝기 맞추기', def: false}]},
    drift: {desc: '시간(또는 Z)에 따라 옆으로 밀린 것을 위상 상관으로 찾아 되돌림 (2D 이동, 0.05 px 정밀도).', f: [
      {k: 'axis', t: 'sel', lab: '축', def: n => n.meta.dims.t > 1 ? 't' : 'z', opts: AXIS}, {k: 'ref', t: 'sel', lab: '기준', def: 'first', opts: [['first', '첫 장', '모든 장을 첫 장에 맞춤'], ['prev', '앞 장', '바로 앞 장과 비교해 이동을 누적']]},
      {k: 'chan', t: 'sel', lab: '기준 채널', def: '', opts: n => chanOpts(n)}, {k: 'crop', t: 'chk', lab: '모든 장에 공통인 영역만 남기기', def: false}, {k: 'interp', t: 'sel', lab: '보간', def: 'bilinear', opts: INTERP}]},
    bleach: {desc: '시간(또는 Z)에 따라 어두워지는 것(광퇴색)을 보정함.', f: [
      {k: 'mode', t: 'sel', lab: '방식', def: 'exp', opts: [['exp', 'Exponential fit', '지수 곡선을 맞춰 보정'], ['ratio', 'Simple ratio', '장마다 평균이 첫 장과 같아지게'], ['hist', 'Histogram matching', '장마다 Histogram을 첫 장에 맞춤']]}, {k: 'axis', t: 'sel', lab: '축', def: n => n.meta.dims.t > 1 ? 't' : 'z', opts: AXIS}, {k: 'bg', t: 'num', lab: '배경값', def: 0, step: 'any', tip: 'Simple ratio에서 먼저 빼는 값'}]},
    chans: {desc: '남길 채널을 고르고 순서를 바꿈.', f: [{k: 'sel', t: 'order', lab: '채널'}]},
    split: {desc: '채널마다 따로 사본을 만듦.', f: []},
    merge: {desc: '목록에서 Ctrl/⌘으로 함께 고른 사진들의 채널을 하나로 합침. 가로·세로·Z·T 크기가 같아야 함.', f: [{k: 'sel', t: 'mergesel', lab: '합칠 채널'}]},
    unmix: {desc: '채널 사이에 새어 든 신호(겹치는 형광)를 염료별로 나눔. 염료마다 채널별 상대 세기(지문)가 필요함.', f: [{k: 'mix', t: 'mix', lab: '염료 지문'}, {k: 'method', t: 'sel', lab: '풀이', def: 'nnls', opts: [['nnls', 'NNLS', '음수가 없는 최소제곱 (권장)'], ['ls', 'Least squares', '일반 최소제곱 (음수가 나올 수 있음)']]}]},
    crop: {desc: '가로·세로 영역, Z·T·타일 범위, 채널을 골라 잘라 냄.', f: [{k: 'rect', t: 'rect', lab: '영역'}, {k: 'z', t: 'range', lab: 'Z 범위', dim: 'z'}, {k: 't', t: 'range', lab: 'T 범위', dim: 't'}, {k: 'm', t: 'range', lab: '타일 범위', dim: 'm'}, {k: 'chans', t: 'chans', lab: '채널'}]},
    rot90: {desc: '90° 단위로 돌림 (화소 값 그대로).', f: [{k: 'k', t: 'sel', lab: '방향', def: '1', opts: [['1', '시계 방향 90°'], ['2', '180°'], ['3', '반시계 방향 90°']]}]},
    rotate: {desc: '임의 각도로 돌림.', f: [{k: 'deg', t: 'num', lab: '각도 (°)', def: 0, step: 0.1, tip: '시계 방향이 +'}, {k: 'interp', t: 'sel', lab: '보간', def: 'bilinear', opts: INTERP}, {k: 'expand', t: 'chk', lab: '잘리지 않게 크기 넓히기', def: true}]},
    flip: {desc: '좌우·상하 또는 Z 순서를 뒤집음.', f: [{k: 'axis', t: 'sel', lab: '방향', def: 'h', opts: [['h', '좌우'], ['v', '상하'], ['z', 'Z 순서']]}]},
    resample: {desc: '가로·세로(·Z) 크기를 바꾸고 화소 크기를 그에 맞게 고침.', f: [{k: 'fx', t: 'num', lab: '가로·세로 배율', def: 0.5, min: 0.01, max: 16, step: 0.01}, {k: 'fz', t: 'num', lab: 'Z 배율', def: 1, min: 0.01, max: 16, step: 0.01, show: n => n.meta.dims.z > 1}, {k: 'interp', t: 'sel', lab: '보간', def: 'area', opts: [['area', 'Area average', '면적 평균 (줄일 때 권장)'], ...INTERP]}, {t: 'note', text: n => '결과: ' + Math.round(n.meta.dims.x * (+fv('fx') || 1)) + ' × ' + Math.round(n.meta.dims.y * (+fv('fx') || 1)) + ' px' + (n.meta.sx > 0 ? ' · 화소 ' + nf(n.meta.sx / (+fv('fx') || 1), 4) + ' µm' : '')}]},
    bin: {desc: 'n×n 화소를 하나로 묶음 (평균 또는 합).', f: [{k: 'n', t: 'num', lab: '가로·세로 묶음', def: 2, min: 1, max: 64, step: 1}, {k: 'nz', t: 'num', lab: 'Z 묶음', def: 1, min: 1, step: 1, show: n => n.meta.dims.z > 1}, {k: 'mode', t: 'sel', lab: '방식', def: 'mean', opts: [['mean', '평균', '결과는 원본 형식'], ['sum', '합', '결과는 32-bit']]}]},
    gauss: {desc: 'Gaussian 흐림. 가장자리는 가장자리 화소를 반복함.', f: [{k: 'sigma', t: 'num', lab: 'σ (px)', def: 2, min: 0.1, step: 0.1}, {k: 'sigmaZ', t: 'num', lab: 'Z σ (장)', def: 0, min: 0, step: 0.1, show: n => n.meta.dims.z > 1, tip: 'Z 방향 σ (0이면 면마다 따로)'}]},
    median: {desc: 'Median filter: 잡음 점을 없앰.', f: RANK}, mean: {desc: 'Mean filter: 주변 평균.', f: RANK}, min: {desc: 'Minimum filter: 어두운 쪽으로 넓힘.', f: RANK}, max: {desc: 'Maximum filter: 밝은 쪽으로 넓힘.', f: RANK}, variance: {desc: 'Variance filter: 주변 분산 (결과는 32-bit).', f: RANK},
    unsharp: {desc: 'ImageJ Unsharp Mask와 같은 식: (원본 − w × 흐림) / (1 − w).', f: [{k: 'sigma', t: 'num', lab: 'σ (px)', def: 1.5, min: 0.1, step: 0.1}, {k: 'weight', t: 'num', lab: 'Mask 무게', def: 0.6, min: 0.1, max: 0.9, step: 0.05, tip: '식의 w (0.1–0.9)'}]},
    sobel: {desc: 'Sobel 가장자리 세기.', f: [{k: 'out', t: 'sel', lab: '결과 형식', def: 'f32', opts: OUTF}]},
    log: {desc: 'Laplacian of Gaussian: 점·윤곽 강조 (결과는 32-bit).', f: [{k: 'sigma', t: 'num', lab: 'σ (px)', def: 2, min: 0.3, step: 0.1}]},
    morph: {desc: '회색조 형태학 연산 (원 모양 kernel은 ImageJ와 같음).', f: [{k: 'op', t: 'sel', lab: '연산', def: 'open', opts: [['open', 'Open', '작은 밝은 점 제거'], ['close', 'Close', '작은 어두운 틈 메우기'], ['erode', 'Erode', '밝은 부분을 깎음'], ['dilate', 'Dilate', '밝은 부분을 넓힘'], ['tophat', 'Top-hat', '작은 밝은 구조만 남김'], ['blackhat', 'Black-hat', '작은 어두운 구조만 남김']]}, ...RANK]},
    calc: {desc: '두 사진(같은 크기) 또는 사진과 상수를 계산함. 두 번째 사진의 채널·Z가 하나면 모든 채널·Z에 씀.', f: [
      {k: 'op', t: 'sel', lab: '계산', def: 'sub', opts: [['add', '더하기', 'A + B'], ['sub', '빼기', 'A − B'], ['mul', '곱하기', 'A × B'], ['div', '나누기', 'A ÷ B (Ratio)'], ['diff', '차이', '|A − B|'], ['avg', '평균', '(A + B) / 2'], ['min', '작은 값', 'min(A, B)'], ['max', '큰 값', 'max(A, B)'], ['and', 'AND', '비트 AND'], ['or', 'OR', '비트 OR'], ['xor', 'XOR', '비트 XOR'], ['addk', '상수 더하기', 'A + 상수'], ['subk', '상수 빼기', 'A − 상수'], ['mulk', '상수 곱하기', 'A × 상수'], ['divk', '상수 나누기', 'A ÷ 상수'], ['mink', '상수 이하로', '상수보다 크면 상수로'], ['maxk', '상수 이상으로', '상수보다 작으면 상수로'], ['abs', '절댓값', '|A|'], ['sqrt', '제곱근', '√A'], ['sqr', '제곱', 'A²'], ['log', '자연로그', 'ln A'], ['invert', '반전', '최댓값 − A']]},
      {k: 'with', t: 'item', lab: '두 번째 사진 (B)', show: () => /^(add|sub|mul|div|diff|avg|min|max|and|or|xor)$/.test(fv('op'))},
      {k: 'k', t: 'num', lab: '상수', def: 1, step: 'any', show: () => /k$/.test(fv('op'))},
      {k: 'out', t: 'sel', lab: '결과 형식', def: 'auto', opts: [['auto', '자동', '나누기·곱하기·log 등은 32-bit, 나머지는 원본 형식'], ['same', '원본 형식'], ['f32', '32-bit 실수']]}]},
    convert: {desc: '화소 형식(8·16·32-bit)을 바꿈.', f: [{k: 'dtype', t: 'sel', lab: '새 형식', def: 'u16', opts: [['u8', '8-bit'], ['u16', '16-bit'], ['f32', '32-bit 실수']]}, {k: 'scale', t: 'sel', lab: '값', def: 'clip', opts: [['clip', '그대로', '값을 그대로 두고 넘치면 자름'], ['stretch', '범위 늘리기', '전체 최소~최대를 새 형식의 범위로 늘림']]}]},
  };
  const opItems = []; for (const [g, ops] of GROUPS) { opItems.push({hdr: g}); for (const op of ops) opItems.push([op, OPN[op], (DEF[op] || {}).desc]); }
  let op0 = 'decon'; try { op0 = localStorage.getItem('ana.op') || 'decon'; } catch (e) {}
  const opSel = mkSel(opItems, op0, v => { try { localStorage.setItem('ana.op', v); } catch (e) {} AN.rectOn = false; wrapA.classList.remove('rect'); renderForm(); draw(); }, 'aop'); opSel.id = 'aOp'; opSel.setAttribute('aria-label', '처리 고르기');
  $('#aOpBox').append(opSel);
  const curOp = () => opSel.value;
  const form = $('#aForm');
  const fv = k => { const e = form.querySelector('[data-ak="' + k + '"]'); return e ? (e.type === 'checkbox' ? e.checked : e.value) : undefined; };
  let mixState = null;
  function renderForm() {
    const n = curN(), op = curOp(), D = DEF[op] || {f: []}; form.textContent = '';
    $('#aRun').disabled = !n || AN.busy;
    $('#aRun').textContent = tr('처리해서 사본 만들기') + (SINGLE.has(op) ? cntTxt() : '');
    if (!n) return;
    const val = (f, c) => typeof f.def === 'function' ? f.def(n, c) : f.def;
    for (const f of D.f) {
      if (f.show && !f.show(n)) continue;
      if (f.t === 'note') { const t = f.text(n); if (t) form.append(el('p', 'note', t)); continue; }
      const row = el('div', 'row'); const lab = el('label', '', f.lab); tip(lab, f.tip); row.append(lab); let inp = null;
      if (f.t === 'num') { inp = el('input'); inp.type = 'number'; inp.step = f.step ?? 'any'; if (f.min != null) inp.min = f.min; if (f.max != null) inp.max = f.max; inp.value = val(f); tip(inp, f.tip); }
      else if (f.t === 'sel') {
        const opts = typeof f.opts === 'function' ? f.opts(n) : f.opts, v = String(val(f) ?? '');
        if (opts.some(o => o[2])) { inp = mkSel(opts, v); if (f.tip) inp.dataset.ftip = f.tip; }
        else { inp = el('select'); for (const [ov, ol] of opts) inp.append(new Option(ol, ov)); inp.value = v; tip(inp, f.tip); }
        if (f.k === 'ref' || f.k === 'chan') inp.setAttribute('data-noi18n', '');
      }
      else if (f.t === 'chk') { const lb = el('label', 'chk'); const c = el('input'); c.type = 'checkbox'; c.checked = !!val(f); c.dataset.ak = f.k; lb.append(c, el('span', '', f.lab)); tip(lb, f.tip); form.append(lb); c.onchange = () => renderFormSoft(); continue; }
      else if (f.t === 'perch') { inp = el('div', 'perch'); n.disp.ch.forEach((ch, c) => { const l = el('label'); const s = el('span', '', ch.name); s.setAttribute('data-noi18n', ''); const i = el('input'); i.type = 'number'; i.step = '1'; i.value = val(f, c); i.dataset.pc = f.k; i.dataset.c = c; l.append(s, i); inp.append(l); }); row.append(inp); form.append(row); row.style.gridTemplateColumns = '1fr'; continue; }
      else if (f.t === 'range') { const d = n.meta.dims[f.dim]; if (d <= 1) continue; inp = el('div', 'pair'); const a = el('input'), b = el('input'); a.type = b.type = 'number'; a.min = b.min = 1; a.max = b.max = d; a.value = 1; b.value = d; a.dataset.ak = f.k + '0'; b.dataset.ak = f.k + '1'; inp.append(a, el('span', '', '~'), b); row.append(inp); form.append(row); continue; }
      else if (f.t === 'rect') {
        inp = el('div'); const p1 = el('div', 'pair'); for (const k of ['x', 'y', 'w', 'h']) { const i = el('input'); i.type = 'number'; i.min = 0; i.step = 1; i.dataset.ak = 'r' + k; i.placeholder = k; tip(i, {x: '왼쪽 X (px)', y: '위 Y (px)', w: '가로 (px)', h: '세로 (px)'}[k]); i.onchange = formToRect; p1.append(i); }
        const p2 = el('div', 'pair'); p2.style.marginTop = '5px'; const dr = el('button', '', '화면에서 그리기'); dr.setAttribute('aria-pressed', AN.rectOn ? 'true' : 'false'); dr.onclick = () => { AN.rectOn = !AN.rectOn; dr.setAttribute('aria-pressed', AN.rectOn ? 'true' : 'false'); wrapA.classList.toggle('rect', AN.rectOn); repaint(); };
        const full = el('button', '', '전체'); full.onclick = () => { const d = n.meta.dims; AN.rect = {x: 0, y: 0, w: d.x, h: d.y}; rectToForm(); repaint(); };
        p2.append(dr, full); inp.append(p1, p2); row.append(inp); form.append(row); if (!AN.rect) { const d = n.meta.dims; AN.rect = {x: 0, y: 0, w: d.x, h: d.y}; } rectToForm(); continue;
      }
      else if (f.t === 'chans' || f.t === 'order') {
        inp = el('div', 'chl'); const ord = n.disp.ch.map((c, i) => i);
        const draw1 = () => { inp.textContent = ''; ord.forEach((c, j) => { const l = el('label'); const cb = el('input'); cb.type = 'checkbox'; cb.checked = true; cb.dataset.ch = c; const s = el('span', '', (c + 1) + '. ' + n.disp.ch[c].name); s.setAttribute('data-noi18n', ''); l.append(cb, s); if (f.t === 'order') { const up = el('button', '', '↑'), dn = el('button', '', '↓'); tip(up, '위로'); tip(dn, '아래로'); up.onclick = e => { e.preventDefault(); if (j > 0) { [ord[j - 1], ord[j]] = [ord[j], ord[j - 1]]; draw1(); } }; dn.onclick = e => { e.preventDefault(); if (j < ord.length - 1) { [ord[j + 1], ord[j]] = [ord[j], ord[j + 1]]; draw1(); } }; l.append(up, dn); } inp.append(l); }); };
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
    form.querySelectorAll('[data-ak]').forEach(e => { const v = keep[e.dataset.ak]; if (v !== undefined) { if (e.type === 'checkbox') e.checked = v; else if (e.tagName !== 'DIV' || e.classList.contains('dsel')) e.value = v; } });
    form.querySelectorAll('[data-pc]').forEach(e => { const v = pcs[e.dataset.pc + e.dataset.c]; if (v !== undefined) e.value = v; });
  }
  function rectToForm() { const r = AN.rect; if (!r) return; for (const k of ['x', 'y', 'w', 'h']) { const i = form.querySelector('[data-ak="r' + k + '"]'); if (i) i.value = r[k]; } }
  function formToRect() { const g = k => +(form.querySelector('[data-ak="r' + k + '"]') || {}).value || 0; AN.rect = {x: g('x'), y: g('y'), w: g('w'), h: g('h')}; repaint(); }
  const selIds = () => allIds().filter(id => AN.sel.has(id));

  // 염료 지문 표 (염료 × 채널, 행마다 합 100%)
  function mixEditor(n) {
    const nc = n.meta.dims.c, box = el('div');
    if (!mixState || mixState.id !== n.id || mixState.rows[0].v.length !== nc) mixState = {id: n.id, rows: n.disp.ch.map((c, i) => ({name: c.name, v: Array.from({length: nc}, (_, j) => j === i ? 100 : 0)}))};
    const tb = el('table', 'mix'), hd = el('tr'); const h0 = el('th', '', '염료 / 채널'); tip(h0, '행마다 한 염료가 각 채널에 나타나는 비율(%). 염료 수는 채널 수 이하'); hd.append(h0); n.disp.ch.forEach(c => { const th = el('th', '', c.name); th.setAttribute('data-noi18n', ''); hd.append(th); }); hd.append(el('th', '', '')); tb.append(hd);
    mixState.rows.forEach((r, i) => {
      const tr_ = el('tr'), tdn = el('td'), ni = el('input'); ni.className = 'nm'; ni.type = 'text'; ni.value = r.name; ni.setAttribute('data-noi18n', ''); ni.onchange = () => r.name = ni.value; tdn.append(ni); tr_.append(tdn);
      r.v.forEach((v, j) => { const td = el('td'), x = el('input'); x.type = 'number'; x.step = 'any'; x.min = 0; x.value = +v.toFixed(2); x.onchange = () => r.v[j] = +x.value || 0; td.append(x); tr_.append(td); });
      const td = el('td'), rm = el('button', '', '×'); tip(rm, '이 염료 빼기'); rm.style.height = '26px'; rm.onclick = e => { e.preventDefault(); if (mixState.rows.length > 1) { mixState.rows.splice(i, 1); renderFormSoft(); } }; td.append(rm); tr_.append(td);
      tb.append(tr_);
    });
    box.append(tb);
    const b = el('div', 'btns');
    const auto = el('button', '', '이 사진에서 자동 추정'); tip(auto, '채널마다 그 채널이 가장 강한 밝은 화소들의 비율로 지문을 추정'); auto.onclick = async e => { e.preventDefault(); try { const r = await aj('info', {what: 'fingerprint', id: n.id, auto: true, z: AN.pos.z, t: AN.pos.t, m: AN.pos.m}); r.fp.forEach((fp, i) => { if (mixState.rows[i]) mixState.rows[i].v = fp.map(v => v * 100); }); renderFormSoft(); toast('지문을 추정함 (단일 염색 대조군이 있으면 그쪽이 더 정확함)'); } catch (er) { toast(errMsg(er)); } };
    const ref = el('button', '', '대조군 사진에서 가져오기'); tip(ref, '목록에서 함께 고른 다른 사진(단일 염색 대조군)마다 가장 밝은 채널 기준 지문을 구함'); ref.onclick = async e => {
      e.preventDefault(); const others = selIds().filter(i => i !== n.id); if (!others.length) return toast('목록에서 단일 염색 대조군 사진을 Ctrl/⌘으로 함께 고르세요');
      try { mixState.rows = []; for (const id of others) { const x = node(id); if (x.meta.dims.c !== nc) { toast('채널 수가 다른 사진은 건너뜀: ' + x.name); continue; } const r = await aj('info', {what: 'fingerprint', id, frac: 0.02}); mixState.rows.push({name: x.name, v: r.fp[0].map(v => v * 100)}); } if (!mixState.rows.length) mixState = null; renderFormSoft(); } catch (er) { toast(errMsg(er)); }
    };
    const addr = el('button', '', '염료 추가'); addr.onclick = e => { e.preventDefault(); if (mixState.rows.length < nc) { mixState.rows.push({name: 'Dye ' + (mixState.rows.length + 1), v: Array(nc).fill(0)}); renderFormSoft(); } };
    b.append(auto, ref, addr); box.append(b);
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
  function setProg(p) { $('#aBar').style.width = Math.round((p || 0) * 100) + '%'; $('#aPct').textContent = Math.round((p || 0) * 100) + '%'; if (Q()) Q().onProg(p); }
  function busyUI(on, label) { AN.busy = on; $('#aProg').classList.toggle('hide', !on); $('#aRun').disabled = on || !curN(); expUI(); if (on) { setProg(0); msg(label || '처리 중…'); } else msg(''); if (Q()) Q().onBusy(on); }
  $('#aCancel').onclick = () => { T.core.invoke('ana_cancel', {job: AN.job}).catch(() => {}); msg('취소하는 중…'); };
  const GEOM = new Set(['crop', 'rot90', 'rotate', 'flip', 'resample', 'bin', 'stitch', 'drift', 'merge']);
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
      // 모양이 그대로인 처리(필터·복원·배경 빼기 등)는 ROI를 사본에 그대로 넘김
      if (!GEOM.has(op) && src.rois && src.rois.length && x.meta.dims.x === src.meta.dims.x && x.meta.dims.y === src.meta.dims.y) { n.rois = JSON.parse(JSON.stringify(src.rois)); n.roiSeq = src.roiSeq || 0; }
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
      case 'morph': return ({open: 'Open', close: 'Close', erode: 'Erode', dilate: 'Dilate', tophat: 'Top-hat', blackhat: 'Black-hat'}[q.op] || b) + ' (r ' + (q.r || 2) + ')';
      case 'split': return src.disp.ch[i] ? src.disp.ch[i].name : 'Ch' + (i + 1);
      case 'chans': return '채널 ' + (q.sel || []).map(c => c + 1).join('·');
      case 'resample': return b + ' (×' + (q.fx || 1) + ')';
      case 'bin': return b + ' ' + (q.n || 2) + '×' + (q.n || 2);
      case 'rot90': return ({1: '시계 방향 90°', 2: '180° 회전', 3: '반시계 방향 90°'})[q.k] || b;
      case 'rotate': return b + ' ' + (q.deg || 0) + '°';
      case 'flip': return ({h: '좌우 뒤집기', v: '상하 뒤집기', z: 'Z 순서 뒤집기'})[q.axis] || b;
      case 'calc': return b + ' (' + (q.op || '') + ')';
      case 'convert': return ({u8: '8-bit', u16: '16-bit', f32: '32-bit'})[q.dtype] || b;
      case 'bleach': return b + ' (' + ({exp: 'Exponential fit', ratio: 'Simple ratio', hist: 'Histogram matching'}[q.mode] || '') + ')';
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
    else { const ids = AN.sel.size > 1 ? selIds() : [n.id]; jobs = ids.map(id => [[id], p]); }
    busyUI(true, (OPN[op] || op) + ' 처리 중…'); let last = null, fails = []; const made = [];
    const t0 = performance.now();
    for (let i = 0; i < jobs.length; i++) {
      const [ids, pp] = jobs[i]; if (jobs.length > 1) msg('(' + (i + 1) + '/' + jobs.length + ') ' + (OPN[op] || op) + ' — ' + node(ids[0]).name);
      try { const out = await runOne(ids, op, pp); last = out[out.length - 1] || last; for (const x of out) made.push(x.id); renderTree(); }
      catch (e) { const m = errMsg(e); fails.push(node(ids[0]).name + ': ' + m); if (/취소/.test(m)) break; }
    }
    busyUI(false); renderTree(); commit();
    // 여러 장을 처리했으면 결과를 모두 고른 채로 둠 → 다음 처리·정량·내보내기를 이어서 함께
    if (last) { if (jobs.length > 1 && made.length > 1) { AN.sel = new Set(made); AN.anchor = made[0]; await select(last.id, false, true); } else await select(last.id); toast((OPN[op] || op) + ' 완료 · ' + nf((performance.now() - t0) / 1000, 2) + ' s' + (jobs.length > 1 ? ' · ' + (jobs.length - fails.length) + '/' + jobs.length : '')); }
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
  /* 그림: 채널을 골라 등록한 줄마다 한 장. 형광(파장·이름)으로 기억해 함께 고른 사진마다 같은 채널로 만듦 */
  AN.exp = []; const EX = {pick: new Set(), fmt: 'tiff'}; try { const f = localStorage.getItem('ana.expfmt'); if (['tiff', 'png', 'jpeg'].includes(f)) EX.fmt = f; } catch (e) {}
  const shortCh = s => String(s || '').replace(/^\d{3}\s*·\s*/, '');   // '395 · DAPI' → 'DAPI'
  const chLabel = k => { const n = curN(), pool = n ? [n, ...AN.nodes.values()] : [...AN.nodes.values()]; for (const x of pool) { const c = x.disp.ch.find(c => chKey(c) === k); if (c) return {name: shortCh(c.name), col: c.col}; } return {name: k.replace(/^(wl|nm)/, ''), col: [128, 128, 128]}; };
  const expName = (n, keys) => keys.map(k => { const c = n.disp.ch.find(x => chKey(x) === k); return c ? shortCh(c.name) : ''; }).filter(Boolean).join('+');
  // 만들 그림 목록: 사진 × 등록한 줄 (그 채널이 모두 있는 사진만)
  function expJobs(sets) {
    const out = []; let miss = 0;
    for (const id of selIds()) { const n = node(id); for (const keys of sets) { if (!keys.every(k => n.disp.ch.some(c => chKey(c) === k))) { miss++; continue; } out.push({n, keys}); } }
    return {out, miss};
  }
  function expUI() {
    const n = curN(), box = $('#aExpCh'), L = $('#aExpList'); if (!box) return; box.textContent = ''; L.textContent = '';
    $('#aSave').textContent = tr('데이터 저장') + cntTxt(); $('#aSave').disabled = !n || AN.busy;
    const seen = new Set(); if (n) n.disp.ch.forEach(ch => {
      const k = chKey(ch); if (seen.has(k)) return; seen.add(k);
      const b = el('button', 'exch', ''); const i = el('i'); i.style.background = hex(ch.col); b.append(i, el('span', '', ch.name)); b.setAttribute('data-noi18n', ''); b.setAttribute('aria-pressed', EX.pick.has(k) ? 'true' : 'false');
      b.onclick = () => { if (EX.pick.has(k)) EX.pick.delete(k); else EX.pick.add(k); expUI(); }; box.append(b);
    });
    for (const k of [...EX.pick]) if (!seen.has(k)) EX.pick.delete(k);
    if (!AN.exp.length) L.append(el('p', 'note', '아직 등록한 그림이 없음 (예: DAPI 등록, GFP 등록, DAPI와 GFP를 함께 골라 등록)'));
    AN.exp.forEach((keys, i) => {
      const r = el('div', 'exrow'); const t = el('span', 'nm'); t.setAttribute('data-noi18n', '');
      keys.forEach((k, j) => { const c = chLabel(k); if (j) t.append(' + '); const d = el('i'); d.style.background = hex(c.col); t.append(d, c.name); });
      const x = el('button', 'x', '×'); tip(x, '등록 지우기'); x.setAttribute('aria-label', '등록 지우기'); x.onclick = () => { AN.exp.splice(i, 1); expUI(); }; r.append(t, x); L.append(r);
    });
    const sel = selIds().map(node), hasR = sel.some(x => x.rois && x.rois.length), hasO = !!S() && sel.some(x => S().exportSpec(x));
    $('#aSendRoiL').classList.toggle('hide', !hasR); $('#aSendObjL').classList.toggle('hide', !hasO); $('#aExpMark').classList.toggle('hide', !hasR && !hasO);
    $('#aExpFmt').querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', b.dataset.f === EX.fmt ? 'true' : 'false'));
    const J = expJobs(AN.exp); $('#aExpSum').textContent = AN.exp.length && n ? tr('사진 {a}장 × 등록 {b}개 = 그림 {c}장').replace('{a}', sel.length).replace('{b}', AN.exp.length).replace('{c}', J.out.length) + (J.miss ? ' (' + tr('채널이 없어 빠짐') + ': ' + J.miss + ')' : '') : '';
    $('#aExpAdd').disabled = !EX.pick.size; for (const id of ['#aExpSave', '#aExpZip', '#aExpSend']) $(id).disabled = !n || AN.busy || (!AN.exp.length && !EX.pick.size);
  }
  function expAdd() {   // 고른 채널을 한 줄로 등록 (채널 순서는 사진의 순서)
    const n = curN(); if (!n || !EX.pick.size) return false; const keys = [...new Set(n.disp.ch.map(chKey))].filter(k => EX.pick.has(k)), id = keys.slice().sort().join('|');
    if (AN.exp.some(e => e.slice().sort().join('|') === id)) toast('이미 등록한 채널 조합임'); else AN.exp.push(keys);
    EX.pick.clear(); expUI(); return true;
  }
  $('#aExpAdd').onclick = expAdd;
  $('#aExpFmt').addEventListener('click', e => { const b = e.target.closest('button[data-f]'); if (!b) return; EX.fmt = b.dataset.f; try { localStorage.setItem('ana.expfmt', EX.fmt); } catch (er) {} expUI(); });
  // 그림에 넣을 윤곽: ROI(색 그대로) · 분석 객체
  function marks(n) {
    const o = {};
    if ($('#aSendRoi').checked && n.rois && n.rois.length) o.rois = n.rois.map(r => ({...(r.type === 'rect' || r.type === 'ellipse' ? {type: r.type, x: r.x, y: r.y, w: r.w, h: r.h} : r.type === 'multi' ? {type: 'multi', parts: r.parts} : {type: r.type, pts: r.pts}), col: r.col}));
    if ($('#aSendObj').checked && S()) { const g = S().exportSpec(n); if (g) o.seg = g; }
    return o;
  }
  async function expRun(dest) {
    if (!curN() || AN.busy) return; if (EX.pick.size && !AN.exp.length) expAdd();   // 등록하지 않고 채널만 골랐으면 그 채널로 한 장
    if (!AN.exp.length) return toast('그림에 넣을 채널을 고르고 ‘등록’을 누르세요');
    const {out, miss} = expJobs(AN.exp); if (!out.length) return toast('고른 사진에 등록한 채널이 없음');
    const base = j => { const d = j.n.meta.dims; return safeName(fullName(j.n)).slice(0, 110) + (d.z > 1 ? '_Z' + (Math.min(AN.pos.z, d.z - 1) + 1) : '') + (d.t > 1 ? '_T' + (Math.min(AN.pos.t, d.t - 1) + 1) : '') + (d.m > 1 ? '_' + tr('타일') + (Math.min(AN.pos.m, d.m - 1) + 1) : '') + '_' + safeName(expName(j.n, j.keys)); };
    const EXT = {tiff: ['tif', 'tiff'], png: ['png'], jpeg: ['jpg', 'jpeg']}[EX.fmt], FN = {tiff: 'TIFF', png: 'PNG', jpeg: 'JPEG'}[EX.fmt]; let path = '', mode = dest;
    if (dest === 'zip') { path = await T.dialog.save({title: tr('ZIP으로 저장'), defaultPath: joinP(outDir || lastDir || '', safeName(fullName(out[0].n)) + '_images.zip'), filters: [{name: 'ZIP', extensions: ['zip']}]}); if (!path) return; }
    else if (dest === 'save' && out.length === 1) { mode = 'file'; path = await T.dialog.save({title: tr('이미지 저장'), defaultPath: joinP(outDir || lastDir || '', base(out[0]) + '.' + EXT[0]), filters: [{name: FN, extensions: EXT}]}); if (!path) return; }
    else if (dest === 'save') { mode = 'dir'; path = await T.dialog.open({directory: true, title: tr('저장할 폴더 선택'), defaultPath: outDir || lastDir || undefined}); if (Array.isArray(path)) path = path[0]; if (!path) return; }
    busyUI(true, '그림 만드는 중…');
    try {
      for (const j of out) await ready(j.n);
      const jobs = out.map(j => { const d = j.n.meta.dims; return {id: j.n.id, z: Math.min(AN.pos.z, d.z - 1), t: Math.min(AN.pos.t, d.t - 1), m: Math.min(AN.pos.m, d.m - 1), ch: dispArgs(j.n).map((x, i) => ({...x, on: j.keys.includes(chKey(j.n.disp.ch[i]))})), name: base(j), ...marks(j.n)}; });
      AN.job = (AN.job + 1) % 1e9 || 1; const r = await aj('images', {jobs, dest: mode === 'edit' ? 'temp' : mode, fmt: EX.fmt, path, job: AN.job}), tail = miss ? ' · ' + tr('채널이 없어 빠짐') + ': ' + miss : '';
      busyUI(false);
      if (mode === 'edit') {
        setMode('edit'); const have = new Set(items.map(x => x.id)); await loadPaths(r.files.map(f => f.path));
        const g = new Map(r.files.map((f, i) => [f.name, out[i].n.group])); let k = 0;   // 분석에서 정한 그룹을 그대로
        for (const it of items) { if (have.has(it.id)) continue; k++; const nm = g.get(it.orig || it.name), q = nm ? groupByName(nm) : groups.find(x => x.name === '기본'); if (q) it.gid = q.id; }
        if (cur()) { useGroup(cur()); renderList(); sync(); update(); }
        toast('그림 편집으로 보냄: ' + k + '장' + tail);
      } else toast('저장함: ' + r.files.length + '장 — ' + path + tail);
    } catch (e) { busyUI(false); toast(errMsg(e)); }
  }
  $('#aExpSave').onclick = () => expRun('save'); $('#aExpZip').onclick = () => expRun('zip'); $('#aExpSend').onclick = () => expRun('edit');

  /* ---------- 탭 ---------- */
  function setTab(t) {
    atab = t; sec.querySelectorAll('.atabs button').forEach(x => x.setAttribute('aria-selected', x.dataset.at === t ? 'true' : 'false'));
    sec.querySelectorAll('.apane').forEach(p => p.classList.toggle('on', p.dataset.ap === t));
    if (t !== 'proc') { AN.rectOn = false; wrapA.classList.remove('rect'); }
    $('#aBasisRow').classList.toggle('hide', t !== 'quant' && t !== 'anal'); if (t === 'exp') expUI();
    if (Q()) Q().onTab(t); if (S()) S().onTab(t); draw();
  }
  sec.querySelectorAll('.atabs button').forEach(b => b.onclick = () => setTab(b.dataset.at));

  /* ---------- 키보드: 분석 화면에서는 그림 편집 단축키(되돌리기·사진 넘기기·지우기 등)가 동작하지 않게 ---------- */
  sec.addEventListener('keydown', e => e.stopPropagation());
  window.addEventListener('keydown', e => {
    if (AN.mode !== 'ana') return; const t = e.target;
    if ((e.ctrlKey || e.metaKey) && !e.altKey && /^[zy]$/i.test(e.key) && !(t && (t.type === 'text' || t.type === 'number' || t.tagName === 'TEXTAREA' || t.isContentEditable)) && !document.querySelector('.modal:not(.hide)')) { e.preventDefault(); e.stopImmediatePropagation(); if (e.key.toLowerCase() === 'y' || e.shiftKey) redo(); else undo(); return; }
    if (t && t.closest && (t.closest('#ana') || t.closest('.modal,header,.dpop,.actx,.memobox'))) return;
    if (document.querySelector('.modal:not(.hide)')) return;
    e.stopImmediatePropagation();
  }, true);

  /* ---------- 작업 파일(.mgproj) 저장·열기: 원본은 위치만, 처리한 사본은 OME-TIFF로 옆 폴더에 ---------- */
  anaHook = {
    has: () => AN.nodes.size > 0,
    lang: () => { renderAll(); setTab(atab); },
    wrap: () => AN.mode === 'ana' ? wrapA : null,
    drop: ps => { const lif = ps.some(p => /\.lif$/i.test(p)); if (AN.mode === 'ana' || lif) { if (Q() && Q().drop(ps)) return true; openPaths(ps); return true; } return false; },
    save: async projPath => {
      const dir = projPath.replace(/\.mgproj$/i, '') + '_data', dname = nameOf(dir), out = {ver: 3, dir: dname, files: AN.files.map(f => ({path: f.path, name: f.name, memo: f.memo || ''})), nodes: [], cur: AN.cur};
      const keyOf = new Map(); let k = 0; const {out: ord} = treeOrder();
      for (const r of ord) if (r.n) keyOf.set(r.n.id, ++k);
      let saved = 0;
      for (const r of ord) {
        if (!r.n) continue; const n = r.n, rec = {key: keyOf.get(n.id), parent: n.parent ? keyOf.get(n.parent) : 0, file: n.file, series: n.series, name: n.name, memo: n.memo || '', op: n.op, group: n.group, disp: n.disp, cur: n.id === AN.cur, rois: n.rois || [], roiSeq: n.roiSeq || 0, segEdits: n.segEdits || null};
        if (n.parent) { const fn = String(rec.key).padStart(3, '0') + '_' + safeName(n.name).replace(/\s+/g, '_') + '.ome.tif'; msg('사본 저장 중… ' + n.name); AN.job = (AN.job + 1) % 1e9 || 1; await aj('save', {id: n.id, path: joinP(dir, fn), names: n.disp.ch.map(c => c.name), colors: n.disp.ch.map(c => c.col), name: n.name, job: AN.job}); rec.data = fn; saved++; }
        out.nodes.push(rec);
      }
      if (Q()) out.q = Q().save(keyOf);
      if (S()) out.a = S().save(keyOf);
      out.basis = AN.basis; out.exp = AN.exp;
      msg(''); out.saved = saved; return out;
    },
    load: async (A, projPath) => {
      if (!A || !Array.isArray(A.nodes)) return;
      for (const n of AN.nodes.values()) aj('close', {id: n.id}).catch(() => {}); AN.nodes.clear(); AN.files = []; AN.sel.clear(); AN.cur = 0;
      const dir = joinP(dirOf(projPath), A.dir || nameOf(projPath.replace(/\.mgproj$/i, '') + '_data')), idOf = new Map(), miss = [];
      const restore = (n, rec) => { n.group = rec.group || ''; n.memo = rec.memo || ''; n.rois = Array.isArray(rec.rois) ? rec.rois : []; n.roiSeq = rec.roiSeq || n.rois.length; n.segEdits = rec.segEdits || null; };
      for (const f of A.files || []) {
        try { const r = await aj('open', {path: f.path}); AN.files.push({path: f.path, name: f.name || nameOf(f.path), kind: r.kind, memo: f.memo || ''}); for (const rec of A.nodes.filter(x => !x.parent && x.file === f.path)) { const it = r.items.find(x => x.series === rec.series) || r.items[0]; if (!it) continue; const n = addNode(it.id, it.meta, null, f.path, it.series, {name: rec.name, disp: rec.disp}); restore(n, rec); idOf.set(rec.key, it.id); } }
        catch (e) { miss.push(nameOf(f.path)); }
      }
      for (const rec of A.nodes.filter(x => x.parent)) {
        const par = idOf.get(rec.parent); if (!par || !rec.data) { miss.push(rec.name); continue; }
        try { const r = await aj('open', {path: joinP(dir, rec.data)}); const it = r.items[0]; const n = addNode(it.id, it.meta, par, node(par).file, '', {name: rec.name, op: rec.op, disp: rec.disp}); restore(n, rec); idOf.set(rec.key, it.id); }
        catch (e) { miss.push(rec.name); }
      }
      if (Q()) Q().load(A.q, idOf);
      if (S()) S().load(A.a, idOf);
      setBasis(A.basis || 'disp'); AN.exp = Array.isArray(A.exp) ? A.exp.filter(Array.isArray) : []; EX.pick.clear();
      histReset();
      const c = A.nodes.find(x => x.cur); renderTree(); if (AN.nodes.size) { setMode('ana'); await select(idOf.get(c && c.key) || [...AN.nodes.keys()][0], true); }
      toast('분석 데이터 복원: ' + AN.nodes.size + '개' + (miss.length ? ' · 찾지 못한 것: ' + miss.join(', ') : ''));
    },
  };

  // 정량 모듈(anaq.js)이 쓰는 것
  window.__anaCore = {AN, aj, ab, el, tip, addNode, mkSel, ctxMenu, hideTip, cssColor, hex, nf, nv, errMsg, node, curN, viewRect, toCv, quick, repaint, draw, renderTree, renderInfo, renderDisp, select, selIds, allIds, treeOrder, fullName, safeName, msg, busyUI, sec, wrapA, cv, ctx, CHP, presetOf, chKey, isIntN, fmtV, subOf, atab: () => atab, setTab, commit, schedule, panels, setLc, renderLut, fitView, hexc: hex, openMemo, S, Q, histReset, cntTxt, applyDisp, ready, lvArgs, lvOf, lvTxt, setBasis};

  setMode(AN.mode, false); renderTree(); renderDisp(); renderInfo(); renderForm(); setTab('proc'); setSplit(AN.split, false); commit();
  window.__ana = {AN, openPaths, select, setMode, runOne, collect, renderForm, draw, node, setOp: v => { opSel.value = v; try { localStorage.setItem('ana.op', v); } catch (e) {} renderForm(); draw(); }, setTab, applyDisp, renderLut, setLc, setSplit, undo, redo, commit, HI, panels, removeNode, EX, expUI, expAdd, expRun, expJobs, setBasis, ready};
})();
