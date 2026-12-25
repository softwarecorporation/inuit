const $ = selector => document.querySelector(selector);
const canvas = $('canvas');
const context = canvas.getContext('2d', {alpha: false});
const sections = [...document.querySelectorAll('section')];
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
let inuit, stage = 0, scene = -1, paused = reduce.matches;
let elapsed = 0, last = 0, pending = false, settle = 0;

function requestFrame() {
  if (!pending && inuit && scene < 3 && !document.hidden) {
    pending = true;
    requestAnimationFrame(draw);
  }
}

function draw(now) {
  pending = false;
  if (scene >= 3) return;
  const dt = Math.min((now - last) / 1000, .04);
  last = now;
  if (!paused) elapsed += dt;
  const ptr = inuit.frame(paused ? scene : stage, elapsed, dt, paused, step);
  const pixels = new Uint8ClampedArray(inuit.memory.buffer, ptr, canvas.width * canvas.height * 4);
  context.putImageData(new ImageData(pixels, canvas.width, canvas.height), 0, 0);
  if (!paused && scene < 2 && (stage > 0 || elapsed < 1.3 || now < settle)) requestFrame();
}

function point(x = -1000, y = -1000, down = false) {
  inuit?.pointer(x, y, down);
  settle = performance.now() + 900;
  requestFrame();
}
canvas.onpointerdown = event => {
  canvas.setPointerCapture(event.pointerId);
  canvas.onpointermove(event);
};
canvas.onpointermove = event => {
  const r = canvas.getBoundingClientRect();
  point((event.clientX - r.x) * canvas.width / r.width,
    (event.clientY - r.y) * canvas.height / r.height, !!event.buttons);
};
canvas.onpointerleave = canvas.onpointercancel = () => point();
canvas.onblur = () => { grip = false; point(); };
canvas.onpointerup = event => event.pointerType === 'mouse' ? canvas.onpointermove(event) : point();
let x = 720, y = 360, grip = false;
canvas.onkeydown = event => {
  if (event.key === ' ') grip = true;
  else if (event.key === 'ArrowLeft') x = Math.max(0, x - 35);
  else if (event.key === 'ArrowRight') x = Math.min(1440, x + 35);
  else if (event.key === 'ArrowUp') y = Math.max(0, y - 35);
  else if (event.key === 'ArrowDown') y = Math.min(720, y + 35);
  else return;
  event.preventDefault();
  point(x, y, grip);
};
canvas.onkeyup = event => {
  if (event.key === ' ') { grip = false; point(x, y); }
};

let audio, timer, step = -1;
const tempo = $('#tempo');
tempo.oninput = () => { $('output').value = `${tempo.value} BPM`; };
function tick() {
  step = (step + 1) % 8;
  const notes = inuit.notes(step);
  const now = audio.currentTime;
  [659.25, 523.25, 392, 261.63].forEach((hz, row) => {
    if (!(notes & (1 << (row * 8)))) return;
    const tone = audio.createOscillator();
    const envelope = audio.createGain();
    tone.frequency.value = hz;
    envelope.gain.setValueAtTime(0, now);
    envelope.gain.linearRampToValueAtTime(.105, now + .01);
    envelope.gain.exponentialRampToValueAtTime(.0001, now + .42);
    tone.connect(envelope).connect(audio.destination);
    tone.start(now);
    tone.stop(now + .43);
  });
  requestFrame();
  timer = setTimeout(tick, 30000 / tempo.value);
}
function stop() {
  clearTimeout(timer);
  step = -1;
  $('#play').textContent = '▶ Play';
  requestFrame();
}
$('#play').onclick = () => {
  if (step >= 0) return stop();
  audio ??= new AudioContext();
  audio.resume();
  $('#play').textContent = '■ Stop';
  tick();
};

function sync() {
  stage = Math.max(0, Math.min(sections.length - 1, scrollY / sections[0].getBoundingClientRect().height));
  const index = Math.round(stage);
  if (scene !== index) {
    if (scene === 2) stop();
    scene = index;
    sections.forEach((section, i) => {
      section.inert = i !== scene;
      section.classList.toggle('visible', i === scene);
    });
    document.body.dataset.scene = sections[scene].id;
    document.body.classList.toggle('night', scene === 1 || scene === 2);
    canvas.tabIndex = scene < 2 ? 0 : -1;
    canvas.setAttribute('aria-hidden', scene >= 2);
    $('#next').href = '#' + sections[(scene + 1) % sections.length].id;
    $('#next').textContent = ['Scroll ↓', 'Make music ↓', 'Benchmarks ↓', 'Compare ↓', 'Start ↑'][scene];
    $('#count').textContent = `0${scene + 1} / 05`;
    point();
  }
  canvas.hidden = !inuit || scene >= 3;
  $('#status').hidden = !!inuit || scene >= 3;
  $('#pause').hidden = !inuit || scene >= 2;
  $('#pause').textContent = paused ? 'Animate' : 'Pause';
  requestFrame();
}
$('#pause').onclick = () => { paused = !paused; elapsed = Math.max(elapsed, 1.3); sync(); };
reduce.onchange = () => { paused = reduce.matches; sync(); };
$('#code').onclick = () => { stop(); $('dialog').showModal(); };
addEventListener('scroll', sync, {passive: true});
addEventListener('resize', sync);
document.onvisibilitychange = () => document.hidden ? stop() : sync();
sync();
WebAssembly.instantiateStreaming(fetch('field.wasm')).then(({instance}) => {
  inuit = instance.exports;
  const mask = inuit.toggle(32);
  for (let i = 0; i < 32; i++) {
    const button = document.createElement('button');
    button.setAttribute('aria-label', `${['E5','C5','G4','C4'][i >> 3]}, step ${i % 8 + 1}`);
    button.setAttribute('aria-pressed', !!(mask & (1 << i)));
    button.onclick = () => {
      button.setAttribute('aria-pressed', !!(inuit.toggle(i) & (1 << i)));
      requestFrame();
    };
    $('#pads').append(button);
  }
  $('#play').disabled = !window.AudioContext;
  sync();
}).catch(() => { $('#status').textContent = 'Could not load Inuit. Reload to retry.'; });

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
    <div>${name}<svg aria-hidden="true"><line pathLength="1" y1="8" y2="8" x2="${100 * values[i] / Math.max(...values)}%"/></svg>
    <span>${values[i].toLocaleString('en-US')} ${unit}</span></div>`).join('');
};
metric.onchange();

// docs/design/coverage.md. An unstudied capability is not a missing one.
const studies = [
  ['B1', ['CPU','Metal','Vulkan','D3D','GL'], {
    Inuit: 'SSSMP', Rune: 'SSSSM', GPUI: 'PSSSS', Slint: 'SSSSS', Makepad: 'MSSSS',
    Skia: 'SSSSS', Impeller: 'MSS?S', Rive: 'MSSSS', WebRender: 'S???S', 'tiny-skia': 'SMMMM',
  }],
  // D3, D4, D6, D8, D9
  ['D3', ['Paths','Gradients','Images','Glyphs','Shaping'], {
    Inuit: 'SSSSP', Rune: 'SSSSS', GPUI: 'SSSSS', Skia: 'S?SSS', Impeller: 'SS?SM',
    Rive: 'SSSSM', WebRender: '?SSSM', 'Vello strips': 'SSSSM', 'tiny-skia': 'SSSMM', Slug: '???SS',
  }],
  // D11, D12, D13, D17, D18
  ['D11', ['Filters','Opacity','Transform','Damage','Tiles'], {
    Inuit: 'PSSPP', Rune: 'PPSSS', GPUI: 'PPM??', Skia: 'SSS??', Impeller: 'SSS??',
    WebRender: 'S?SSS', Masonry: '??SM?', 'Vello strips': 'PS???',
  }],
];
const key = {S: ['●','Supported'], P: ['◐','Partial'], M: ['–','Missing'], '?': ['?','Unverified']};
const study = $('#study');
study.onchange = () => {
  const [anchor, labels, rows] = studies[study.selectedIndex];
  $('#source').hash = anchor;
  $('thead tr').innerHTML = ['Renderer', ...labels].map(label => `<th>${label}</th>`).join('');
  $('tbody').replaceChildren();
  for (const [name, codes] of Object.entries(rows)) {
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
};
study.onchange();
