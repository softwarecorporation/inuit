const assert = require('node:assert/strict');
const { writeFile } = require('node:fs/promises');
const { resolve } = require('node:path');
const { app, BrowserWindow } = require('electron');
const { render } = require('./index.cjs');

app.commandLine.appendSwitch('force-device-scale-factor', '1');
app.whenReady().then(async () => {
  const root = resolve(__dirname, '../..');
  const options = {
    binary: resolve(root, 'target/debug/inuit'),
    font: resolve(root, 'examples/fonts/Geist-Regular.ttf'),
  };
  const atlas = await render(resolve(root, 'examples/companion/CompanionScreen.inui'), {
    ...options, scale: 2,
    context: require('../../examples/companion/context.json'),
    script: require('../../examples/companion/tap-items-1.json'),
  });
  assert.deepEqual(atlas.image.getSize(), { width: 390, height: 844 });
  assert.deepEqual(atlas.image.getScaleFactors(), [2]);
  assert.equal(atlas.events[0].event, 'choose:1');

  const field = resolve(root, 'examples/field/Search.inui');
  const size = { width: 390, height: 180 };
  const input = { ...options, ...size, context: require('../../examples/field/context.json') };
  const [before, after] = await Promise.all([
    render(field, input),
    render(field, { ...input, script: require('../../examples/field/type-files.json') }),
  ]);
  assert.deepEqual(before.events, []);
  assert.equal(after.events.at(-1).change, 'find');
  assert.equal(after.tree.accessibility.find(node => node.key === 'search').value, 'find');
  assert.notDeepEqual(before.image.toBitmap(), after.image.toBitmap());
  await assert.rejects(render(field + '.missing', options), /Command failed/);

  const win = new BrowserWindow({ ...size, useContentSize: true, show: false });
  const html = `<body style="margin:0"><img src="${after.image.toDataURL()}">`;
  await win.loadURL('data:text/html,' + encodeURIComponent(html));
  const capture = await win.webContents.capturePage();
  assert.deepEqual(capture.getSize(), size);
  assert.ok(capture.toBitmap().equals(after.image.toBitmap()), 'window pixels differ from Inuit');
  if (process.env.INUIT_CAPTURE) await writeFile(process.env.INUIT_CAPTURE, capture.toPNG());
  console.log(`Electron ${process.versions.electron}: choose:1, find, 390x180 pixel match`);
  app.exit(0);
}).catch(error => {
  console.error(error);
  app.exit(1);
});
