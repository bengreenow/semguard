// Copy buttons (onboard prompt, install command, agent commands).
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
    const label = btn.querySelector('.copy-tag, .cmd-copy');
    if (label) {
      const orig = label.textContent;
      label.textContent = ok ? 'Copied' : 'Error';
      clearTimeout(timer);
      timer = setTimeout(() => { label.textContent = orig; }, 1800);
    }
  });
}

// Agent / CI tabs.
const tabs = [...document.querySelectorAll('.ag-tab')];
const panels = [...document.querySelectorAll('.ag-panel')];
for (const tab of tabs) {
  tab.addEventListener('click', () => {
    const id = tab.dataset.tab;
    for (const t of tabs) {
      const active = t === tab;
      t.classList.toggle('active', active);
      t.setAttribute('aria-selected', active ? 'true' : 'false');
    }
    for (const p of panels) {
      const active = p.dataset.panel === id;
      p.classList.toggle('active', active);
      p.hidden = !active;
    }
  });
}

// Expand/collapse all 48 languages in benchmark table.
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
