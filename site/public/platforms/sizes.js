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
const depth = document.querySelector('#depth');
const copy = {
  all: 'Drag to assemble the clock. Select a layer to see how Inuit paints one <code>.inui</code> screen.',
  sun: 'One gradient fills a 144-point circle, from pale orange at the top to red at the bottom.',
  water: 'One rectangle hides the bottom of the sun. Five more reflect it, each 48 points shorter.',
  clock: 'Inuit draws 16 glyphs in Geist, at 80 points for the time and 20 for the caption.',
};
let animation, drag;
function inspect(part, animate = false) {
  cancelAnimationFrame(animation);
  screen.classList.remove('rising');
  screen.classList.toggle('choosing', animate);
  if (part === screen.dataset.part) return;
  screen.dataset.part = part;
  description.innerHTML = copy[part];
  for (const button of layers.children) button.setAttribute('aria-pressed', button.dataset.part === part);
}
function separate(value) {
  depth.value = value;
  screen.style.setProperty('--depth', depth.valueAsNumber / 100);
}
for (const button of layers.children) button.onclick = event => inspect(button.dataset.part, !!event.detail);
layers.hidden = replay.hidden = depth.parentElement.hidden = false;
depth.oninput = () => {
  inspect('all');
  separate(depth.value);
};
stage.onpointerdown = event => {
  if (!event.isPrimary || event.button !== 0 || stage.classList.contains('resizing')) return;
  stage.setPointerCapture(event.pointerId);
  drag = {x: event.clientX, y: event.clientY, start: depth.valueAsNumber, layer: event.target.dataset.layer};
};
stage.onpointermove = event => {
  if (!event.isPrimary || !drag || !stage.hasPointerCapture(event.pointerId)) return;
  const dx = event.clientX - drag.x, dy = drag.y - event.clientY;
  if (!drag.axis) {
    if (Math.max(Math.abs(dx), Math.abs(dy)) < 4) return;
    drag.axis = event.pointerType === 'touch' || Math.abs(dx) > Math.abs(dy) ? 'x' : 'y';
    inspect('all');
  }
  separate(drag.start + (drag.axis === 'x' ? dx : dy) * 200 / screen.clientWidth);
};
stage.onpointerup = event => {
  if (!event.isPrimary || !drag || drag.axis) return;
  if (screen.dataset.part !== 'all') inspect('all', true);
  else if (drag.start > 75 && drag.layer) inspect(drag.layer, true);
};
stage.onlostpointercapture = () => { drag = null; };

replay.onclick = () => {
  inspect('all');
  separate(0);
  screen.getBoundingClientRect();
  screen.classList.add('rising');
  const start = performance.now() + 860;
  function unfold(now) {
    const t = Math.min(1, Math.max(0, (now - start) / 1030));
    separate(100 * t * t * (3 - 2 * t));
    if (t < 1) animation = requestAnimationFrame(unfold);
    else screen.classList.remove('rising');
  }
  animation = requestAnimationFrame(unfold);
};
inspect('all');
separate(reduce.matches ? 100 : 0);
const entrance = new IntersectionObserver(([entry]) => {
  if (entry.intersectionRatio < .6) return;
  entrance.disconnect();
  if (reduce.matches || drag || depth.valueAsNumber || screen.dataset.part !== 'all') return;
  if (stage.classList.contains('resizing')) separate(100);
  else replay.click();
}, {threshold: .6});
entrance.observe(stage);
reduce.addEventListener('change', () => {
  if (screen.classList.contains('rising')) {
    inspect('all');
    separate(100);
  }
  switchSurface();
});

// Reserve the final height before navigating to a fragment below the controls.
controls.style.visibility = 'hidden';
controls.hidden = false;
caption.hidden = true;
const phones = document.querySelector('#phones');
// Opening the details re-centers this panel. Expand before the browser scrolls.
document.querySelector('a[href="#phones"]').onclick = () => { phones.open = true; };
function phoneLink() {
  if (location.hash === '#phones') phones.open = true;
}
phoneLink();
addEventListener('hashchange', phoneLink);

// The drawing stays in place while the two chapters pass it.
const platforms = document.querySelector('#platforms');
const next = document.querySelector('#inside a');
function switchSurface() {
  const top = platforms.getBoundingClientRect().top;
  const margin = parseFloat(getComputedStyle(platforms).scrollMarginTop);
  const middle = (innerHeight + margin) / 2;
  const inPlatforms = top < middle;
  if (!reduce.matches) screen.classList.remove('choosing');
  const remaining = (top - middle) / Math.max(1, (innerHeight - margin) * .38);
  screen.style.setProperty('--remaining', reduce.matches ? Number(!inPlatforms) : Math.max(0, Math.min(1, remaining)));
  if (inPlatforms && screen.dataset.part !== 'all') inspect('all');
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

  // Leave the native print in place until the visitor approaches this scene.
  const prepare = new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) return;
    prepare.disconnect();
    const address = resize(760, 300, true);
    if (!address) return;
    const bytes = 1520 * 600 * 4;
    [...screen.children].forEach((sheet, i) => {
      const plane = document.createElement('canvas');
      plane.width = 1520;
      plane.height = 600;
      const pixels = new Uint8ClampedArray(memory.buffer, address + i * bytes, bytes);
      plane.getContext('2d').putImageData(new ImageData(pixels, 1520, 600), 0, 0);
      sheet.replaceChildren(plane);
    });
  }, {rootMargin: '100% 0px'});
  prepare.observe(stage);

  function draw(w, h) {
    const address = resize(w, h, false);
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
