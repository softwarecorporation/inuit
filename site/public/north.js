import {bindField} from './field.js';

const $ = selector => document.querySelector(selector);
const layers = document.querySelectorAll('#layout button');
const bounds = document.querySelectorAll('#layout rect');
layers.forEach((button, i) => {
  bounds[i].onclick = () => button.click();
  button.onclick = () => {
    layers.forEach((layer, j) => {
      layer.setAttribute('aria-pressed', i === j);
      bounds[j].style.visibility = i === j ? 'visible' : 'hidden';
    });
    $('output').value = `${bounds[i].getAttribute('width')} × ${bounds[i].getAttribute('height')} pt`;
  };
});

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
    $('.drawing img').hidden = false;
    $('canvas').hidden = $('.drawing figcaption').hidden = $('#motion').hidden = true;
  }
  next.style.visibility = 'visible';
}

function showSnow(inuit) {
  const canvas = $('canvas');
  const poster = $('.drawing img');
  const {width, height} = canvas;
  const story = $('.story');
  const pause = $('#pause');
  const reduce = matchMedia('(prefers-reduced-motion: reduce)');
  let reduced = reduce.matches, paused = reduced, visible = true, pending = false;
  let half = false;
  let time = 0, last = 0, settle = 0, blend = 0, wake;
  const present = bindField(canvas, (x = -1000, y = -1000, down = false) => {
    inuit.pointer(x, y, down);
    settle = performance.now() + 900;
    requestFrame();
  });

  function resize() {
    // Avoid sampling every third or fourth pixel across the regular dot grid.
    const surface = canvas.hidden ? poster : canvas;
    const small = surface.getBoundingClientRect().width * devicePixelRatio < 576;
    if (small === half) return;
    half = small;
    canvas.width = half ? width / 2 : width;
    canvas.height = half ? height / 2 : height;
  }

  function requestFrame() {
    clearTimeout(wake);
    if (!visible || document.hidden) last = 0;
    if (pending || document.hidden || !visible) return;
    pending = true;
    requestAnimationFrame(draw);
  }

  function draw(now) {
    pending = false;
    if (!visible || document.hidden) return;
    const dt = last ? (now - last) / 1000 : 0;
    last = now;
    if (!paused) time += dt;
    const stage = reduced && paused ? Math.round(blend) : blend;
    present(inuit.memory, inuit.snow(stage, time, Math.min(dt, .04), paused, half));
    if (paused) return;
    // The gust is clear of the igloo after 3.2 seconds. Sleep until the next one.
    if (time % 8 < 3.2 || blend > 0 || now < settle) requestFrame();
    else wake = setTimeout(requestFrame, (8 - time % 8) * 1000);
  }

  function sync() {
    const r = story.getBoundingClientRect();
    const t = Math.max(0, Math.min(1, (-r.top / (r.height - innerHeight) - .08) / .84));
    blend = t * t * (3 - 2 * t);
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
  resize();
  present(inuit.memory, inuit.snow(0, 0, 0, paused, half));
  poster.hidden = true;
  canvas.hidden = $('.drawing figcaption').hidden = $('#motion').hidden = false;
  if (scene === 'motion' || scene === 'layout') $('#' + scene).scrollIntoView({behavior: 'instant'});
  $('#night').onclick = event => {
    const night = document.body.classList.toggle('night');
    event.currentTarget.setAttribute('aria-pressed', night);
  };
  pause.onclick = () => setPaused(!paused);
  reduce.onchange = event => {
    reduced = event.matches;
    setPaused(reduced);
  };
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting;
    requestFrame();
  }).observe(canvas);
  addEventListener('scroll', sync, {passive: true});
  addEventListener('resize', () => { resize(); sync(); });
  document.addEventListener('visibilitychange', sync);
  setPaused(paused);
  sync();
}
