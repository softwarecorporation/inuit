const canvas = document.querySelector('canvas');
const poster = document.querySelector('img');
const controls = document.querySelector('#controls');
const width = document.querySelector('#width');
const presets = document.querySelectorAll('.sizes button');
const caption = document.querySelector('figcaption small');
const reduce = matchMedia('(prefers-reduced-motion: reduce)');
if (location.hash === '#phones') document.querySelector('#phones').open = true;

try {
  const {instance} = await WebAssembly.instantiateStreaming(fetch('resize.wasm'));
  const {memory, resize} = instance.exports;
  const ctx = canvas.getContext('2d', {alpha: false});
  let frame;

  function draw(w, h) {
    const address = resize(w, h);
    if (!address) {
      canvas.hidden = controls.hidden = true;
      poster.hidden = caption.hidden = false;
      return;
    }
    canvas.width = w * 2;
    canvas.height = h * 2;
    canvas.style.width = `${w}px`;
    const rgba = new Uint8ClampedArray(memory.buffer, address, w * h * 16);
    ctx.putImageData(new ImageData(rgba, canvas.width, canvas.height), 0, 0);
    width.value = w;
    width.setAttribute('aria-valuetext', `${w} points, ${w < 640 ? 'stacked' : 'side by side'}`);
    controls.querySelector('output').value = `${w} × ${h} pt`;
    for (const button of presets) {
      button.setAttribute('aria-pressed', w === +button.dataset.width && h === +button.dataset.height);
    }
  }

  width.oninput = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => draw(width.valueAsNumber, canvas.height / 2));
  };
  for (const button of presets) button.onclick = () => {
    cancelAnimationFrame(frame);
    const fromW = canvas.width / 2, fromH = canvas.height / 2;
    const start = performance.now();
    function step(now) {
      const elapsed = Math.max(0, now - start);
      const t = reduce.matches ? 1 : 1 - Math.max(0, 1 - elapsed / 360) ** 3;
      draw(Math.round(fromW + (button.dataset.width - fromW) * t),
           Math.round(fromH + (button.dataset.height - fromH) * t));
      if (t < 1) frame = requestAnimationFrame(step);
    }
    frame = requestAnimationFrame(step);
  };
  canvas.hidden = controls.hidden = false;
  poster.hidden = caption.hidden = true;
  draw(760, 300);
} catch {
  // Leave the native frame and template available without WebAssembly.
  canvas.hidden = controls.hidden = true;
  poster.hidden = caption.hidden = false;
}
