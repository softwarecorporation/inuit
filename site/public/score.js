import {present} from './field.js';

export function instrument(inuit, reduce) {
  const sky = document.querySelector('#aurora');
  const score = document.querySelector('.instrument canvas');
  const pads = document.querySelector('#pads');
  const play = document.querySelector('#play');
  const tempo = document.querySelector('#tempo');
  const reset = document.querySelector('#reset');
  const original = inuit.toggle(32);
  let mask = original, step = -1, onset = 0, period = 0, timer, audio, output, audioBeat;

  // An entrance, a note or a gesture wakes the sky. Don't keep painting an idle page.
  let visible = false, pending = false, last = 0, time = 0, reveal = 0;
  let x = 0, y = 0, pull = 0, target = 0;
  function wake() {
    if (pending || !visible || document.hidden) return;
    pending = true;
    requestAnimationFrame(paintSky);
  }
  function paintSky(now) {
    pending = false;
    if (!visible || document.hidden) return;
    const dt = Math.min(.08, (now - last) / 1000);
    last = now;
    const still = reduce.matches || document.querySelector('#pause').dataset.paused === 'true';
    if (!still && (reveal < 1 || step >= 0)) time += dt;
    reveal = still ? 1 : Math.min(1, reveal + dt / 1.45);
    pull += (target - pull) * (still ? 1 : 1 - Math.exp(-dt * 14));
    if (Math.abs(pull - target) < .001) pull = target;
    const phase = still || step < 0 ? -1 : step + Math.min(.999, Math.max(0, now - onset) / period);
    present(sky, inuit.memory, inuit.aurora(sky.width, time, reveal, phase, x, y, pull));
    if (!still && (step >= 0 || reveal < 1 || pull !== target)) wake();
  }
  new ResizeObserver(([{contentRect: rect}]) => {
    const width = Math.round(Math.max(576, Math.min(1620, rect.width / rect.height * sky.height)));
    if (sky.width === width) return;
    sky.width = width;
    wake();
  }).observe(sky);
  sky.onpointermove = sky.onpointerdown = event => {
    if (!event.isPrimary) return;
    if (event.type === 'pointerdown') sky.setPointerCapture(event.pointerId);
    const rect = sky.getBoundingClientRect();
    x = (event.clientX - rect.left) / rect.width;
    y = (event.clientY - rect.top) / rect.height;
    target = event.buttons ? 1 : .35;
    wake();
  };
  sky.onpointerleave = sky.onpointercancel = sky.onpointerup = () => {
    target = 0;
    wake();
  };
  reduce.addEventListener('change', wake);

  function paintScore() {
    present(score, inuit.memory, inuit.sequencer(step));
    reset.disabled = mask === original && tempo.value === tempo.defaultValue;
  }
  let session = 0;
  async function listen() {
    const current = session;
    try {
      audio ??= new AudioContext();
      if (audio.state !== 'running') await audio.resume();
      return current === session;
    } catch {
      if (current !== session) return false;
      document.querySelector('.fjord p').textContent = 'Sound is unavailable. Follow the lit notes to see the rhythm.';
      return false;
    }
  }
  function sound(notes, when) {
    if (!output) {
      output = audio.createGain();
      output.connect(audio.destination);
    }
    [659.25, 523.25, 392, 261.63].forEach((hz, row) => {
      if (!(notes & (1 << (row * 8)))) return;
      const tone = audio.createOscillator();
      const envelope = audio.createGain();
      tone.frequency.value = hz;
      envelope.gain.setValueAtTime(0, when);
      envelope.gain.linearRampToValueAtTime(.095, when + .014);
      envelope.gain.exponentialRampToValueAtTime(.0001, when + .86);
      tone.connect(envelope).connect(output);
      tone.start(when);
      tone.stop(when + .87);
    });
  }
  function tick(when, position) {
    step = position;
    onset = when;
    period = 30000 / tempo.value;
    const next = when + period;
    const following = (step + 1) % 8;
    timer = setTimeout(() => {
      const now = performance.now();
      const clock = audio?.currentTime;
      if (audioBeat == null || audio.state !== 'running' || audioBeat > clock) {
        // No device or a note still pending. Keep the score moving without
        // queuing more sound on a stalled clock.
        timer = setTimeout(() => tick(Math.max(now, next), following), next - now);
        return;
      }
      audioBeat = Math.max(clock, audioBeat + period / 1000);
      sound(inuit.notes(following), audioBeat);
      // A new device may report 'running' before its clock starts. Follow
      // the actual attack, but fall back to a silent score after two seconds.
      timer = setTimeout(function advance() {
        const left = (audioBeat - audio.currentTime) * 1000;
        if (left > 16 && performance.now() - now < 2000) timer = setTimeout(advance, left);
        else tick(performance.now(), following);
      }, (audioBeat - clock) * 1000);
    }, next - performance.now() - 90);
    paintScore();
    if (!reduce.matches) wake();
  }
  function stop() {
    // A pad can still be waiting for the audio device even when the loop is idle.
    session++;
    if (output) {
      output.gain.setTargetAtTime(0, audio.currentTime, .01);
      output = null;
    }
    if (step < 0) return;
    clearTimeout(timer);
    audioBeat = undefined;
    step = -1;
    play.textContent = '▶ Play';
    paintScore();
    wake();
  }
  play.disabled = false;
  play.onclick = async () => {
    if (step >= 0) return stop();
    // A browser without an audio device can leave resume() pending indefinitely.
    play.textContent = '■ Stop';
    tick(performance.now(), 0);
    if (await listen() && step >= 0 && audioBeat == null) {
      // Even if the silent score advanced during startup, play from note one.
      clearTimeout(timer);
      audioBeat = audio.currentTime;
      sound(inuit.notes(0), audioBeat);
      tick(performance.now(), 0);
    }
  };
  tempo.oninput = () => {
    document.querySelector('.transport output').value = `${tempo.value} BPM`;
    reset.disabled = mask === original && tempo.value === tempo.defaultValue;
  };

  function flip(i) {
    mask = inuit.toggle(i);
    pads.children[i].setAttribute('aria-pressed', !!(mask & (1 << i)));
  }
  reset.onclick = () => {
    for (let i = 0; i < 32; i++) if ((mask ^ original) & (1 << i)) flip(i);
    tempo.value = tempo.defaultValue;
    tempo.oninput();
    paintScore();
    wake();
  };
  let stroke;
  for (let i = 0; i < 32; i++) {
    const button = document.createElement('button');
    button.setAttribute('aria-label', `${['E5','C5','G4','C4'][i >> 3]}, step ${i % 8 + 1}`);
    button.setAttribute('aria-pressed', !!(mask & (1 << i)));
    // Tab skips the score in one step. Arrows move within it.
    button.tabIndex = i ? -1 : 0;
    button.onfocus = () => {
      pads.querySelector('[tabindex="0"]').tabIndex = -1;
      button.tabIndex = 0;
    };
    button.onkeydown = event => {
      const shift = {ArrowUp: -8, ArrowDown: 8, ArrowLeft: i % 8 ? -1 : 0, ArrowRight: i % 8 === 7 ? 0 : 1}[event.key];
      if (shift === undefined) return;
      event.preventDefault();
      pads.children[i + shift]?.focus();
    };
    button.onpointerdown = event => {
      if (!event.isPrimary || event.button !== 0) return;
      button.setPointerCapture(event.pointerId);
      stroke = {last: i, on: !(mask & (1 << i)), moved: false};
    };
    button.onclick = event => {
      if (event.detail && stroke?.moved) return;
      flip(i);
      if (step < 0 && (mask & (1 << i))) {
        listen().then(ready => {
          if (ready && visible && !document.hidden && step < 0 && (mask & (1 << i))) {
            sound(1 << (8 * (i >> 3)), audio.currentTime);
          }
        });
      }
      paintScore();
      wake();
    };
    pads.append(button);
  }
  // Paint or erase the entire stroke, including cells crossed between events.
  pads.onpointermove = event => {
    if (!event.isPrimary || !event.buttons || !event.target.hasPointerCapture(event.pointerId)) return;
    const rect = pads.getBoundingClientRect();
    const col = Math.floor((event.clientX - rect.left) / rect.width * 8);
    const row = Math.floor((event.clientY - rect.top) / rect.height * 4);
    if (col < 0 || col >= 8 || row < 0 || row >= 4 || row * 8 + col === stroke.last) return;
    const a = stroke.last % 8, b = stroke.last >> 3;
    const count = Math.max(Math.abs(col - a), Math.abs(row - b));
    for (let j = 0; j <= count; j++) {
      const i = Math.round(a + (col - a) * j / count) + 8 * Math.round(b + (row - b) * j / count);
      if (!!(mask & (1 << i)) !== stroke.on) flip(i);
    }
    stroke.last = row * 8 + col;
    stroke.moved = true;
    paintScore();
    wake();
  };
  paintScore();
  new IntersectionObserver(([entry]) => {
    visible = entry.intersectionRatio >= .01;
    if (visible) wake();
    else stop();
  }, {threshold: .01}).observe(document.querySelector('#beat'));
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) stop();
    else wake();
  });
}
