// 1. Theme toggle (View Transitions crossfade when supported).
const themeBtn = document.getElementById('theme-toggle');
if (themeBtn) {
  themeBtn.addEventListener('click', () => {
    const prefersDark = window.matchMedia?.('(prefers-color-scheme: dark)').matches;
    const current = document.documentElement.dataset.theme || (prefersDark ? 'dark' : 'light');
    const next = current === 'dark' ? 'light' : 'dark';
    const apply = () => { document.documentElement.dataset.theme = next; };
    if (document.startViewTransition) document.startViewTransition(apply);
    else apply();
  });
}

// 2. Copy buttons (onboard prompt + curl install).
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
    const toast = btn.parentElement?.querySelector('.copy-toast');
    if (toast) {
      toast.textContent = ok ? (btn.dataset.toast || 'Copied') : 'Couldn’t copy';
      toast.hidden = false;
      clearTimeout(timer);
      timer = setTimeout(() => { toast.hidden = true; }, 2400);
      return;
    }
    const tag = btn.querySelector('.cli-copy');
    if (tag) {
      const orig = tag.textContent;
      tag.textContent = ok ? 'Copied' : 'Error';
      clearTimeout(timer);
      timer = setTimeout(() => { tag.textContent = orig; }, 1800);
    }
  });
}

// 3. BEAT 2: Small <-> Large 3-stop zoom switcher (File | Package | Repository)
const zoomSeg = document.getElementById('zoom-seg');
const zoomBtns = [...document.querySelectorAll('.zoom-btn')];
const zoomPanes = [...document.querySelectorAll('.zoom-pane')];
let resizeRepoCanvas = () => {};

for (const btn of zoomBtns) {
  btn.addEventListener('click', () => {
    const target = btn.dataset.zoom;
    const idx = btn.dataset.idx || '0';
    if (zoomSeg) zoomSeg.dataset.active = idx;
    for (const b of zoomBtns) {
      const on = b === btn;
      b.classList.toggle('active', on);
      b.setAttribute('aria-selected', on ? 'true' : 'false');
    }
    for (const p of zoomPanes) {
      const on = p.dataset.pane === target;
      p.classList.toggle('active', on);
      p.hidden = !on;
    }
    if (target === 'repo') requestAnimationFrame(resizeRepoCanvas);
  });
}

// Stop 1 (File): Pixel-disintegration spark fix!
(() => {
  const stage = document.getElementById('file-stage');
  const linesEl = document.getElementById('file-lines');
  const canvas = document.getElementById('file-sparks');
  const btn = document.getElementById('file-fix');
  const pill = document.getElementById('file-pill');
  const msg = document.getElementById('file-msg');
  const msEl = document.getElementById('file-ms');
  if (!stage || !linesEl || !canvas || !btn) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const LINES = [
    { n: 64, text: 'pub fn verify_webhook(cfg: &AppConfig, sig: &str) -> Result<bool> {' },
    { n: 65, text: '    // Comprehensive helper that seamlessly validates the signature', bad: true, fix: '    // Constant-time HMAC-SHA256 check against the signing secret.' },
    { n: 66, text: '    let key = cfg.signing_key().unwrap();', bad: true, fix: '    let key = cfg.signing_key()?;' },
    { n: 67, text: '    Ok(hmac_eq(&key, sig))' },
    { n: 68, text: '}' },
  ];

  let fixed = false;
  let particles = [];
  let running = false;

  function resize() {
    const r = stage.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.max(1, Math.floor(r.width * dpr));
    canvas.height = Math.max(1, Math.floor(r.height * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  function render() {
    linesEl.innerHTML = LINES.map((l) => {
      const cls = l.bad ? (fixed ? 'c-line fixed' : 'c-line bad') : 'c-line';
      const tx = (l.bad && fixed ? l.fix : l.text).replace(/&/g, '&amp;').replace(/</g, '&lt;');
      return `<div class="${cls}"><span class="ln">${l.n}</span><span class="tx">${tx}</span></div>`;
    }).join('');
    if (pill) {
      pill.textContent = fixed ? 'CLEAN' : '2 ERRORS';
      pill.className = `pill ${fixed ? 'ok' : 'err'}`;
    }
    if (msg) {
      msg.innerHTML = fixed
        ? '<code>0 errors</code> — local AST &amp; comment rules clean'
        : '<code>comment-ai-vocabulary</code> + <code>rust/no-unwrap</code> caught locally';
    }
    if (msEl) msEl.textContent = fixed ? '1.8 ms · AST + comments' : '2.1 ms · AST + comments';
    btn.textContent = fixed ? 'Restore defects' : 'Fix defects';
    resize();
  }

  function tick() {
    const r = stage.getBoundingClientRect();
    ctx.clearRect(0, 0, r.width, r.height);
    const next = [];
    for (const p of particles) {
      p.x += p.vx;
      p.y += p.vy;
      p.vy += 0.04;
      p.life -= p.decay;
      if (p.life > 0) {
        ctx.globalAlpha = p.life;
        ctx.fillStyle = p.hot ? '#fb923c' : '#fde68a';
        ctx.fillRect(p.x, p.y, p.s, p.s);
        next.push(p);
      }
    }
    ctx.globalAlpha = 1;
    particles = next;
    if (particles.length) requestAnimationFrame(tick);
    else running = false;
  }

  btn.addEventListener('click', () => {
    if (fixed) {
      fixed = false;
      render();
      return;
    }
    resize();
    const sr = stage.getBoundingClientRect();
    for (const el of linesEl.querySelectorAll('.c-line.bad')) {
      const lr = el.getBoundingClientRect();
      const x0 = lr.left - sr.left + 40;
      const y0 = lr.top - sr.top + 3;
      const w = Math.min(lr.width - 50, (el.textContent?.length || 24) * 7.4);
      for (let i = 0; i < 160; i++) {
        particles.push({
          x: x0 + Math.random() * w,
          y: y0 + Math.random() * (lr.height - 6),
          vx: 1 + Math.random() * 4,
          vy: -1.6 + Math.random() * 2.8,
          s: 1.5 + Math.random() * 2,
          life: 1,
          decay: 0.018 + Math.random() * 0.02,
          hot: Math.random() > 0.35,
        });
      }
      el.classList.add('gone');
    }
    if (!running) {
      running = true;
      requestAnimationFrame(tick);
    }
    setTimeout(() => { fixed = true; render(); }, 220);
  });

  window.addEventListener('resize', resize);
  render();
})();

// Stop 2 (Package): Toggle inline suppression receipt!
(() => {
  const btn = document.getElementById('pkg-sup');
  const row = document.getElementById('pf-bad');
  const code = document.getElementById('pf-code');
  const tag = document.getElementById('pf-tag');
  const pill = document.getElementById('pkg-pill');
  const msg = document.getElementById('pkg-msg');
  if (!btn || !row) return;
  let suppressed = false;
  btn.addEventListener('click', () => {
    suppressed = !suppressed;
    row.className = suppressed ? 'pf-row suppressed' : 'pf-row bad';
    if (code) {
      code.textContent = suppressed
        ? '// semguard: -env-chokepoint -- bootstrap secret before Config init'
        : 'let key = std::env::var("WEBHOOK_SECRET")?;';
    }
    if (tag) tag.textContent = suppressed ? 'suppressed ✓' : 'violation';
    if (pill) {
      pill.textContent = suppressed ? 'CLEAN' : '1 ERROR';
      pill.className = `pill ${suppressed ? 'ok' : 'err'}`;
    }
    if (msg) {
      msg.innerHTML = suppressed
        ? 'Inline receipt recorded — rule stays enforced everywhere else in the workspace'
        : 'Custom Datalog enforces package boundaries — suppressible with <code>// semguard: -env-chokepoint -- &lt;reason&gt;</code>';
    }
    btn.textContent = suppressed ? 'Remove receipt' : 'Add inline receipt';
  });
})();

// Stop 3 (Repository): Draggable whole-repo + polyglot dependency graph canvas!
(() => {
  const canvas = document.getElementById('repo-canvas');
  const toggleBtn = document.getElementById('repo-toggle');
  const pill = document.getElementById('repo-pill');
  const msg = document.getElementById('repo-msg');
  const msEl = document.getElementById('repo-ms');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  let w = 800;
  let h = 270;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);

  const nodes = [
    { id: 'api.rs', x: 0.13, y: 0.34, vx: 0, vy: 0 },
    { id: 'web.ts', x: 0.13, y: 0.72, vx: 0, vy: 0 },
    { id: 'auth', x: 0.36, y: 0.28, vx: 0, vy: 0 },
    { id: 'billing', x: 0.58, y: 0.24, vx: 0, vy: 0 },
    { id: 'users', x: 0.52, y: 0.72, vx: 0, vy: 0 },
    { id: 'domain', x: 0.78, y: 0.45, vx: 0, vy: 0 },
    { id: 'schema.sql', x: 0.88, y: 0.78, vx: 0, vy: 0 },
    { id: 'ci.yml', x: 0.32, y: 0.78, vx: 0, vy: 0 },
  ];
  const byId = Object.fromEntries(nodes.map((n) => [n.id, n]));
  const baseEdges = [
    ['api.rs', 'auth'],
    ['web.ts', 'api.rs'],
    ['ci.yml', 'api.rs'],
    ['auth', 'billing'],
    ['billing', 'users'],
    ['billing', 'domain'],
    ['users', 'domain'],
    ['domain', 'schema.sql'],
  ];
  let hasCycle = true;
  let drag = null;
  let pulse = 0;

  resizeRepoCanvas = () => {
    const r = canvas.getBoundingClientRect();
    if (r.width < 10) return;
    w = r.width;
    h = r.height;
    canvas.width = Math.floor(w * dpr);
    canvas.height = Math.floor(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    for (const n of nodes) {
      if (n.px == null) { n.px = n.x * w; n.py = n.y * h; }
    }
  };
  resizeRepoCanvas();
  window.addEventListener('resize', resizeRepoCanvas);

  function sync() {
    if (pill) {
      pill.textContent = hasCycle ? 'CYCLE' : 'DAG CLEAN';
      pill.className = `pill ${hasCycle ? 'err' : 'ok'}`;
    }
    if (msg) {
      msg.innerHTML = hasCycle
        ? '<code>structure/no-module-cycles</code> — auth → billing → users → auth · drag nodes to explore'
        : '<code>0 cycles</code> across Rust, TypeScript, SQL &amp; YAML · drag nodes or inject cycle';
    }
    if (msEl) msEl.textContent = hasCycle ? '9.4 ms · 412 files · 1 reparsed' : '4.1 ms · 412 files · 1 reparsed';
    if (toggleBtn) toggleBtn.textContent = hasCycle ? 'Break cycle' : 'Inject cycle';
  }
  sync();
  if (toggleBtn) toggleBtn.addEventListener('click', () => { hasCycle = !hasCycle; sync(); });

  function pos(e) {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }
  canvas.addEventListener('pointerdown', (e) => {
    const p = pos(e);
    for (const n of nodes) {
      if (n.px != null && Math.hypot(n.px - p.x, n.py - p.y) < 34) {
        drag = n;
        canvas.setPointerCapture(e.pointerId);
        return;
      }
    }
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const p = pos(e);
    drag.px = Math.max(46, Math.min(w - 46, p.x));
    drag.py = Math.max(26, Math.min(h - 26, p.y));
    drag.vx = 0;
    drag.vy = 0;
  });
  canvas.addEventListener('pointerup', () => { drag = null; });
  canvas.addEventListener('pointercancel', () => { drag = null; });

  const cNodes = new Set(['auth', 'billing', 'users']);
  const cEdges = new Set(['auth->billing', 'billing->users', 'users->auth']);

  function frame() {
    if (w > 10 && nodes[0].px != null) {
      for (const n of nodes) {
        if (n === drag) continue;
        n.vx = (n.vx + (n.x * w - n.px) * 0.015) * 0.86;
        n.vy = (n.vy + (n.y * h - n.py) * 0.015) * 0.86;
        n.px += n.vx;
        n.py += n.vy;
      }
      ctx.clearRect(0, 0, w, h);
      const edges = hasCycle ? [...baseEdges, ['users', 'auth']] : baseEdges;
      for (const [a, b] of edges) {
        const na = byId[a];
        const nb = byId[b];
        const hot = hasCycle && cEdges.has(`${a}->${b}`);
        const dx = nb.px - na.px;
        const dy = nb.py - na.py;
        const len = Math.hypot(dx, dy) || 1;
        const sx = na.px + (dx / len) * 34;
        const sy = na.py + (dy / len) * 16;
        const ex = nb.px - (dx / len) * 38;
        const ey = nb.py - (dy / len) * 18;
        ctx.strokeStyle = hot ? 'rgba(224, 96, 43, 0.88)' : 'rgba(180, 170, 162, 0.28)';
        ctx.lineWidth = hot ? 2.1 : 1.2;
        ctx.beginPath();
        ctx.moveTo(sx, sy);
        ctx.lineTo(ex, ey);
        ctx.stroke();
        if (hot) {
          const k = pulse % 1;
          ctx.fillStyle = '#fde68a';
          ctx.beginPath();
          ctx.arc(sx + (ex - sx) * k, sy + (ey - sy) * k, 3, 0, Math.PI * 2);
          ctx.fill();
        }
        const ang = Math.atan2(ey - sy, ex - sx);
        ctx.fillStyle = hot ? '#fb923c' : 'rgba(180, 170, 162, 0.45)';
        ctx.beginPath();
        ctx.moveTo(ex, ey);
        ctx.lineTo(ex - 7 * Math.cos(ang - 0.42), ey - 7 * Math.sin(ang - 0.42));
        ctx.lineTo(ex - 7 * Math.cos(ang + 0.42), ey - 7 * Math.sin(ang + 0.42));
        ctx.closePath();
        ctx.fill();
      }
      for (const n of nodes) {
        const hot = hasCycle && cNodes.has(n.id);
        const bw = Math.max(70, n.id.length * 8 + 20);
        const bh = 29;
        ctx.fillStyle = hot ? '#2a150f' : '#1f1a18';
        ctx.strokeStyle = hot ? '#e0602b' : 'rgba(255, 255, 255, 0.16)';
        ctx.lineWidth = hot ? 1.7 : 1;
        ctx.beginPath();
        ctx.roundRect(n.px - bw / 2, n.py - bh / 2, bw, bh, 8);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = hot ? '#ffd4c2' : '#ece4de';
        ctx.font = '600 11.5px ui-monospace, SFMono-Regular, Menlo, monospace';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(n.id, n.px, n.py + 0.5);
      }
      pulse += 0.015;
    }
    requestAnimationFrame(frame);
  }
  frame();
})();

// 4. BEAT 3: Agent Edit-Loop stepper animation
(() => {
  const steps = [...document.querySelectorAll('#lane-steps .step')];
  const btn = document.getElementById('turn-replay');
  if (!steps.length) return;
  let timers = [];
  function play() {
    for (const t of timers) clearTimeout(t);
    timers = [];
    for (const s of steps) { s.classList.add('dim'); s.classList.remove('lit'); }
    steps.forEach((s, i) => {
      timers.push(setTimeout(() => {
        s.classList.remove('dim');
        s.classList.add('lit');
      }, 120 + i * 260));
    });
  }
  play();
  if (btn) btn.addEventListener('click', play);
})();

// 5. FLIP-animated 48-language Twig benchmark sort (A -> Z <-> Fastest)
const benchRows = document.getElementById('bench-rows');
const sortSeg = document.getElementById('sort-seg');
const sortBtns = [...document.querySelectorAll('.sort-btn')];
function flipSort(mode) {
  if (!benchRows) return;
  const items = [...benchRows.querySelectorAll('.tc-row')];
  const first = new Map(items.map((el) => [el, el.getBoundingClientRect().top]));
  items.sort((a, b) => {
    if (mode === 'fast') return Number(b.dataset.ratio || 0) - Number(a.dataset.ratio || 0);
    return (a.dataset.lang || '').localeCompare(b.dataset.lang || '', 'en');
  });
  for (const el of items) benchRows.appendChild(el);
  for (const [el, prev] of first.entries()) {
    const dy = prev - el.getBoundingClientRect().top;
    if (Math.abs(dy) > 1 && Math.abs(dy) < 1600) {
      el.style.transition = 'none';
      el.style.transform = `translateY(${dy}px)`;
      void el.offsetHeight;
      el.style.transition = 'transform 440ms cubic-bezier(0.22, 1.12, 0.36, 1)';
      el.style.transform = 'translateY(0)';
    }
  }
}
for (const btn of sortBtns) {
  btn.addEventListener('click', () => {
    const mode = btn.dataset.sort || 'az';
    if (sortSeg) sortSeg.dataset.active = mode;
    for (const b of sortBtns) b.classList.toggle('active', b === btn);
    flipSort(mode);
  });
}
// Start sorted by biggest speedup so speed punches immediately.
flipSort('fast');

// Expand / collapse all 48 measured languages.
const toggleAll = document.getElementById('toggle-all-langs');
if (toggleAll) {
  let expanded = false;
  const total = toggleAll.dataset.total || '48';
  toggleAll.addEventListener('click', () => {
    expanded = !expanded;
    for (const row of document.querySelectorAll('#bench-rows .tc-row.is-extra')) row.hidden = !expanded;
    toggleAll.textContent = expanded ? 'Show top 12 languages ↑' : `Show all ${total} measured languages ↓`;
  });
}

// Harness integration tabs (Claude Code / Codex / Pi / OpenCode / GitHub Actions).
const hTabs = [...document.querySelectorAll('.h-tab')];
const hPanels = [...document.querySelectorAll('.h-panel')];
for (const tab of hTabs) {
  tab.addEventListener('click', () => {
    const id = tab.dataset.harness;
    for (const t of hTabs) {
      const on = t === tab;
      t.classList.toggle('active', on);
      t.setAttribute('aria-selected', on ? 'true' : 'false');
    }
    for (const p of hPanels) {
      const on = p.dataset.hpanel === id;
      p.classList.toggle('active', on);
      p.hidden = !on;
    }
  });
}

// 6. Drag-scroll testimonials strip (static by default, no auto-scroll).
for (const strip of document.querySelectorAll('[data-drag-scroll]')) {
  let down = false;
  let dragging = false;
  let startX = 0;
  let startScroll = 0;
  strip.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'touch' || e.button !== 0) return;
    down = true;
    dragging = false;
    startX = e.clientX;
    startScroll = strip.scrollLeft;
  });
  strip.addEventListener('pointermove', (e) => {
    if (!down) return;
    const dx = e.clientX - startX;
    if (!dragging && Math.abs(dx) > 5) {
      dragging = true;
      strip.classList.add('dragging');
      strip.setPointerCapture(e.pointerId);
    }
    if (dragging) strip.scrollLeft = startScroll - dx;
  });
  function end(e) {
    if (!down) return;
    down = false;
    if (!dragging) return;
    dragging = false;
    strip.classList.remove('dragging');
    if (strip.hasPointerCapture?.(e.pointerId)) strip.releasePointerCapture(e.pointerId);
  }
  strip.addEventListener('pointerup', end);
  strip.addEventListener('pointercancel', end);
}
