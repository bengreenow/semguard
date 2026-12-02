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

// Install method switcher (cargo / npm / curl).
const installTabs = [...document.querySelectorAll('.install-tab')];
const installCmd = document.querySelector('.install-cmd');
const installCopy = document.querySelector('.install-copy');
for (const tab of installTabs) {
  tab.addEventListener('click', () => {
    for (const t of installTabs) t.setAttribute('aria-pressed', String(t === tab));
    const cmd = tab.dataset.installCmd;
    if (installCmd) installCmd.textContent = cmd;
    if (installCopy) installCopy.dataset.copy = cmd;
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
