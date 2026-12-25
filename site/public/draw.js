const $ = selector => document.querySelector(selector);
const canvas = $('canvas');
const context = canvas.getContext('2d', {alpha: false});
const sections = [...document.querySelectorAll('section')];
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
let inuit, stage = 0, scene = -1, paused = reduce.matches;
let elapsed = 0, last = 0, pending = false, settle = 0;

function requestFrame() {
  if (!pending && inuit && !document.hidden) {
    pending = true;
    requestAnimationFrame(draw);
  }
}

function draw(now) {
  pending = false;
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
    $('#next').textContent = ['Tide ↓', 'Make music ↓', 'Letters ↑'][scene];
    $('#count').textContent = `0${scene + 1} / 03`;
    point();
  }
  canvas.hidden = !inuit;
  $('#status').hidden = !!inuit;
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
WebAssembly.instantiateStreaming(fetch('/field.wasm')).then(({instance}) => {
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
