const lab = document.querySelector('#lab');
const radius = document.querySelector('#radius');
const progress = document.querySelector('#progress');
const run = document.querySelector('#run');
const contexts = [...lab.querySelectorAll('canvas')].map(canvas => canvas.getContext('2d', {alpha: false}));
const match = document.querySelector('#match');
const locate = document.querySelector('#locate');
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
progress.textContent = 'Loading the drawing functions…';
const worker = new Worker('/benchmarks/measure.js');
lab.style.visibility = 'hidden';
lab.hidden = false;
let samples, busy = false;

function round() {
  return samples ? samples.length - 6 : -1;
}
function request() {
  if (busy) return;
  busy = true;
  worker.postMessage({radius: radius.valueAsNumber / 100, round: round()});
}
function reset() {
  samples = null;
  run.textContent = 'Time all three';
  radius.disabled = locate.disabled = false;
  progress.textContent = radius.valueAsNumber ? 'Try a radius of 0% to see the corners change.' : 'Compare the tips of the square corners.';
  request();
}
function unavailable() {
  worker.terminate();
  lab.hidden = true;
  progress.textContent = 'The live drawings couldn’t load. The native results are below.';
}
worker.onerror = unavailable;
worker.onmessage = ({data}) => {
  if (data === 'unavailable') return unavailable();
  if (data === 'ready') return reset();
  busy = false;
  if (data.radius !== radius.valueAsNumber / 100 || data.round !== round()) return request();
  lab.style.visibility = '';
  if (!samples || !reduced.matches || data.round === 23) {
    const {frames, differences} = data;
    contexts.forEach((ctx, i) => {
      ctx.putImageData(new ImageData(new Uint8ClampedArray(frames[i]), 256, 256), 0, 0);
      if (samples || !locate.checked) return;
      ctx.strokeStyle = '#e04a1a';
      ctx.lineWidth = 2;
      ctx.beginPath();
      for (const index of differences) {
        const x = index % 256 + .5, y = Math.floor(index / 256) + .5;
        ctx.moveTo(x + 4, y);
        ctx.arc(x, y, 4, 0, Math.PI * 2);
      }
      ctx.stroke();
    });
    if (!samples || data.round === 23) {
      match.textContent = differences.length
        ? `${differences.length} of 65,536 pixels differ.`
        : 'All 65,536 pixels match.';
    }
  }
  if (!samples) return;
  samples.push(data.elapsed);
  if (data.round === 23) {
    const ordered = samples.slice(6).sort((a, b) => a - b);
    const median = (ordered[11] + ordered[12]) / 2;
    progress.textContent = median >= .05
      ? `${median.toFixed(1)} ms for all three drawings on this device · median of 24 rounds`
      : 'The timer couldn’t resolve the median for all three drawings.';
    samples = null;
    radius.disabled = locate.disabled = false;
    run.textContent = 'Time again';
    if (locate.checked) request();
  } else {
    if (data.round === 0) progress.textContent = 'Timing the three drawings together…';
    requestAnimationFrame(request);
  }
};
locate.onchange = request;
radius.oninput = () => {
  lab.querySelector('output').value = `${radius.value}%`;
  reset();
};
run.onclick = () => {
  if (samples) return reset();
  samples = [];
  radius.disabled = locate.disabled = true;
  run.textContent = 'Stop';
  match.textContent = '16 outlines per drawing';
  progress.textContent = 'Warming up…';
  request();
};
document.addEventListener('visibilitychange', () => {
  if (document.hidden && samples) reset();
});
