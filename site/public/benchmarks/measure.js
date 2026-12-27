// One buffer shared by three calls. Copy each drawing before the next overwrites it.
WebAssembly.instantiateStreaming(fetch('corners.wasm')).then(({instance}) => {
  const {paint, memory} = instance.exports;
  onmessage = ({data: {radius, round}}) => {
    const frames = [];
    let elapsed = 0;
    const twist = round < 0 ? 1.6 : 1.6 + 1.45 * Math.sin((round + 1) * Math.PI / 12);
    for (let i = 0; i < 3; i++) {
      const id = (i + round + 6) % 3;
      const start = performance.now();
      const address = paint(id, radius, twist);
      elapsed += performance.now() - start;
      frames[id] = memory.buffer.slice(address, address + 256 * 256 * 4);
    }
    const [a, b, c] = frames.map(frame => new Uint32Array(frame));
    const differences = [];
    for (let i = 0; i < a.length; i++) {
      if (a[i] !== b[i] || a[i] !== c[i]) differences.push(i);
    }
    postMessage({frames, differences, elapsed, radius, round}, frames);
  };
  postMessage('ready');
}).catch(() => postMessage('unavailable'));
