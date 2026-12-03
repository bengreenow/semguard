// 1. Theme toggle (instant View Transition crossfade when supported).
const themeBtn = document.getElementById('theme-toggle');
if (themeBtn) {
  themeBtn.addEventListener('click', () => {
    const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
    const apply = () => { document.documentElement.dataset.theme = next; };
    if (document.startViewTransition) document.startViewTransition(apply);
    else apply();
  });
}

// 2. Subtle pointer-reactive particle constellation background canvas.
(() => {
  const canvas = document.getElementById('bg-grid');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  let w = 0;
  let h = 0;
  let mx = -999;
  let my = -999;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);

  function resize() {
    w = window.innerWidth;
    h = window.innerHeight;
    canvas.width = Math.max(1, Math.floor(w * dpr));
    canvas.height = Math.max(1, Math.floor(h * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  resize();
  window.addEventListener('resize', resize);
  window.addEventListener('pointermove', (e) => { mx = e.clientX; my = e.clientY; }, { passive: true });

  const nodes = Array.from({ length: 42 }, (_, i) => ({
    x: ((i * 197) % 100) / 100,
    y: ((i * 313) % 100) / 100,
    vx: ((i % 7) - 3) * 0.00008,
    vy: (((i * 3) % 7) - 3) * 0.00008,
  }));

  function frame() {
    ctx.clearRect(0, 0, w, h);
    const light = document.documentElement.dataset.theme === 'light';
    for (const n of nodes) {
      if (!reduced) {
        n.x = (n.x + n.vx + 1) % 1;
        n.y = (n.y + n.vy + 1) % 1;
      }
      const px = n.x * w;
      const py = n.y * h;
      const dist = Math.hypot(px - mx, py - my);
      const hot = dist < 210;
      const alpha = hot ? 0.55 * (1 - dist / 210) + 0.15 : 0.14;
      ctx.fillStyle = hot
        ? `rgba(224, 96, 43, ${alpha.toFixed(2)})`
        : light ? `rgba(23, 20, 18, ${alpha.toFixed(2)})` : `rgba(200, 214, 234, ${alpha.toFixed(2)})`;
      ctx.beginPath();
      ctx.arc(px, py, hot ? 2.2 : 1.3, 0, Math.PI * 2);
      ctx.fill();
      if (hot) {
        ctx.strokeStyle = `rgba(224, 96, 43, ${(alpha * 0.45).toFixed(2)})`;
        ctx.lineWidth = 0.8;
        ctx.beginPath();
        ctx.moveTo(px, py);
        ctx.lineTo(mx, my);
        ctx.stroke();
      }
    }
    if (!reduced) requestAnimationFrame(frame);
  }
  frame();
})();

// 3. Isometric 3D Hero Stage: pointer parallax + Break/Fix architecture toggle!
const isoShell = document.getElementById('iso-shell');
const isoViewport = document.getElementById('iso-viewport');
const isoWorld = document.getElementById('iso-world');
const isoToggle = document.getElementById('iso-toggle');
if (isoViewport && isoWorld) {
  isoViewport.addEventListener('pointermove', (e) => {
    const r = isoViewport.getBoundingClientRect();
    const nx = (e.clientX - r.left) / r.width - 0.5;
    const ny = (e.clientY - r.top) / r.height - 0.5;
    isoWorld.style.setProperty('--ry', `${(-14 + nx * 16).toFixed(1)}deg`);
    isoWorld.style.setProperty('--rx', `${(13 - ny * 12).toFixed(1)}deg`);
  });
  isoViewport.addEventListener('pointerleave', () => {
    isoWorld.style.setProperty('--ry', '-16deg');
    isoWorld.style.setProperty('--rx', '14deg');
  });
}
if (isoShell && isoToggle) {
  const diffLine = document.getElementById('iso-diff-line');
  const vBadge = document.getElementById('v-badge');
  const vRule = document.getElementById('v-rule');
  const vMs = document.getElementById('v-ms');
  const hudMs = document.getElementById('hud-ms');
  const vMsg = document.getElementById('v-msg');
  const vNodes = document.getElementById('v-nodes');
  isoToggle.addEventListener('click', () => {
    const clean = isoShell.dataset.state !== 'clean';
    isoShell.dataset.state = clean ? 'clean' : 'broken';
    isoToggle.textContent = clean ? 'Break cycle' : 'Fix cycle';
    if (diffLine) diffLine.textContent = clean ? '14 +use crate::domain::Tier;' : '14 +use crate::billing::Tier;';
    if (vBadge) vBadge.textContent = clean ? 'CLEAN' : 'ERROR';
    if (vRule) vRule.textContent = clean ? '0 violations' : 'structure/no-module-cycles';
    if (vMs) vMs.textContent = clean ? '4.1 ms' : '9.4 ms';
    if (hudMs) hudMs.textContent = clean ? '4.1 ms' : '9.4 ms';
    if (vMsg) {
      vMsg.innerHTML = clean
        ? 'Dependency DAG acyclic across all <b>412 files</b>.'
        : 'Cycle across 3 crates: <b>auth</b> → <b>billing</b> → <b>users</b> → <b>auth</b>';
    }
    if (vNodes) {
      vNodes.innerHTML = clean
        ? '<span>auth</span><i>→</i><span>domain</span><i>←</i><span>billing</span>'
        : '<span>auth</span><i>→</i><span>billing</span><i>→</i><span>users</span><i>→</i><span>auth</span>';
    }
  });
}

// 4. Demo Card 1: 3D Speed Drum cycle
const drumSamples = [
  { label: 'Rust · ripgrep (50k LOC)', tool: 'clippy', inc: '4,380', sg: '250', ratio: '17.5× faster' },
  { label: 'Go · gin (24.6k LOC)', tool: 'golangci-lint', inc: '3,980', sg: '20', ratio: '196× faster' },
  { label: 'Objective-C · SDWebImage', tool: 'clang', inc: '3,680', sg: '7', ratio: '500× faster' },
  { label: 'Kotlin · okhttp (106k LOC)', tool: 'detekt', inc: '8,000', sg: '45', ratio: '175× faster' },
  { label: 'TypeScript · zod (90k LOC)', tool: 'Biome', inc: '1,450', sg: '77', ratio: '18.7× faster' },
  { label: 'Mojo · modular (2k LOC)', tool: 'mojo build', inc: '757', sg: '11', ratio: '66.3× faster' },
];
let drumIdx = 0;
const btnDrum = document.getElementById('btn-drum');
if (btnDrum) {
  const lbl = document.getElementById('drum-label');
  const tool = document.getElementById('drum-tool');
  const inc = document.getElementById('drum-inc');
  const sg = document.getElementById('drum-sg');
  const ratio = document.getElementById('drum-ratio');
  btnDrum.addEventListener('click', () => {
    drumIdx = (drumIdx + 1) % drumSamples.length;
    const s = drumSamples[drumIdx];
    if (lbl) lbl.textContent = s.label;
    if (tool) tool.textContent = s.tool;
    if (inc) inc.innerHTML = `${s.inc}<span>ms</span>`;
    if (sg) {
      sg.innerHTML = `${s.sg}<span>ms</span>`;
      sg.classList.remove('pop');
      void sg.offsetWidth;
      sg.classList.add('pop');
      setTimeout(() => sg.classList.remove('pop'), 320);
    }
    if (ratio) ratio.textContent = s.ratio;
  });
}

// 5. Demo Card 2: Spring Card Resize
const btnResize = document.getElementById('btn-resize');
const resizeBox = document.getElementById('resize-box');
if (btnResize && resizeBox) {
  const title = document.getElementById('rb-title');
  const ms = document.getElementById('rb-ms');
  btnResize.addEventListener('click', () => {
    const open = resizeBox.dataset.open !== 'true';
    resizeBox.dataset.open = open ? 'true' : 'false';
    if (title) title.textContent = open ? 'Cycle caught' : 'Module graph clean';
    if (ms) ms.textContent = open ? '9.4 ms' : '4.1 ms';
    btnResize.textContent = open ? 'Resolve cycle' : 'Inject cycle';
  });
}

// 6. Demo Card 3: Blur Text State Swap
const turnStates = [
  ['STEP 1 / 4', 'Agent edited webhook.rs', 'PostToolUse hook fired automatically'],
  ['STEP 2 / 4', 'Reparsed 1 of 412 files', '411 files reused from warm cache'],
  ['STEP 3 / 4', 'Evaluated 1,421 rules', 'Datafox fixpoint finished in 2.4 ms'],
  ['STEP 4 / 4', 'Blocked env-chokepoint', 'Agent fixes it before the turn ends'],
];
let swapIdx = 0;
const btnSwap = document.getElementById('btn-swap');
if (btnSwap) {
  const stepEl = document.getElementById('swap-step');
  const txtEl = document.getElementById('swap-text');
  const subEl = document.getElementById('swap-sub');
  btnSwap.addEventListener('click', () => {
    swapIdx = (swapIdx + 1) % turnStates.length;
    if (txtEl) txtEl.classList.add('blurring');
    setTimeout(() => {
      const [st, tx, sb] = turnStates[swapIdx];
      if (stepEl) stepEl.textContent = st;
      if (txtEl) {
        txtEl.textContent = tx;
        txtEl.classList.remove('blurring');
      }
      if (subEl) subEl.textContent = sb;
    }, 150);
  });
}

// 7. Demo Card 4: Inline Suppression Pop
const btnSup = document.getElementById('btn-sup');
const supBox = document.getElementById('sup-box');
if (btnSup && supBox) {
  const badge = document.getElementById('sup-badge');
  btnSup.addEventListener('click', () => {
    const on = supBox.dataset.sup !== 'true';
    supBox.dataset.sup = on ? 'true' : 'false';
    if (badge) badge.textContent = on ? 'SUPPRESSED ✓' : '1 ERROR';
    btnSup.textContent = on ? 'Remove ignore' : 'Suppress with reason';
  });
}

// 8. FLIP-animated 48-language benchmark reorder (A->Z <-> Fastest) + Expand All!
const bxRows = document.getElementById('bx-rows');
const segGroup = document.querySelector('.seg-group');
const segBtns = [...document.querySelectorAll('.seg-btn')];
function flipReorder(sortMode) {
  if (!bxRows) return;
  const items = [...bxRows.querySelectorAll('.bx-row')];
  const first = new Map(items.filter((el) => !el.hidden).map((el) => [el, el.getBoundingClientRect().top]));
  items.sort((a, b) => {
    if (sortMode === 'fast') return Number(b.dataset.ratio || 0) - Number(a.dataset.ratio || 0);
    return (a.dataset.lang || '').localeCompare(b.dataset.lang || '', 'en');
  });
  for (const el of items) bxRows.appendChild(el);
  for (const [el, prevTop] of first.entries()) {
    const dy = prevTop - el.getBoundingClientRect().top;
    if (Math.abs(dy) > 1) {
      el.style.transition = 'none';
      el.style.transform = `translateY(${dy}px)`;
      void el.offsetHeight;
      el.style.transition = 'transform 460ms cubic-bezier(0.22, 1.15, 0.36, 1)';
      el.style.transform = 'translateY(0)';
    }
  }
}
for (const btn of segBtns) {
  btn.addEventListener('click', () => {
    const mode = btn.dataset.sort || 'az';
    if (segGroup) segGroup.dataset.active = mode;
    for (const b of segBtns) b.classList.toggle('active', b === btn);
    flipReorder(mode);
  });
}
const toggleAll = document.getElementById('toggle-all-langs');
if (toggleAll) {
  let expanded = false;
  const total = toggleAll.dataset.total || '48';
  toggleAll.addEventListener('click', () => {
    expanded = !expanded;
    for (const row of document.querySelectorAll('#bx-rows .bx-row.is-extra')) row.hidden = !expanded;
    toggleAll.textContent = expanded ? 'Top 12' : `Show all ${total}`;
  });
}

// 9. Spotlight hover coordinates on testimonial cards.
for (const card of document.querySelectorAll('.spot-card')) {
  card.addEventListener('pointermove', (e) => {
    const r = card.getBoundingClientRect();
    card.style.setProperty('--mx', `${(e.clientX - r.left).toFixed(0)}px`);
    card.style.setProperty('--my', `${(e.clientY - r.top).toFixed(0)}px`);
  });
}

// 10. Copy buttons (onboard prompt + install CLI).
for (const btn of document.querySelectorAll('[data-copy]')) {
  let timer;
  btn.addEventListener('click', async () => {
    const text = btn.dataset.copy || '';
    let ok = false;
    try {
      await navigator.clipboard.writeText(text);
      ok = true;
    } catch {
      const ta = Object.assign(document.createElement('textarea'), { value: text });
      ta.style.cssText = 'position:fixed;left:-9999px;opacity:0';
      document.body.append(ta);
      ta.select();
      ok = document.execCommand('copy');
      ta.remove();
    }
    const toast = btn.parentElement?.querySelector('.toast');
    if (toast) {
      toast.textContent = ok ? (btn.dataset.toast || 'Copied') : 'Couldn’t copy';
      toast.hidden = false;
      clearTimeout(timer);
      timer = setTimeout(() => { toast.hidden = true; }, 2200);
      return;
    }
    const tag = btn.querySelector('.cli-tag');
    if (tag) {
      const orig = tag.textContent;
      tag.textContent = ok ? 'Copied' : 'Error';
      clearTimeout(timer);
      timer = setTimeout(() => { tag.textContent = orig; }, 1800);
    }
  });
}
