const { nativeImage } = require('electron');
const { execFile } = require('node:child_process');
const { mkdtemp, readFile, rm, writeFile } = require('node:fs/promises');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');
const { promisify } = require('node:util');

const run = promisify(execFile);

// Main process only. The application owns the executable and screen paths.
exports.render = async function render(screen, {
  binary = 'inuit', font, width = 390, height = 844, scale = 1, context = {}, script = [],
} = {}) {
  if (![width, height, scale].every(n => Number.isFinite(n) && n > 0)) {
    throw new RangeError('width, height and scale must be positive finite numbers');
  }
  if (!Array.isArray(script)) throw new TypeError('script must be an array of input steps');
  const dir = await mkdtemp(join(tmpdir(), 'inuit-'));
  try {
    const png = join(dir, 'frame.png');
    const tree = join(dir, 'tree.json');
    const data = join(dir, 'context.json');
    await writeFile(data, JSON.stringify(context));
    const args = ['render', resolve(screen), '--context', data, '--width', String(width),
      '--height', String(height), '--scale', String(scale), '--snap', png, '--tree', tree];
    if (font) args.push('--font', resolve(font));
    if (script.length) {
      const steps = join(dir, 'script.json');
      await writeFile(steps, JSON.stringify(script));
      // Only edits that redraw the frame produce --after files. Reuse the
      // initial paths so event-only taps still return the original frame.
      args.push('--script', steps, '--after', png, '--after-tree', tree);
    }
    const { stdout } = await run(binary, args, { windowsHide: true });
    const image = nativeImage.createFromBuffer(await readFile(png), { scaleFactor: scale });
    if (image.isEmpty()) throw new Error('Inuit returned an unreadable PNG');
    const events = stdout.split(/\r?\n/).filter(Boolean).map(line => JSON.parse(line));
    return { image, tree: JSON.parse(await readFile(tree, 'utf8')), events };
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
};
