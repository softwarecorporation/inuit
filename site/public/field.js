// The invisible layout marker places the model, but never clips a drag.
export function bindField(canvas, marker, point) {
  const context = canvas.getContext('2d', {alpha: false});
  let scale = 1, x, y, grip = false, pointer;
  function layout(inuit, quiet) {
    if (!quiet) {
      if (canvas.width !== 1440 || canvas.height !== 720) {
        canvas.width = 1440;
        canvas.height = 720;
      }
      return;
    }
    const w = document.documentElement.clientWidth, h = innerHeight;
    // Bound the software buffer even on high-density monitors.
    const density = Math.min(Math.max(devicePixelRatio, 1.25), 2, Math.sqrt(2600000 / (w * h)));
    const width = Math.round(w * density), height = Math.round(h * density);
    const art = marker.getBoundingClientRect();
    if (canvas.width !== width || canvas.height !== height || density !== scale || x == null) {
      canvas.width = width;
      canvas.height = height;
      scale = density;
      inuit.viewport(width, height, scale);
      x = (art.left + art.width / 2) * scale;
      y = (art.top + art.height / 2) * scale;
    }
    inuit.artwork(art.left * scale, art.top * scale, art.width * scale, art.height * scale);
    for (const element of document.querySelectorAll(quiet)) {
      const r = element.getBoundingClientRect();
      if (r.width && r.bottom > 0 && r.top < h) {
        inuit.protect(r.left * scale, r.top * scale, r.right * scale, r.bottom * scale);
      }
    }
  }
  const control = 'a,button,input,select,summary,dialog,pre,[data-layer]';
  function move(event) {
    if (!event.isPrimary || canvas.tabIndex < 0 || canvas.hidden) return;
    if (pointer == null && event.buttons) return;
    if (pointer == null && event.target.closest(control)) return point();
    point(event.clientX * scale, event.clientY * scale, pointer === event.pointerId);
  }
  document.addEventListener('pointerdown', event => {
    if (!event.isPrimary || event.button !== 0 || event.target.closest(control) || canvas.tabIndex < 0 || canvas.hidden) return;
    pointer = event.pointerId;
    event.target.setPointerCapture(pointer);
    document.body.classList.add('pulling');
    move(event);
  });
  document.addEventListener('pointermove', move);
  function release(event) {
    if (event.pointerId != null && !event.isPrimary) return;
    grip = false;
    pointer = undefined;
    document.body.classList.remove('pulling');
    if (event.type === 'pointerup' && event.pointerType === 'mouse') {
      point(event.clientX * scale, event.clientY * scale);
    } else point();
  }
  document.addEventListener('pointerup', e => { if (e.pointerId === pointer) release(e); });
  document.addEventListener('pointercancel', release);
  document.documentElement.addEventListener('pointerleave', release);
  window.addEventListener('blur', release);
  canvas.onblur = event => { if (pointer == null) release(event); };
  canvas.onkeydown = event => {
    if (event.key === ' ') grip = true;
    else if (event.key === 'ArrowLeft') x = Math.max(0, x - 30 * scale);
    else if (event.key === 'ArrowRight') x = Math.min(canvas.width, x + 30 * scale);
    else if (event.key === 'ArrowUp') y = Math.max(0, y - 30 * scale);
    else if (event.key === 'ArrowDown') y = Math.min(canvas.height, y + 30 * scale);
    else return;
    event.preventDefault();
    point(x, y, grip);
  };
  canvas.onkeyup = event => {
    if (event.key === ' ') { grip = false; point(x, y); }
  };
  function present(memory, ptr) {
    const {width, height} = canvas;
    const pixels = new Uint8ClampedArray(memory.buffer, ptr, width * height * 4);
    context.putImageData(new ImageData(pixels, width, height), 0, 0);
  }
  return {layout, present};
}
