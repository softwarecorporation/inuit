const $ = selector => document.querySelector(selector);
const sections = [...document.querySelectorAll('section')];
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const canvas = $('canvas');
const context = canvas.getContext('2d', { alpha: false });
let engine, stage = 0, time = 0, last = 0, pending = false;
let paused = reduced.matches;

function schedule() {
  if (engine && !pending) {
    pending = true;
    requestAnimationFrame(draw);
  }
}

function draw(now) {
  pending = false;
  if (!paused) time += Math.min(50, now - last) / 1000;
  last = now;
  const night = stage >= .5 && stage < 2.5;
  document.body.classList.toggle('night', night);
  const reveal = paused || stage > 0 ? 1 : Math.min(1, time / 1.25);
  const address = engine.frame(stage, time, reveal, night);
  const pixels = new Uint8ClampedArray(engine.memory.buffer, address, canvas.width * canvas.height * 4);
  context.putImageData(new ImageData(pixels, canvas.width), 0, 0);
  if (!paused) schedule();
}

function scrollField() {
  const top = Math.max(0, scrollY) + sections[0].offsetTop;
  const index = sections.findLastIndex(el => el.offsetTop <= top + 1);
  const local = (top - sections[index].offsetTop) / sections[index].offsetHeight;
  const fraction = Math.max(0, Math.min(1, (local - .14) / .72));
  stage = Math.min(sections.length - 1, index + fraction * fraction * (3 - 2 * fraction));
  if (reduced.matches) stage = Math.round(stage);
  if (stage > 0) time = Math.max(time, 1.25);
  sections.forEach((section, i) => section.classList.toggle('visible', i === Math.round(stage)));
  schedule();
}

addEventListener('scroll', scrollField, {passive: true});
addEventListener('resize', scrollField);
scrollField();
$('#code').onclick = () => $('dialog').showModal();

function setPause(value) {
  paused = value;
  if (paused) time = Math.max(time, 1.25);
  $('#pause').textContent = paused ? 'Play' : 'Pause';
  scrollField();
}
reduced.onchange = () => setPause(reduced.matches);
$('#pause').onclick = () => setPause(!paused);

async function start() {
  const module = await WebAssembly.instantiateStreaming(fetch('field.wasm'));
  engine = module.instance.exports;
  $('#pause').hidden = false;
  $('#status').textContent = 'Drag to rotate';
  const twist = $('#twist'), height = $('#height');
  for (const input of [twist, height]) {
    input.disabled = false;
    input.oninput = () => {
      $(`output[for=${input.id}]`).value = input.value + (input === height ? '%' : '');
      engine.shape(twist.valueAsNumber, height.valueAsNumber / 100);
      schedule();
    };
    input.oninput();
  }
  let previous;
  canvas.onpointerdown = event => {
    canvas.setPointerCapture(event.pointerId);
    previous = event.clientX;
  };
  canvas.onpointermove = event => {
    if (!canvas.hasPointerCapture(event.pointerId)) return;
    engine.rotate((event.clientX - previous) * 6 / canvas.clientWidth);
    previous = event.clientX;
    schedule();
  };
  canvas.onkeydown = event => {
    if (!['ArrowLeft', 'ArrowRight'].includes(event.key)) return;
    event.preventDefault();
    engine.rotate(event.key === 'ArrowLeft' ? -.2 : .2);
    schedule();
  };
  setPause(reduced.matches);
}
start().catch(() => {
  $('#status').textContent = 'The WebAssembly demo could not load. Reload to retry.';
  canvas.hidden = true;
});

// docs/benchmarks/renderers.md, December 24. The three columns share a zero baseline.
const timings = [
  ['µs', 322, 395, 2599], ['µs', 59, 283, 2571], ['ms', 19.9, 20.1, 57.3],
  ['µs', 408, 469, 2797], ['µs', 322, 395, 2635], ['µs', 109, 433, 317],
  ['MiB', 31.5, 44.4, 62.5], ['MiB', 102.3, 103.9, 123.1],
];
const metric = $('#metric');
metric.onchange = () => {
  const [unit, ...values] = timings[metric.selectedIndex];
  $('figure').innerHTML = ['Inuit', 'Rune', 'GPUI'].map((name, i) => `
    <div>${name}<svg aria-hidden="true"><line pathLength="1" y1="7" y2="7" x2="${100 * values[i] / Math.max(...values)}%"/></svg>
    <span>${values[i].toLocaleString('en-US')} ${unit}</span></div>`).join('');
};
metric.onchange();

// docs/design/coverage.md B5, B1, B2, B3, B4. Unknown never means unsupported.
const backends = {
  Inuit: 'SSSMP', Rune: 'SSSSM', GPUI: 'PSSSS', Slint: 'SSSSS', Makepad: 'MSSSS',
  Skia: 'SSSSS', Impeller: 'MSS?S', Rive: 'MSSSS', WebRender: 'S???S', 'tiny-skia': 'SMMMM',
};
const key = {S: ['●','Supported'], P: ['◐','Partial'], M: ['–','Missing'], '?': ['?','Unverified']};
for (const [name, codes] of Object.entries(backends)) {
  const row = $('tbody').insertRow();
  row.append(document.createElement('th'));
  row.firstChild.textContent = name;
  for (const code of codes) {
    const cell = row.insertCell();
    const [mark, label] = key[code];
    cell.textContent = mark;
    cell.setAttribute('aria-label', label);
    cell.title = label;
  }
}
