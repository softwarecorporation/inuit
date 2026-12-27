const lab = document.querySelector('#lab');
const radius = document.querySelector('#radius');
const progress = document.querySelector('#progress');
const run = document.querySelector('#run');
const contexts = [...lab.querySelectorAll('canvas')].map(canvas => canvas.getContext('2d', {alpha: false}));
const readings = lab.querySelectorAll('figure span');
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
progress.textContent = 'Loading the drawing functions…';
const worker = new Worker('measure.js');
let samples, busy = false;

function request() {
  if (busy) return;
  busy = true;
  worker.postMessage({radius: radius.valueAsNumber / 100, round: samples ? samples[0].length - 6 : -1});
}
function reset() {
  samples = null;
  run.textContent = 'Run test';
  radius.disabled = false;
  progress.textContent = 'Time per drawing · milliseconds';
  for (const label of readings) label.textContent = '–';
  request();
}
function unavailable() {
  worker.terminate();
  lab.hidden = true;
  progress.textContent = 'Couldn’t load the live drawing test. You can still compare the native results below.';
}
worker.onerror = unavailable;
worker.onmessage = ({data}) => {
  if (data === 'unavailable') return unavailable();
  if (data === 'ready') return reset();
  busy = false;
  const {frames, times, round} = data;
  if (data.radius !== radius.valueAsNumber / 100 || round !== (samples ? samples[0].length - 6 : -1)) {
    return request();
  }
  lab.hidden = false;
  if (!samples || !reduced.matches || round === 23) {
    contexts.forEach((ctx, i) => ctx.putImageData(new ImageData(new Uint8ClampedArray(frames[i]), 256, 256), 0, 0));
  }
  if (!samples) return;
  times.forEach((time, i) => {
    samples[i].push(time);
    if (round < 0) return;
    const ordered = samples[i].slice(6).sort((a, b) => a - b);
    const mid = (ordered.length - 1) / 2;
    const median = (ordered[Math.floor(mid)] + ordered[Math.ceil(mid)]) / 2;
    readings[i].textContent = median >= .05 ? `${median.toFixed(1)} ms` : '–';
  });
  if (round === 23) {
    progress.textContent = [...readings].some(label => label.textContent === '–')
      ? 'A dash means the timer couldn’t resolve the median.'
      : 'Median time per drawing · 24 rounds';
    samples = null;
    radius.disabled = false;
    run.textContent = 'Run again';
  } else {
    if (round === 0) progress.textContent = 'Measuring 24 drawings per function…';
    requestAnimationFrame(request);
  }
};
radius.oninput = () => {
  lab.querySelector('output').value = `${radius.value}%`;
  reset();
};
run.onclick = () => {
  if (samples) return reset();
  samples = [[], [], []];
  radius.disabled = true;
  run.textContent = 'Stop';
  for (const label of readings) label.textContent = '–';
  progress.textContent = 'Warming up…';
  request();
};
document.addEventListener('visibilitychange', () => {
  if (document.hidden && samples) reset();
});
