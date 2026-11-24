// Onboard your agent: copy the prompt, and say so.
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
    toast.textContent = copied ? 'Prompt copied: paste it into your agent' : 'Couldn’t copy. Please try again.';
    toast.hidden = false;
    clearTimeout(timer);
    timer = setTimeout(() => (toast.hidden = true), 3000);
  });
}

// The composite: bring a window to the front from it or its line in the legend.
const windows = document.querySelectorAll('.window');
const lines = document.querySelectorAll('.legend [data-shot]');
function front(name) {
  for (const w of windows) w.classList.toggle('front', w.dataset.shot === name);
  for (const l of lines) l.setAttribute('aria-pressed', String(l.dataset.shot === name));
}
for (const el of [...windows, ...lines]) {
  el.addEventListener('click', () => front(el.dataset.shot));
  el.addEventListener('mouseenter', () => front(el.dataset.shot));
}
