const root = document.documentElement;
const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

// The bar gets a backdrop once the page scrolls.
const nav = document.getElementById('nav');
const onScroll = () => nav.classList.toggle('solid', scrollY > 30 || document.body.classList.contains('page'));
addEventListener('scroll', onScroll, { passive: true });
onScroll();

// Blocks ease in once they are on screen (checked on load and on scroll, so the top of the page never waits).
const items = [...document.querySelectorAll('.rv')];
let shown = 0;
const reveal = () => {
  if (shown >= items.length) return;
  for (const e of items) {
    if (e.classList.contains('in')) continue;
    const r = e.getBoundingClientRect();
    if (reduced || r.top < innerHeight * 0.92) { e.style.transitionDelay = (shown % 4) * 70 + 'ms'; e.classList.add('in'); shown++; }
  }
};
addEventListener('scroll', reveal, { passive: true });
addEventListener('resize', reveal);
reveal(); setTimeout(reveal, 250);

// The promo plays only while it is visible; with reduced motion it stays paused with controls.
const v = document.getElementById('promo');
if (v) {
  if (reduced) { v.removeAttribute('autoplay'); v.pause(); v.controls = true; }
  else if ('IntersectionObserver' in window) new IntersectionObserver(([e]) => e.isIntersecting ? v.play().catch(() => {}) : v.pause(), { threshold: .25 }).observe(v);
}

// Features carousel: arrows, dots and keyboard follow the scroll position.
const car = document.getElementById('car');
if (car) {
  const slides = [...car.children], dots = document.getElementById('dots');
  slides.forEach(() => dots.append(document.createElement('i')));
  const step = () => slides[0].getBoundingClientRect().width + 16;
  const paint = () => { const i = Math.round(car.scrollLeft / step()); [...dots.children].forEach((d, k) => d.classList.toggle('on', k === i)); };
  document.getElementById('prev').addEventListener('click', () => car.scrollBy({ left: -step(), behavior: 'smooth' }));
  document.getElementById('next').addEventListener('click', () => car.scrollBy({ left: step(), behavior: 'smooth' }));
  car.addEventListener('scroll', paint, { passive: true });
  car.addEventListener('keydown', e => { if (e.key === 'ArrowRight') car.scrollBy({ left: step(), behavior: 'smooth' }); if (e.key === 'ArrowLeft') car.scrollBy({ left: -step(), behavior: 'smooth' }); });
  paint();
}

// FAQ: one answer open at a time (the name attribute does this too; this covers older browsers).
const faq = [...document.querySelectorAll('.faqbox details')];
faq.forEach(d => d.addEventListener('toggle', () => { if (d.open) faq.forEach(o => { if (o !== d) o.open = false; }); }));
