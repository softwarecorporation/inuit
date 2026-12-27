const lab = document.querySelector('#lab');
const radius = document.querySelector('#radius');
const progress = document.querySelector('#progress');
const run = document.querySelector('#run');
const match = document.querySelector('#match');
const locate = document.querySelector('#locate');
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const rounds = 24;
const drawings = [...lab.querySelectorAll('figure')].map(figure => ({
  name: figure.querySelector('figcaption').textContent,
  ctx: figure.querySelector('canvas').getContext('2d', {alpha: false}),
  median: figure.querySelector('strong'),
  range: figure.querySelector('small'),
  trace: figure.querySelector('polyline'),
  samples: [],
}));
let worker, round = null, busy = false;
progress.textContent = 'Loading the drawing functions…';
lab.style.visibility = 'hidden';
lab.hidden = false;
try {
  worker = new Worker('/benchmarks/measure.js');
  worker.onerror = unavailable;
  worker.onmessage = receive;
} catch {
  unavailable();
}

function unavailable() {
  worker?.terminate();
  lab.hidden = true;
  progress.textContent = 'The live test couldn’t load. The native results are still available.';
}

// Allow only one draw in flight, even when the slider outruns the worker.
function request() {
  if (busy) return;
  busy = true;
  worker.postMessage({radius: radius.valueAsNumber / 100, round, rounds});
}

function reset(start = false) {
  round = start ? -6 : null;
  run.textContent = start ? 'Stop' : 'Run test';
  radius.disabled = locate.disabled = start;
  lab.classList.remove('timed');
  for (const {samples, median} of drawings) {
    samples.length = 0;
    median.classList.remove('lowest');
  }
  progress.textContent = start ? 'Warming up…' : '24 rounds · Milliseconds per drawing · Lower is better';
  if (start) match.textContent = '16 outlines per drawing';
  request();
}

function show({frames, differences}, still) {
  drawings.forEach(({ctx}, i) => {
    ctx.putImageData(new ImageData(new Uint8ClampedArray(frames[i]), 256, 256), 0, 0);
    if (!still || !locate.checked) return;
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
  if (still) match.textContent = differences.length
    ? `${differences.length} of 65,536 pixels differ.`
    : 'All 65,536 pixels match.';
}

function readings() {
  const peak = Math.max(...drawings.flatMap(d => d.samples));
  const ms = v => v > 0 ? v.toFixed(v < 10 ? 2 : 1) : '–';
  lab.classList.add('timed');
  const medians = [];
  for (const {samples, median, range, trace} of drawings) {
    const ordered = samples.slice().sort((a, b) => a - b);
    const mid = (ordered[round >> 1] + ordered[(round + 1) >> 1]) / 2;
    medians.push(Number(ms(mid)));
    median.textContent = mid ? `${ms(mid)} ms` : '–';
    range.textContent = mid ? `${ms(ordered[0])}–${ms(ordered.at(-1))}` : 'Unresolved';
    trace.setAttribute('points', peak ? samples.map((v, i) => `${10 * i},${40 * (1 - v / peak)}`).join(' ') : '');
  }
  if (round !== rounds - 1) return;
  // Only call a lead when the displayed medians distinguish it.
  const best = Math.min(...medians);
  if (!best) {
    progress.textContent = 'The browser clock couldn’t resolve every median.';
    return;
  }
  const lowest = drawings.filter((_, i) => medians[i] === best);
  if (lowest.length === 1) lowest[0].median.classList.add('lowest');
  progress.textContent = '24 rounds · Median and range in ms per drawing · ' +
    (lowest.length === 1 ? `Lowest median: ${lowest[0].name}` : 'Tie at this precision');
}

function receive({data}) {
  if (data === 'unavailable') return unavailable();
  if (data === 'ready') return reset();
  busy = false;
  if (data.radius !== radius.valueAsNumber / 100 || data.round !== round) return request();
  lab.style.visibility = '';
  if (round === null) return show(data, true);
  const last = round === rounds - 1;
  if (round >= 0) {
    if (round === 0) progress.textContent = 'Timing each drawing separately…';
    drawings.forEach(({samples}, i) => samples.push(data.times[i]));
    if (last || !reduced.matches) {
      show(data, last);
      readings();
    }
  }
  if (last) {
    round = null;
    radius.disabled = locate.disabled = false;
    run.textContent = 'Run again';
  } else {
    round++;
    requestAnimationFrame(request);
  }
}
locate.onchange = request;
radius.oninput = () => {
  lab.querySelector('output').value = `${radius.value}%`;
  reset();
};
run.onclick = () => reset(round === null);
document.addEventListener('visibilitychange', () => {
  if (document.hidden && round !== null) reset();
});
