import {bindField, present} from './field.js';
import {instrument} from './score.js';

const $ = selector => document.querySelector(selector);
const reduce = matchMedia('(prefers-reduced-motion: reduce)');

// Old page URLs arrive with their original fragment, if any. Keep e.g.
// /benchmarks/#gpu on the GPU result rather than the first chart.
const section = new URLSearchParams(location.search).get('section');
const scene = location.hash.slice(1) || section;
const target = {intro: 'motion', wave: 'motion', results: 'speed'}[scene] || scene;
if (section || target !== scene) {
  const chapter = document.getElementById(target);
  if (chapter) {
    history.replaceState(null, '', '/#' + chapter.id);
    document.fonts.ready.then(() => {
      if (location.hash === '#' + chapter.id) chapter.scrollIntoView({behavior: 'instant'});
    });
  }
}

try {
  const {instance} = await WebAssembly.instantiateStreaming(fetch('/field.wasm'));
  showSnow(instance.exports);
  instrument(instance.exports, reduce);
} catch {
  // Keep the poster, native screens and matched measurements available.
  $('.drawing').style.visibility = '';
  $('.field').hidden = $('.tools').hidden = $('#motion').hidden = $('#beat').hidden = true;
  $('nav a[href="#motion"]').href = '#inside';
  const next = $('header a[href="#motion"]');
  next.href = '#inside';
  next.textContent = 'Inside a screen ↓';
  if (['#motion', '#beat'].includes(location.hash)) location.replace('#inside');
}

function showSnow(inuit) {
  const canvas = $('.field');
  const pause = $('#pause');
  const header = $('#start');
  const motion = $('#motion');
  let paused = reduce.matches, pending = false, inView = true, dirty = true;
  let time = 0, last = 0, settle = 0, unfold = 0, wake;
  let letters = Number(scene === 'intro'), from = letters, to = letters, start = 0;
  const layout = bindField(canvas, inuit, (x = -1000, y = -1000, down = false) => {
    inuit.pointer(x, y, down);
    settle = performance.now() + 900;
    requestFrame();
  });

  function requestFrame() {
    clearTimeout(wake);
    if (pending || document.hidden) return;
    pending = true;
    requestAnimationFrame(draw);
  }

  function ease(value) {
    const t = Math.max(0, Math.min(1, value));
    return t * t * (3 - 2 * t);
  }

  function draw(now) {
    pending = false;
    if (document.hidden) return;
    if (dirty) {
      const {top, height} = header.getBoundingClientRect();
      unfold = ease((-top / height - .06) / .86);
      inView = motion.getBoundingClientRect().bottom > 0;
      layout();
      dirty = false;
    }
    const dt = last ? (now - last) / 1000 : 0;
    last = now;
    if (!paused && inView) time += dt;
    letters = paused ? to : from + (to - from) * ease((now - start) / 900);
    const blend = reduce.matches && paused ? Math.round(unfold) : unfold;
    present(canvas, inuit.memory, inuit.snow(blend, time, dt, paused, letters));
    if (paused) return;
    // Sleep between gusts, and while the visitor is reading the rest of the page.
    if (now < settle || (inView && (letters !== to || (unfold > 0 && letters !== 1)))) requestFrame();
    else if (inView && unfold < 1) {
      if (time % 8 < 3.2) requestFrame();
      else wake = setTimeout(requestFrame, (8 - time % 8) * 1000);
    }
  }

  function sync() {
    dirty = true;
    if (document.hidden) last = 0;
    requestFrame();
  }

  function setPaused(value) {
    paused = value;
    last = 0;
    pause.dataset.paused = paused;
    pause.querySelector('span').textContent = paused ? 'Play' : 'Pause';
    requestFrame();
  }

  for (const button of document.querySelectorAll('.modes button')) {
    button.setAttribute('aria-pressed', (button.id === 'type') === !!to);
    button.onclick = () => {
      from = letters;
      to = Number(button.id === 'type');
      start = performance.now();
      $('#tide').setAttribute('aria-pressed', !to);
      $('#type').setAttribute('aria-pressed', !!to);
      requestFrame();
    };
  }
  $('#night').onclick = event => {
    event.currentTarget.setAttribute('aria-pressed', document.body.classList.toggle('night'));
  };
  pause.onclick = () => setPaused(!paused);
  reduce.addEventListener('change', e => setPaused(e.matches));
  $('#motion h2 span').textContent = inuit.snow_points().toLocaleString('en-US');
  $('.tools').hidden = false;
  draw(performance.now());
  $('.drawing').style.visibility = 'hidden';
  canvas.hidden = false;
  setPaused(paused);
  addEventListener('scroll', sync, {passive: true});
  addEventListener('resize', sync);
  document.fonts.ready.then(sync);
  document.addEventListener('visibilitychange', sync);
  document.addEventListener('toggle', sync, true);
}
