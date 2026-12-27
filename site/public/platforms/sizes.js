const stage = document.querySelector('#stage');
const screen = document.querySelector('#screen');
const canvas = stage.querySelector('canvas');
const controls = document.querySelector('#controls');
const width = document.querySelector('#width');
const presets = document.querySelectorAll('.sizes button');
const caption = document.querySelector('#fallback');
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
const description = document.querySelector('#description');
const replay = document.querySelector('#replay');
const layers = document.querySelector('.layers');
const copy = {
  all: description.innerHTML,
  sun: 'A gradient fills a 144-point circle. A strip of night covers its lower edge to make the horizon.',
  water: 'Five strokes, each two points thick. Every reflection is 48 points shorter than the one above it.',
  clock: 'Inuit measures two lines of Geist and aligns their left edges. The time is 80 points, the caption 20.',
};
function inspect(part) {
  screen.classList.remove('rising');
  screen.dataset.part = part;
  description.innerHTML = copy[part];
  for (const button of layers.children) button.setAttribute('aria-pressed', button.dataset.part === part);
}
for (const button of layers.children) button.onclick = () => inspect(button.dataset.part);
layers.hidden = replay.hidden = false;
replay.onclick = () => {
  inspect('all');
  // Restart from the horizon even on a second press during the rise.
  screen.getBoundingClientRect();
  screen.classList.add('rising');
};
const entrance = new IntersectionObserver(([entry]) => {
  if (entry.intersectionRatio < .45) return;
  entrance.disconnect();
  if (!reduce.matches && !screen.dataset.part) screen.classList.add('rising');
}, {threshold: .45});
entrance.observe(screen);
reduce.addEventListener('change', () => screen.classList.remove('rising'));

// Reserve the final height before navigating to a fragment below the controls.
controls.style.visibility = 'hidden';
controls.hidden = false;
caption.hidden = true;
function phoneLink() {
  if (location.hash === '#phones') document.querySelector('#phones').open = true;
}
phoneLink();
addEventListener('hashchange', phoneLink);

// The drawing stays in place while the two chapters pass it.
const platforms = document.querySelector('#platforms');
const next = document.querySelector('#inside a');
function switchSurface() {
  const top = platforms.getBoundingClientRect().top;
  const inPlatforms = top < (innerHeight + parseFloat(getComputedStyle(platforms).scrollMarginTop)) / 2;
  if (canvas.hidden && inPlatforms && screen.dataset.part && screen.dataset.part !== 'all') inspect('all');
  const resizing = !canvas.hidden && inPlatforms;
  if (stage.classList.contains('resizing') === resizing) return;
  stage.classList.toggle('resizing', resizing);
  screen.setAttribute('aria-hidden', resizing);
  canvas.setAttribute('aria-hidden', !resizing);
}
addEventListener('scroll', switchSurface, {passive: true});
addEventListener('resize', switchSurface);

function fallback() {
  canvas.hidden = controls.hidden = true;
  caption.hidden = false;
  next.textContent = 'Supported devices ↓';
  switchSurface();
}

try {
  const {instance} = await WebAssembly.instantiateStreaming(fetch('/platforms/resize.wasm'));
  const {memory, resize} = instance.exports;
  const ctx = canvas.getContext('2d', {alpha: false});
  let frame;

  function draw(w, h) {
    const address = resize(w, h);
    if (!address) return fallback();
    canvas.width = w * 2;
    canvas.height = h * 2;
    canvas.style.width = `${w}px`;
    const rgba = new Uint8ClampedArray(memory.buffer, address, w * h * 16);
    ctx.putImageData(new ImageData(rgba, canvas.width, canvas.height), 0, 0);
    width.value = w;
    width.setAttribute('aria-valuetext', `${w} points, ${w < 640 ? 'stacked' : 'side by side'}`);
    controls.querySelector('output').value = `${w} × ${h} pt`;
    for (const button of presets) {
      button.setAttribute('aria-pressed', w === +button.dataset.width && h === +button.dataset.height);
    }
  }

  width.oninput = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => draw(width.valueAsNumber, canvas.height / 2));
  };
  for (const button of presets) button.onclick = () => {
    cancelAnimationFrame(frame);
    const fromW = canvas.width / 2, fromH = canvas.height / 2;
    const start = performance.now();
    function step(now) {
      const elapsed = Math.max(0, now - start);
      const t = reduce.matches ? 1 : 1 - Math.max(0, 1 - elapsed / 360) ** 3;
      draw(Math.round(fromW + (button.dataset.width - fromW) * t),
           Math.round(fromH + (button.dataset.height - fromH) * t));
      if (t < 1) frame = requestAnimationFrame(step);
    }
    frame = requestAnimationFrame(step);
  };
  canvas.hidden = false;
  controls.style.visibility = '';
  canvas.setAttribute('aria-hidden', 'true');
  next.textContent = 'Resize the screen ↓';
  draw(760, 300);
  switchSurface();
} catch {
  // Leave the native frame and template available without WebAssembly.
  fallback();
}
