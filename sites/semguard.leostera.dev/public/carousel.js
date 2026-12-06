// Keep one keyboard-accessible set. Its visual neighbours make scrolling wrap.
const rail = document.querySelector('.rule-grid');
const cards = [...rail.children];
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
function copies() {
  return cards.map(card => {
    const copy = card.cloneNode(true);
    copy.setAttribute('aria-hidden', 'true');
    for (const link of copy.querySelectorAll('a')) link.tabIndex = -1;
    return copy;
  });
}
rail.prepend(...copies());
rail.append(...copies());
let period = 0;
function resize() {
  const fraction = period ? (rail.scrollLeft % period) / period : 0;
  period = cards[0].offsetLeft - rail.children[0].offsetLeft;
  rail.scrollLeft = period * (1 + fraction);
}
new ResizeObserver(resize).observe(rail);
resize();
rail.addEventListener('scroll', () => {
  if (!period || rail.contains(document.activeElement) && document.activeElement !== rail) return;
  if (rail.scrollLeft < period * .5) rail.scrollLeft += period;
  else if (rail.scrollLeft >= period * 1.75) rail.scrollLeft -= period;
}, {passive:true});

let until = 0;
function wait() { until = performance.now() + 2200; }
function step(direction) {
  wait();
  rail.scrollBy({left: direction * (cards[1].offsetLeft - cards[0].offsetLeft),
    behavior: reduced.matches ? 'instant' : 'smooth'});
}
document.querySelector('#back').onclick = () => step(-1);
document.querySelector('#forward').onclick = () => step(1);
rail.addEventListener('keydown', e => {
  if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
  e.preventDefault();
  step(e.key === 'ArrowLeft' ? -1 : 1);
});
let held = false;
rail.addEventListener('wheel', wait, {passive:true});
rail.addEventListener('pointerdown', () => held = true);
for (const event of ['pointerup','pointercancel','blur']) {
  window.addEventListener(event, () => { held = false; wait(); });
}
let visible = false, frame = 0, last = 0, carry = 0;
function tick(time) {
  frame = 0;
  if (!visible || reduced.matches || document.hidden) return;
  if (!held && time > until && !rail.matches(':hover,:focus-within')) {
    carry += Math.min(50,time-last) * .023;
    const pixels = Math.floor(carry);
    carry -= pixels;
    rail.scrollLeft += pixels;
  }
  last = time;
  frame = requestAnimationFrame(tick);
}
function resume() { if (!frame) frame = requestAnimationFrame(tick); }
new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; resume(); }).observe(rail);
document.addEventListener('visibilitychange', resume);
reduced.addEventListener('change', resume);
