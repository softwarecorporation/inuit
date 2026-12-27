import {bindField} from './field.js';

const $ = selector => document.querySelector(selector);
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
const screen = $('#screen');
const separate = $('#separate');
const buttons = document.querySelectorAll('#layout figcaption button');
const layers = screen.querySelectorAll('[data-layer]');
const wires = screen.querySelectorAll('.wires path');
buttons.forEach((button, i) => {
  const bounds = $(`#${layers[i].dataset.layer} rect`).cloneNode();
  layers[i].append(bounds);
  layers[i].onclick = () => button.click();
  button.onclick = () => {
    layers.forEach((layer, j) => {
      buttons[j].setAttribute('aria-pressed', i === j);
      layer.classList.toggle('selected', i === j);
      wires[j].classList.toggle('selected', i === j);
    });
    $('output').value = `${bounds.getAttribute('width')} × ${bounds.getAttribute('height')} pt`;
  };
});
wires[0].classList.add('selected');

function split(open) {
  screen.classList.toggle('split', open);
  separate.setAttribute('aria-expanded', open);
  separate.textContent = open ? 'Reassemble' : 'Separate layers';
}
const entrance = new IntersectionObserver(([entry]) => {
  if (entry.intersectionRatio < 0.6) return;
  entrance.disconnect();
  if (!reduce.matches) split(true);
}, {threshold: 0.6});
entrance.observe(screen);
separate.onclick = () => {
  entrance.disconnect();
  split(!screen.classList.contains('split'));
};

// Keep links to the original scrolling scenes working.
const scene = location.hash.slice(1);
if (['intro', 'wave', 'beat'].includes(scene)) location.replace('/demos/#' + scene);
else if (['speed', 'engines'].includes(scene)) location.replace('/benchmarks/#' + scene);
else {
  const next = $('header .down');
  try {
    if (window.WebAssembly?.instantiateStreaming) {
      const {instance} = await WebAssembly.instantiateStreaming(fetch('/field.wasm'));
      showSnow(instance.exports);
      next.href = '#motion';
      next.firstChild.data = 'Unfold the igloo ';
    }
  } catch {
    // The poster and the native inspector still work without WebAssembly.
    $('.drawing img').style.visibility = '';
    $('canvas').hidden = $('.drawing figcaption').hidden = $('#motion').hidden = true;
  }
  next.style.visibility = 'visible';
}

function showSnow(inuit) {
  const canvas = $('canvas');
  const poster = $('.drawing img');
  const story = $('.story');
  const pause = $('#pause');
  let reduced = reduce.matches, paused = reduced, inStory = true, pending = false;
  let time = 0, last = 0, settle = 0, blend = 0, wake;
  const {layout, present} = bindField(canvas, poster, (x = -1000, y = -1000, down = false) => {
    inuit.pointer(x, y, down);
    settle = performance.now() + 900;
    requestFrame();
  });

  function requestFrame() {
    clearTimeout(wake);
    if (document.hidden) last = 0;
    if (pending || document.hidden) return;
    pending = true;
    requestAnimationFrame(draw);
  }

  function draw(now) {
    pending = false;
    if (document.hidden) return;
    const dt = last ? (now - last) / 1000 : 0;
    last = now;
    if (!paused && inStory) time += dt;
    const stage = reduced && paused ? Math.round(blend) : blend;
    present(inuit.memory, inuit.snow(stage, time, Math.min(dt, .04), paused));
    if (paused) return;
    // The gust is clear of the igloo after 3.2 seconds. Sleep until the next one.
    if (now < settle || (inStory && (time % 8 < 3.2 || blend > 0))) requestFrame();
    else if (inStory) wake = setTimeout(requestFrame, (8 - time % 8) * 1000);
  }

  function sync() {
    const r = story.getBoundingClientRect();
    inStory = r.bottom > 0;
    const t = Math.max(0, Math.min(1, (-r.top / Math.max(1, r.height - innerHeight) - .08) / .84));
    blend = t * t * (3 - 2 * t);
    layout(inuit, 'nav a, h1, h2, p, .actions, .drawing figcaption > *, #layout figcaption, .down');
    requestFrame();
  }

  function setPaused(value) {
    paused = value;
    last = 0;
    pause.dataset.paused = paused;
    pause.querySelector('span').textContent = paused ? 'Play' : 'Pause';
    requestFrame();
  }

  $('#motion h2 span').textContent = inuit.snow_points().toLocaleString('en-US');
  $('.drawing figcaption').hidden = $('#motion').hidden = false;
  if (['motion', 'layout', 'results'].includes(scene)) $('#' + scene).scrollIntoView({behavior: 'instant'});
  sync();
  present(inuit.memory, inuit.snow(blend, 0, 0, paused));
  poster.style.visibility = 'hidden';
  canvas.hidden = false;
  $('#night').onclick = event => {
    const night = document.body.classList.toggle('night');
    event.currentTarget.setAttribute('aria-pressed', night);
  };
  pause.onclick = () => setPaused(!paused);
  reduce.onchange = event => {
    reduced = event.matches;
    setPaused(reduced);
  };
  addEventListener('scroll', sync, {passive: true});
  addEventListener('resize', sync);
  document.fonts.ready.then(sync);
  document.addEventListener('visibilitychange', sync);
  setPaused(paused);
}
