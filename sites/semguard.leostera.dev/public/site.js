// Copy buttons (onboarding prompt).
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

// Instant language / tool filter for the benchmark table.
const filterInput = document.getElementById('lang-filter');
const rows = [...document.querySelectorAll('#bench-rows .tc-row')];
const emptyMsg = document.getElementById('bench-empty');
if (filterInput && rows.length) {
  filterInput.addEventListener('input', () => {
    const q = filterInput.value.trim().toLowerCase();
    let shown = 0;
    for (const row of rows) {
      const match = !q || (row.dataset.search || '').includes(q);
      row.hidden = !match;
      if (match) shown += 1;
    }
    if (emptyMsg) emptyMsg.hidden = shown > 0;
  });
}

// Horizontal strips (testimonials): static by default, click-and-drag scrollable.
for (const strip of document.querySelectorAll('[data-drag-scroll]')) {
  let pointerDown = false;
  let dragging = false;
  let startX = 0;
  let startScroll = 0;

  strip.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'touch' || e.button !== 0) return;
    pointerDown = true;
    dragging = false;
    startX = e.clientX;
    startScroll = strip.scrollLeft;
  });
  strip.addEventListener('pointermove', (e) => {
    if (!pointerDown) return;
    const dx = e.clientX - startX;
    if (!dragging && Math.abs(dx) > 5) {
      dragging = true;
      strip.classList.add('dragging');
      strip.setPointerCapture(e.pointerId);
    }
    if (!dragging) return;
    strip.scrollLeft = startScroll - dx;
  });
  function endDrag(e) {
    if (!pointerDown) return;
    pointerDown = false;
    if (!dragging) return;
    dragging = false;
    strip.classList.remove('dragging');
    if (strip.hasPointerCapture?.(e.pointerId)) strip.releasePointerCapture(e.pointerId);
  }
  strip.addEventListener('pointerup', endDrag);
  strip.addEventListener('pointercancel', endDrag);
}
