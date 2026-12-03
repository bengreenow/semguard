// Copy buttons (onboarding prompt and install commands).
for (const button of document.querySelectorAll('[data-copy]')) {
  const toast = button.parentElement.querySelector('.copy-toast');
  let timer;
  button.addEventListener('click', async () => {
    const text = button.dataset.copy;
    let copied = false;
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
    } catch {
      const field = Object.assign(document.createElement('textarea'), { value: text });
      field.style.cssText = 'position:fixed;left:-9999px;opacity:0';
      document.body.append(field);
      field.select();
      copied = document.execCommand('copy');
      field.remove();
    }
    toast.textContent = copied
      ? (button.dataset.toast || 'Copied')
      : 'Couldn’t copy. Please try again.';
    toast.hidden = false;
    clearTimeout(timer);
    timer = setTimeout(() => (toast.hidden = true), 2500);
  });
}

// Real agent sessions composite: hover/legend brings a window forward; clicking a window opens the lightbox.
const windows = [...document.querySelectorAll('.window')];
const legendButtons = [...document.querySelectorAll('.legend [data-shot]')];
const lightbox = document.querySelector('.lightbox');
const lbImg = lightbox?.querySelector('.lightbox-img');
const lbLogo = lightbox?.querySelector('.lightbox-logo');
const lbTitle = lightbox?.querySelector('.lightbox-title span');
const lbCaption = lightbox?.querySelector('.lightbox-caption');
let lbIndex = 0;

function bringFront(name) {
  for (const w of windows) w.classList.toggle('front', w.dataset.shot === name);
  for (const l of legendButtons) l.setAttribute('aria-pressed', String(l.dataset.shot === name));
}

function showLightbox(index) {
  if (!lightbox || !windows.length) return;
  lbIndex = (index + windows.length) % windows.length;
  const w = windows[lbIndex];
  const img = w.querySelector('img');
  if (lbImg && img) {
    lbImg.src = img.src;
    lbImg.alt = img.alt;
  }
  if (lbLogo) lbLogo.src = `/logos/${w.dataset.agent}.svg`;
  if (lbTitle) lbTitle.textContent = w.dataset.name || '';
  if (lbCaption) lbCaption.textContent = w.dataset.caption || '';
  bringFront(w.dataset.shot);
  if (!lightbox.open) lightbox.showModal();
}

for (const [i, w] of windows.entries()) {
  w.addEventListener('mouseenter', () => bringFront(w.dataset.shot));
  w.addEventListener('click', () => showLightbox(i));
  w.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      showLightbox(i);
    }
  });
}
for (const l of legendButtons) {
  l.addEventListener('mouseenter', () => bringFront(l.dataset.shot));
  l.addEventListener('click', () => {
    const idx = windows.findIndex((w) => w.dataset.shot === l.dataset.shot);
    if (idx !== -1) showLightbox(idx);
  });
}

if (lightbox) {
  lightbox.querySelector('.lightbox-close')?.addEventListener('click', () => lightbox.close());
  for (const btn of lightbox.querySelectorAll('[data-lb-nav]')) {
    btn.addEventListener('click', () => showLightbox(lbIndex + Number(btn.dataset.lbNav)));
  }
  lightbox.addEventListener('click', (e) => {
    if (e.target === lightbox) lightbox.close();
  });
  lightbox.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowRight') showLightbox(lbIndex + 1);
    else if (e.key === 'ArrowLeft') showLightbox(lbIndex - 1);
  });
}

// Marquees (4-row language wall + testimonials): gentle auto-drift that pauses on hover/drag/swipe.
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
for (const marquee of document.querySelectorAll('[data-marquee]')) {
  const firstGroup = marquee.querySelector('.marquee-group');
  if (!firstGroup) continue;
  const speed = Number(marquee.dataset.speed) || 28;
  const dir = Number(marquee.dataset.dir) === -1 ? -1 : 1;
  let auto = !reducedMotion;
  let hovered = false;
  let pointerDown = false;
  let dragging = false;
  let startX = 0;
  let startScroll = 0;
  let carry = 0;
  let last = 0;

  function halfWidth() {
    return firstGroup.getBoundingClientRect().width;
  }

  function wrap() {
    const half = halfWidth();
    if (half <= 0) return;
    if (marquee.scrollLeft >= half) marquee.scrollLeft -= half;
    else if (marquee.scrollLeft <= 0) marquee.scrollLeft += half;
  }

  // Start reverse-direction marquees mid-track so scrolling left never hits 0 on frame 1.
  if (dir < 0) {
    requestAnimationFrame(() => {
      const half = halfWidth();
      if (half > 0) marquee.scrollLeft = Math.floor(half * 0.5);
    });
  }

  function stopAuto() {
    auto = false;
    const half = halfWidth();
    if (half > 0 && marquee.scrollLeft <= 2) marquee.scrollLeft += half;
  }

  marquee.addEventListener('touchstart', stopAuto, { passive: true });
  marquee.addEventListener('wheel', (e) => {
    if (Math.abs(e.deltaX) > 2) stopAuto();
  }, { passive: true });
  marquee.addEventListener('mouseenter', () => { hovered = true; });
  marquee.addEventListener('mouseleave', () => { hovered = false; });
  marquee.addEventListener('focusin', stopAuto);

  marquee.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'touch' || e.button !== 0) return;
    pointerDown = true;
    dragging = false;
    startX = e.clientX;
    startScroll = marquee.scrollLeft;
  });
  marquee.addEventListener('pointermove', (e) => {
    if (!pointerDown) return;
    const dx = e.clientX - startX;
    if (!dragging && Math.abs(dx) > 5) {
      stopAuto();
      dragging = true;
      marquee.classList.add('dragging');
      marquee.setPointerCapture(e.pointerId);
    }
    if (!dragging) return;
    marquee.scrollLeft = startScroll - dx;
    wrap();
  });
  function endDrag(e) {
    if (!pointerDown) return;
    pointerDown = false;
    if (!dragging) return;
    dragging = false;
    marquee.classList.remove('dragging');
    if (marquee.hasPointerCapture?.(e.pointerId)) marquee.releasePointerCapture(e.pointerId);
  }
  marquee.addEventListener('pointerup', endDrag);
  marquee.addEventListener('pointercancel', endDrag);
  marquee.addEventListener('scroll', () => {
    if (!auto) wrap();
  }, { passive: true });

  function tick(now) {
    if (last && auto && !hovered && !dragging) {
      const dt = Math.min(0.05, (now - last) / 1000);
      carry += speed * dt;
      if (carry >= 1) {
        const px = Math.floor(carry);
        carry -= px;
        marquee.scrollLeft += px * dir;
        wrap();
      }
    }
    last = now;
    if (auto) requestAnimationFrame(tick);
  }
  if (auto) requestAnimationFrame(tick);
}

// Step 4 agent switcher inside "A rule, in an agent's turn".
const agentPicks = [...document.querySelectorAll('.agent-pick')];
const agentPreview = document.querySelector('.agent-preview');
const agentPreviewImg = agentPreview?.querySelector('img');
const agentPreviewCap = document.querySelector('.agent-preview-cap');
for (const btn of agentPicks) {
  btn.addEventListener('click', () => {
    const file = btn.dataset.agentPick;
    for (const b of agentPicks) b.setAttribute('aria-pressed', String(b === btn));
    const win = windows.find((w) => w.dataset.shot === file);
    if (agentPreviewImg && win) {
      agentPreviewImg.src = `/shots/${file}.webp`;
      agentPreviewImg.alt = win.dataset.caption || '';
    }
    if (agentPreview && file) agentPreview.dataset.openShot = file;
    if (agentPreviewCap && win) agentPreviewCap.textContent = win.dataset.caption || '';
  });
}
agentPreview?.addEventListener('click', () => {
  const file = agentPreview.dataset.openShot;
  const idx = windows.findIndex((w) => w.dataset.shot === file);
  if (idx !== -1) showLightbox(idx);
});

// The steps beside the window: each shows its session. Arrow keys move between them.
const tabs = [...document.querySelectorAll('.steps [role="tab"]')];
function show(tab) {
  for (const t of tabs) {
    const on = t === tab;
    t.setAttribute('aria-selected', String(on));
    t.tabIndex = on ? 0 : -1;
    document.getElementById(t.getAttribute('aria-controls')).hidden = !on;
  }
}
for (const tab of tabs) {
  tab.addEventListener('click', () => show(tab));
  tab.addEventListener('keydown', (e) => {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const next = tabs[(tabs.indexOf(tab) + step + tabs.length) % tabs.length];
    show(next);
    next.focus();
  });
}
