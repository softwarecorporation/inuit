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
  const reduce = matchMedia('(prefers-reduced-motion: reduce)');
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
  if (scene === 'motion' || scene === 'layout') $('#' + scene).scrollIntoView({behavior: 'instant'});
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
