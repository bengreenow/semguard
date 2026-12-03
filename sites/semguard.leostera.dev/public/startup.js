// 1. Live animated graph-wave constellation canvas in the obsidian hero (LangChain-style).
(() => {
  const canvas = document.getElementById('graph-wave');
  if (!canvas) return;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

  let w = 0;
  let h = 0;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);

  function resize() {
    const rect = canvas.getBoundingClientRect();
    w = rect.width;
    h = rect.height;
    canvas.width = Math.max(1, Math.floor(w * dpr));
    canvas.height = Math.max(1, Math.floor(h * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }
  resize();
  window.addEventListener('resize', resize);

  const cols = 44;
  const rows = 14;
  let t = 0;

  function draw() {
    ctx.clearRect(0, 0, w, h);
    const pts = [];
    for (let r = 0; r < rows; r++) {
      const rv = (r / (rows - 1)) * 2 - 1;
      for (let c = 0; c < cols; c++) {
        const cv = c / (cols - 1);
        const x = cv * w;
        // Pinch wave near x=0.58 then flare into an orbital graph dome on the right
        const pinch = Math.sin((cv - 0.56) * Math.PI * 1.15);
        const wave = Math.sin(cv * 5.2 + t * 0.7 + r * 0.32) * 26;
        const spread = (32 + Math.abs(pinch) * 155) * rv;
        const y = h * 0.38 + spread + wave * (0.4 + Math.abs(pinch) * 0.6);
        const depth = 0.25 + 0.75 * (1 - Math.abs(rv) * 0.65);
        pts.push({ x, y, depth, r, c, cv });
      }
    }

    // Delicate graph edges on the right flare
    ctx.lineWidth = 0.7;
    for (let i = 0; i < pts.length; i++) {
      const p = pts[i];
      if (p.c + 1 < cols && p.cv > 0.42 && (p.r + p.c) % 3 === 0) {
        const q = pts[i + 1];
        const alpha = 0.08 * p.depth;
        ctx.strokeStyle = `rgba(245, 155, 115, ${alpha.toFixed(3)})`;
        ctx.beginPath();
        ctx.moveTo(p.x, p.y);
        ctx.lineTo(q.x, q.y);
        ctx.stroke();
      }
    }

    // Glowing graph nodes
    for (const p of pts) {
      const hot = p.cv > 0.55 && (p.r + p.c) % 7 === 0;
      const alpha = (hot ? 0.85 : 0.34) * p.depth;
      ctx.fillStyle = hot
        ? `rgba(224, 96, 43, ${alpha.toFixed(3)})`
        : `rgba(196, 212, 232, ${alpha.toFixed(3)})`;
      const rad = hot ? 2.1 : 1.35;
      ctx.beginPath();
      ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
      ctx.fill();
    }

    if (!reduced) {
      t += 0.012;
      requestAnimationFrame(draw);
    }
  }
  draw();
})();

// 2. Copy buttons (onboard prompt, install command).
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
    const label = btn.querySelector('.cli-copy');
    if (label) {
      const orig = label.textContent;
      label.textContent = ok ? 'Copied' : 'Error';
      clearTimeout(timer);
      timer = setTimeout(() => { label.textContent = orig; }, 1800);
    }
  });
}

// 3. Interactive Product UI Frame tabs (Findings / Module Graph / Datalog Rules).
const viewTitles = {
  findings: 'Whole-Program Findings',
  graph: 'Module Dependency Graph',
  rules: 'Custom Datalog Rules',
};
const navItems = [...document.querySelectorAll('.app-nav-item')];
const panes = [...document.querySelectorAll('.app-pane')];
const viewTitle = document.getElementById('app-view-title');
for (const item of navItems) {
  item.addEventListener('click', () => {
    const v = item.dataset.view;
    for (const n of navItems) {
      const on = n === item;
      n.classList.toggle('active', on);
      n.setAttribute('aria-selected', on ? 'true' : 'false');
    }
    for (const p of panes) {
      const on = p.dataset.pane === v;
      p.classList.toggle('active', on);
      p.hidden = !on;
    }
    if (viewTitle && v && viewTitles[v]) viewTitle.textContent = viewTitles[v];
  });
}

// 4. Expand / collapse all 48 languages in benchmark table.
const toggleBtn = document.getElementById('toggle-all-langs');
if (toggleBtn) {
  let expanded = false;
  const total = toggleBtn.dataset.total || '48';
  toggleBtn.addEventListener('click', () => {
    expanded = !expanded;
    for (const row of document.querySelectorAll('#sb-rows .sb-row.is-extra')) {
      row.hidden = !expanded;
    }
    toggleBtn.textContent = expanded ? 'Show top 12 languages' : `Show all ${total} languages`;
  });
}
