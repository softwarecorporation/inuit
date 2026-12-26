// Inuit owns the simulation and pixels. Only the surface and input live here.
export function bindField(canvas, point) {
  const {width, height} = canvas;
  const context = canvas.getContext('2d', {alpha: false});
  let x = width / 2, y = height / 2, grip = false;
  function move(event) {
    if (!event.isPrimary) return;
    const r = canvas.getBoundingClientRect();
    point((event.clientX - r.x) * width / r.width,
      (event.clientY - r.y) * height / r.height, !!event.buttons);
  }
  canvas.onpointerdown = event => {
    if (!event.isPrimary) return;
    canvas.setPointerCapture(event.pointerId);
    move(event);
  };
  canvas.onpointermove = move;
  canvas.onpointerleave = canvas.onpointercancel = event => { if (event.isPrimary) point(); };
  canvas.onpointerup = event => {
    if (event.isPrimary) event.pointerType === 'mouse' ? move(event) : point();
  };
  canvas.onblur = () => { grip = false; point(); };
  canvas.onkeydown = event => {
    if (event.key === ' ') grip = true;
    else if (event.key === 'ArrowLeft') x = Math.max(0, x - 35);
    else if (event.key === 'ArrowRight') x = Math.min(width, x + 35);
    else if (event.key === 'ArrowUp') y = Math.max(0, y - 35);
    else if (event.key === 'ArrowDown') y = Math.min(height, y + 35);
    else return;
    event.preventDefault();
    point(x, y, grip);
  };
  canvas.onkeyup = event => {
    if (event.key === ' ') { grip = false; point(x, y); }
  };
  return (memory, ptr) => {
    // The backing surface can shrink without changing the scene's input coordinates.
    const {width, height} = canvas;
    const pixels = new Uint8ClampedArray(memory.buffer, ptr, width * height * 4);
    context.putImageData(new ImageData(pixels, width, height), 0, 0);
  };
}
