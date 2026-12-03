// 1. Theme toggle with View Transitions API crossfade.
const themeBtn = document.getElementById('theme-toggle');
if (themeBtn) {
  themeBtn.addEventListener('click', () => {
    const next = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
    const apply = () => { document.documentElement.dataset.theme = next; };
    if (document.startViewTransition) document.startViewTransition(apply);
    else apply();
  });
}

// 2. PIXEL-DISINTEGRATION "SLOP & VIOLATION VAPORIZER" CANVAS!
(() => {
  const shell = document.getElementById('vap-shell');
  const stage = document.getElementById('vap-stage');
  const linesEl = document.getElementById('vap-lines');
  const fileEl = document.getElementById('vap-file');
  const canvas = document.getElementById('vap-canvas');
  const runBtn = document.getElementById('vap-run');
  const statEl = document.getElementById('vap-stat');
  const pillEl = document.getElementById('vap-pill');
  const msgEl = document.getElementById('vap-msg');
  const msEl = document.getElementById('vap-ms');
  const tabs = [...document.querySelectorAll('.vap-tab')];
  if (!shell || !stage || !linesEl || !canvas || !runBtn) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const SCENES = {
    slop: {
      file: 'crates/api/src/webhook.rs',
      errCount: '2 errors',
      errMsg: 'comment-ai-vocabulary + custom/env-chokepoint caught before commit',
      cleanMsg: '0 violations · 412 files checked · 1 file reparsed',
      msDirty: '9.4 ms',
      msClean: '4.1 ms',
      lines: [
        { n: 64, text: 'pub fn verify_webhook(cfg: &AppConfig, sig: &str) -> Result<bool> {' },
        { n: 65, text: '    // Comprehensive helper that seamlessly validates the signature', bad: true, fix: '    // HMAC-SHA256 constant-time check against the signing secret.' },
        { n: 66, text: '    let secret = std::env::var("WEBHOOK_SECRET")?;', bad: true, fix: '    let secret = cfg.webhook_secret();' },
        { n: 67, text: '    Ok(hmac_eq(&secret, sig))' },
        { n: 68, text: '}' },
      ],
    },
    cycle: {
      file: 'crates/auth/src/session.rs',
      errCount: '1 error',
      errMsg: 'structure/no-module-cycles: auth → billing → users → auth',
      cleanMsg: '0 cycles · module DAG verified across 412 files',
      msDirty: '7.8 ms',
      msClean: '3.9 ms',
      lines: [
        { n: 12, text: 'use crate::domain::UserId;' },
        { n: 13, text: 'use crate::token::Claims;' },
        { n: 14, text: 'use crate::billing::SubscriptionTier;', bad: true, fix: 'use crate::domain::SubscriptionTier;' },
        { n: 15, text: '' },
        { n: 16, text: 'pub fn authorize(claims: &Claims, tier: SubscriptionTier) -> bool {' },
      ],
    },
    env: {
      file: 'migrations/042_cleanup.sql',
      errCount: '2 errors',
      errMsg: 'sql/no-delete-without-where + sql/no-select-star',
      cleanMsg: '0 violations · SQL + Postgres packs clean',
      msDirty: '6.2 ms',
      msClean: '3.4 ms',
      lines: [
        { n: 8, text: 'BEGIN;' },
        { n: 9, text: 'SELECT * FROM expired_sessions;', bad: true, fix: 'SELECT id, expires_at FROM expired_sessions;' },
        { n: 10, text: 'DELETE FROM sessions;', bad: true, fix: 'DELETE FROM sessions WHERE expires_at < NOW();' },
        { n: 11, text: 'COMMIT;' },
        { n: 12, text: '-- checked with semguard sql-postgres pack' },
      ],
    },
  };

  let curKey = 'slop';
  let phase = 'dirty';
  let particles = [];
  let scanY = -1;
  let animating = false;

  function resizeCanvas() {
    const r = stage.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    canvas.width = Math.max(1, Math.floor(r.width * dpr));
    canvas.height = Math.max(1, Math.floor(r.height * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  function renderScene(key, clean) {
    curKey = key;
    phase = clean ? 'clean' : 'dirty';
    shell.dataset.phase = phase;
    const sc = SCENES[key];
    if (fileEl) fileEl.textContent = sc.file;
    linesEl.innerHTML = sc.lines
      .map((l, idx) => {
        const cls = l.bad ? (clean ? 'vap-line is-fix' : 'vap-line is-bad') : 'vap-line';
        const txt = l.bad && clean ? l.fix : l.text;
        return `<div class="${cls}" data-idx="${idx}"><span class="lnum">${l.n}</span><span class="ltxt">${txt.replace(/&/g, '&amp;').replace(/</g, '&lt;')}</span></div>`;
      })
      .join('');
    if (statEl) statEl.innerHTML = clean ? '<b>0 errors</b> · 412 files' : `<b>${sc.errCount}</b> · 412 files`;
    if (pillEl) {
      pillEl.textContent = clean ? 'CLEAN' : 'ERROR';
      pillEl.className = `diag-pill ${clean ? 'ok' : 'err'}`;
    }
    if (msgEl) msgEl.textContent = clean ? sc.cleanMsg : sc.errMsg;
    if (msEl) msEl.textContent = clean ? sc.msClean : sc.msDirty;
    runBtn.textContent = clean ? 'Restore defects' : 'Vaporize defects';
    resizeCanvas();
  }

  function spawnLineParticles(el) {
    const sr = stage.getBoundingClientRect();
    const lr = el.getBoundingClientRect();
    const x0 = lr.left - sr.left + 44;
    const y0 = lr.top - sr.top + 4;
    const width = Math.min(lr.width - 56, (el.textContent?.length || 30) * 7.6);
    const height = lr.height - 6;
    const count = Math.min(260, Math.max(110, Math.floor(width * 0.55)));
    for (let i = 0; i < count; i++) {
      const px = x0 + Math.random() * width;
      const py = y0 + Math.random() * height;
      particles.push({
        x: px,
        y: py,
        vx: 1.2 + Math.random() * 4.4,
        vy: -1.6 + Math.random() * 3.0,
        size: 1.5 + Math.random() * 2.2,
        life: 1,
        decay: 0.015 + Math.random() * 0.018,
        hot: Math.random() > 0.35,
      });
    }
  }

  function tickParticles() {
    const sr = stage.getBoundingClientRect();
    ctx.clearRect(0, 0, sr.width, sr.height);

    // Glowing ember scanline sweep
    if (scanY >= 0 && scanY <= sr.height + 20) {
      const g = ctx.createLinearGradient(0, scanY - 18, 0, scanY + 6);
      g.addColorStop(0, 'rgba(224, 96, 43, 0)');
      g.addColorStop(0.75, 'rgba(251, 146, 60, 0.38)');
      g.addColorStop(1, 'rgba(255, 220, 190, 0.95)');
      ctx.fillStyle = g;
      ctx.fillRect(0, scanY - 18, sr.width, 24);
      scanY += 9;
    } else {
      scanY = -1;
    }

    const alive = [];
    for (const p of particles) {
      p.x += p.vx;
      p.y += p.vy;
      p.vx *= 0.985;
      p.vy += 0.045;
      p.life -= p.decay;
      if (p.life > 0) {
        ctx.globalAlpha = Math.max(0, p.life);
        ctx.fillStyle = p.hot ? '#fb923c' : '#fde68a';
        ctx.fillRect(p.x, p.y, p.size, p.size);
        alive.push(p);
      }
    }
    ctx.globalAlpha = 1;
    particles = alive;

    if (particles.length > 0 || scanY >= 0) {
      requestAnimationFrame(tickParticles);
    } else {
      animating = false;
    }
  }

  function vaporize() {
    if (phase === 'clean') {
      renderScene(curKey, false);
      return;
    }
    resizeCanvas();
    const badEls = [...linesEl.querySelectorAll('.vap-line.is-bad')];
    scanY = 0;
    for (const el of badEls) {
      spawnLineParticles(el);
      el.classList.add('vaporized');
    }
    if (!animating) {
      animating = true;
      requestAnimationFrame(tickParticles);
    }
    setTimeout(() => renderScene(curKey, true), 280);
  }

  runBtn.addEventListener('click', vaporize);
  for (const tab of tabs) {
    tab.addEventListener('click', () => {
      for (const t of tabs) t.classList.toggle('active', t === tab);
      renderScene(tab.dataset.scene || 'slop', false);
    });
  }
  window.addEventListener('resize', resizeCanvas);
  renderScene('slop', false);
})();

// 3. INTERACTIVE PHYSICS DEPENDENCY GRAPH CANVAS (DRAG NODES + REAL SCC SHOCKWAVE!)
(() => {
  const shell = document.getElementById('graph-shell');
  const canvas = document.getElementById('graph-canvas');
  const toggleBtn = document.getElementById('graph-toggle');
  const shakeBtn = document.getElementById('graph-shake');
  const pill = document.getElementById('g-pill');
  const text = document.getElementById('g-text');
  if (!shell || !canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  let w = 800;
  let h = 360;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);

  const nodes = [
    { id: 'cli', x: 0.12, y: 0.28, vx: 0, vy: 0 },
    { id: 'api', x: 0.14, y: 0.68, vx: 0, vy: 0 },
    { id: 'auth', x: 0.36, y: 0.30, vx: 0, vy: 0 },
    { id: 'billing', x: 0.56, y: 0.24, vx: 0, vy: 0 },
    { id: 'users', x: 0.52, y: 0.72, vx: 0, vy: 0 },
    { id: 'domain', x: 0.76, y: 0.48, vx: 0, vy: 0 },
    { id: 'config', x: 0.32, y: 0.78, vx: 0, vy: 0 },
    { id: 'db', x: 0.88, y: 0.70, vx: 0, vy: 0 },
  ];
  const nodeMap = Object.fromEntries(nodes.map((n) => [n.id, n]));

  let hasBackEdge = true;
  const baseEdges = [
    ['cli', 'api'],
    ['cli', 'config'],
    ['api', 'auth'],
    ['api', 'config'],
    ['auth', 'billing'],
    ['billing', 'users'],
    ['billing', 'domain'],
    ['users', 'domain'],
    ['domain', 'db'],
  ];

  function resize() {
    const r = canvas.getBoundingClientRect();
    w = r.width;
    h = r.height;
    canvas.width = Math.max(1, Math.floor(w * dpr));
    canvas.height = Math.max(1, Math.floor(h * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  resize();
  window.addEventListener('resize', resize);

  // Convert normalized initial positions to px once
  for (const n of nodes) {
    n.px = n.x * w;
    n.py = n.y * h;
  }

  let dragNode = null;
  let pulse = 0;

  function syncHud() {
    shell.dataset.cycle = hasBackEdge ? 'true' : 'false';
    if (pill) pill.textContent = hasBackEdge ? 'CYCLE DETECTED' : 'DAG CLEAN';
    if (text) {
      text.innerHTML = hasBackEdge
        ? '<code>structure/no-module-cycles</code> — auth → billing → users → auth (1.2 ms)'
        : '<code>structure/no-module-cycles</code> — 0 cycles across 8 crates (0.8 ms)';
    }
    if (toggleBtn) toggleBtn.textContent = hasBackEdge ? 'Break cycle' : 'Inject cycle';
  }
  syncHud();

  if (toggleBtn) {
    toggleBtn.addEventListener('click', () => {
      hasBackEdge = !hasBackEdge;
      syncHud();
    });
  }
  if (shakeBtn) {
    shakeBtn.addEventListener('click', () => {
      for (const n of nodes) {
        n.vx += (Math.random() - 0.5) * 14;
        n.vy += (Math.random() - 0.5) * 14;
      }
    });
  }

  function pointerPos(e) {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }
  canvas.addEventListener('pointerdown', (e) => {
    const p = pointerPos(e);
    for (const n of nodes) {
      if (Math.hypot(n.px - p.x, n.py - p.y) < 34) {
        dragNode = n;
        canvas.setPointerCapture(e.pointerId);
        return;
      }
    }
    // Clicking near the users -> auth midpoint toggles the back-edge!
    const u = nodeMap.users;
    const a = nodeMap.auth;
    const mx = (u.px + a.px) / 2;
    const my = (u.py + a.py) / 2;
    if (Math.hypot(mx - p.x, my - p.y) < 42) {
      hasBackEdge = !hasBackEdge;
      syncHud();
    }
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!dragNode) return;
    const p = pointerPos(e);
    dragNode.px = Math.max(48, Math.min(w - 48, p.x));
    dragNode.py = Math.max(36, Math.min(h - 36, p.y));
    dragNode.vx = 0;
    dragNode.vy = 0;
  });
  function stopDrag() { dragNode = null; }
  canvas.addEventListener('pointerup', stopDrag);
  canvas.addEventListener('pointercancel', stopDrag);

  const cycleNodes = new Set(['auth', 'billing', 'users']);
  const cycleEdgeSet = new Set(['auth->billing', 'billing->users', 'users->auth']);

  function drawArrow(ax, ay, bx, by, hot, t) {
    const dx = bx - ax;
    const dy = by - ay;
    const len = Math.hypot(dx, dy) || 1;
    const ux = dx / len;
    const uy = dy / len;
    const sx = ax + ux * 32;
    const sy = ay + uy * 20;
    const ex = bx - ux * 36;
    const ey = by - uy * 22;

    ctx.strokeStyle = hot ? 'rgba(224, 96, 43, 0.85)' : 'rgba(148, 163, 184, 0.28)';
    ctx.lineWidth = hot ? 2.2 : 1.3;
    ctx.beginPath();
    ctx.moveTo(sx, sy);
    ctx.lineTo(ex, ey);
    ctx.stroke();

    // Traveling shockwave spark along cycle edges!
    if (hot) {
      const k = (t % 1 + 1) % 1;
      const px = sx + (ex - sx) * k;
      const py = sy + (ey - sy) * k;
      ctx.fillStyle = '#fde68a';
      ctx.beginPath();
      ctx.arc(px, py, 3.2, 0, Math.PI * 2);
      ctx.fill();
    }

    // Arrowhead
    const ang = Math.atan2(ey - sy, ex - sx);
    ctx.fillStyle = hot ? '#fb923c' : 'rgba(148, 163, 184, 0.45)';
    ctx.beginPath();
    ctx.moveTo(ex, ey);
    ctx.lineTo(ex - 8 * Math.cos(ang - 0.42), ey - 8 * Math.sin(ang - 0.42));
    ctx.lineTo(ex - 8 * Math.cos(ang + 0.42), ey - 8 * Math.sin(ang + 0.42));
    ctx.closePath();
    ctx.fill();
  }

  function frame() {
    // Gentle spring return toward home + pairwise repulsion
    for (const n of nodes) {
      if (n === dragNode) continue;
      const hx = n.x * w;
      const hy = n.y * h;
      n.vx = (n.vx + (hx - n.px) * 0.012) * 0.88;
      n.vy = (n.vy + (hy - n.py) * 0.012) * 0.88;
      n.px += n.vx;
      n.py += n.vy;
    }

    ctx.clearRect(0, 0, w, h);

    // Subtle dot matrix
    ctx.fillStyle = 'rgba(255, 255, 255, 0.06)';
    for (let x = 20; x < w; x += 28) {
      for (let y = 20; y < h; y += 28) {
        ctx.fillRect(x, y, 1.2, 1.2);
      }
    }

    const edges = hasBackEdge ? [...baseEdges, ['users', 'auth']] : baseEdges;
    for (const [a, b] of edges) {
      const hot = hasBackEdge && cycleEdgeSet.has(`${a}->${b}`);
      drawArrow(nodeMap[a].px, nodeMap[a].py, nodeMap[b].px, nodeMap[b].py, hot, pulse);
    }

    for (const n of nodes) {
      const hot = hasBackEdge && cycleNodes.has(n.id);
      const bw = 74;
      const bh = 32;
      const rx = n.px - bw / 2;
      const ry = n.py - bh / 2;

      if (hot) {
        ctx.shadowColor = 'rgba(224, 96, 43, 0.5)';
        ctx.shadowBlur = 18;
      } else {
        ctx.shadowBlur = 0;
      }

      ctx.fillStyle = hot ? '#26140f' : '#141821';
      ctx.strokeStyle = hot ? '#e0602b' : 'rgba(255, 255, 255, 0.16)';
      ctx.lineWidth = hot ? 1.8 : 1.1;
      ctx.beginPath();
      ctx.roundRect(rx, ry, bw, bh, 9);
      ctx.fill();
      ctx.stroke();
      ctx.shadowBlur = 0;

      ctx.fillStyle = hot ? '#ffd4c2' : '#e4e7ec';
      ctx.font = '600 12px ui-monospace, SFMono-Regular, Menlo, monospace';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(n.id, n.px, n.py + 0.5);
    }

    pulse += 0.015;
    requestAnimationFrame(frame);
  }
  frame();
})();

// 4. LIQUID-GLASS AST / DATALOG X-RAY LENS (smooth spring pointer tracking!)
(() => {
  const stage = document.getElementById('xray-stage');
  if (!stage) return;
  let tx = 0.34;
  let ty = 0.56;
  let cx = tx;
  let cy = ty;
  let hovering = false;
  let angle = 0;

  stage.addEventListener('pointerenter', () => { hovering = true; });
  stage.addEventListener('pointerleave', () => { hovering = false; });
  stage.addEventListener('pointermove', (e) => {
    const r = stage.getBoundingClientRect();
    tx = Math.max(0.06, Math.min(0.94, (e.clientX - r.left) / r.width));
    ty = Math.max(0.12, Math.min(0.88, (e.clientY - r.top) / r.height));
  });

  function loop() {
    if (!hovering) {
      angle += 0.01;
      tx = 0.34 + Math.cos(angle) * 0.16;
      ty = 0.54 + Math.sin(angle * 1.3) * 0.20;
    }
    cx += (tx - cx) * 0.16;
    cy += (ty - cy) * 0.16;
    stage.style.setProperty('--lx', `${(cx * 100).toFixed(2)}%`);
    stage.style.setProperty('--ly', `${(cy * 100).toFixed(2)}%`);
    requestAnimationFrame(loop);
  }
  loop();
})();

// 5. FLIP-animated 48-language benchmark reorder (A->Z <-> Fastest) + Expand All!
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

// 6. Spotlight hover on testimonial cards.
for (const card of document.querySelectorAll('.spot-card')) {
  card.addEventListener('pointermove', (e) => {
    const r = card.getBoundingClientRect();
    card.style.setProperty('--mx', `${(e.clientX - r.left).toFixed(0)}px`);
    card.style.setProperty('--my', `${(e.clientY - r.top).toFixed(0)}px`);
  });
}

// 7. Copy buttons.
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
