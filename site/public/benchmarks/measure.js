// One renderer at a time, one shared buffer. Keep the copies outside the timer.
WebAssembly.instantiateStreaming(fetch('corners.wasm')).then(({instance}) => {
  const {paint, memory} = instance.exports;
  onmessage = ({data: {radius, round, rounds}}) => {
    const frames = [], times = [];
    // Four distinct angles amortize a coarse browser clock. Return to the
    // preview angle on the last frame so the pixel comparison still applies.
    const angles = round === null ? [1.6] : Array.from({length: 4}, (_, i) =>
      1.6 + 1.45 * Math.sin((round + (i + 1) / 4) * 2 * Math.PI / rounds));
    for (let i = 0; i < 3; i++) {
      const id = (i + round + 6) % 3;
      let address;
      const start = performance.now();
      for (const angle of angles) address = paint(id, radius, angle);
      times[id] = (performance.now() - start) / angles.length;
      if (!address) throw new Error('Drawing failed');
      frames[id] = memory.buffer.slice(address, address + 256 * 256 * 4);
    }
    const [a, b, c] = frames.map(frame => new Uint32Array(frame));
    const differences = [];
    for (let i = 0; i < a.length; i++) {
      if (a[i] !== b[i] || a[i] !== c[i]) differences.push(i);
    }
    postMessage({frames, differences, times, radius, round}, frames);
  };
  postMessage('ready');
}).catch(() => postMessage('unavailable'));
