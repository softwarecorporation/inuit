export function present(canvas, memory, ptr) {
  const {width, height} = canvas;
  const context = canvas.getContext('2d', {alpha: false});
  const pixels = new Uint8ClampedArray(memory.buffer, ptr, width * height * 4);
  context.putImageData(new ImageData(pixels, width, height), 0, 0);
}

// The layout markers place the model, but never clip a drag.
export function bindField(canvas, inuit, point) {
  const poster = document.querySelector('.drawing');
  const band = document.querySelector('#band');
  const tools = document.querySelector('.tools');
  const quiet = document.querySelectorAll('nav a, h1, h2, p, .actions, .tools, .modes, .transport, .instrument, .layers, .separation, #controls, summary, pre, .example figure, #stage, .pin figure, .links, .rail, #lab, table, footer');
  let scale = 1, x, y, grip = false, pointer;
  function layout() {
    const w = document.documentElement.clientWidth, h = innerHeight;
    // Bound the software buffer even on high-density monitors.
    const density = Math.min(Math.max(devicePixelRatio, 1.25), 2, Math.sqrt(2600000 / (w * h)));
    const width = Math.round(w * density), height = Math.round(h * density);
    const art = poster.getBoundingClientRect();
    const tide = band.getBoundingClientRect();
    const title = band.previousElementSibling.getBoundingClientRect();
    const bar = tools.getBoundingClientRect();
    tools.inert = title.right > bar.left && title.top < bar.bottom && title.bottom > bar.top;
    if (canvas.width !== width || canvas.height !== height || density !== scale || x == null) {
      canvas.width = width;
      canvas.height = height;
      scale = density;
      inuit.viewport(width, height, scale);
      const scene = [art, tide].find(rect => {
        const center = rect.top + rect.height / 2;
        return center >= 0 && center < h;
      });
      x = scene ? (scene.left + scene.width / 2) * scale : width / 2;
      y = scene ? (scene.top + scene.height / 2) * scale : height / 2;
    }
    inuit.artwork(art.left * scale, art.top * scale, art.width * scale, (tide.top + tide.height / 2) * scale, tide.height * scale);
    for (const element of quiet) {
      const r = element.getBoundingClientRect();
      if (r.width && r.bottom > 0 && r.top < h) {
        inuit.protect(r.left * scale, r.top * scale, r.right * scale, r.bottom * scale);
      }
    }
  }
  const control = 'a,button,label,input,select,summary,pre,table,details,output,#aurora,#stage';
  let hovering = false;
  function move(event) {
    if (!event.isPrimary || canvas.tabIndex < 0 || canvas.hidden) return;
    if (pointer == null && event.buttons) return;
    if (pointer == null && event.target.closest(control)) {
      if (hovering) point();
      hovering = false;
      return;
    }
    hovering = true;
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
    else if (event.key === 'ArrowLeft') x -= 30 * scale;
    else if (event.key === 'ArrowRight') x += 30 * scale;
    else if (event.key === 'ArrowUp') y -= 30 * scale;
    else if (event.key === 'ArrowDown') y += 30 * scale;
    else return;
    event.preventDefault();
    x = Math.max(0, Math.min(canvas.width - 1, x));
    y = Math.max(0, Math.min(canvas.height - 1, y));
    point(x, y, grip);
  };
  canvas.onkeyup = event => {
    if (event.key === ' ') { grip = false; point(x, y); }
  };
  return layout;
}
