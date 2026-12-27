const $ = selector => document.querySelector(selector);
const observations = {
  edit: 'Inuit had the fastest median label edit in our Metal test. We timed submission, before the frame reached the display.',
  unchanged: 'With the same list on screen, Inuit submitted the next frame fastest. The median fell to 59 µs.',
  first: 'The first submission includes Metal setup. Inuit and Rune finished just 0.2 ms apart at the median. Their ranges overlapped.',
  tail: 'In the middle run, Inuit submitted 95% of edits in 408 µs or less. Its range overlapped Rune’s.',
  cpu: 'Inuit used the least processor time per edit. This counts work across all the app’s threads.',
  gpu: 'Inuit had the lowest median GPU time per edit, but its range overlapped Rune’s. GPUI beat Rune here.',
  rss: 'Inuit used the least RAM at its peak. Rune used 12.9 MiB more. GPUI used nearly twice as much as Inuit.',
  footprint: 'The system’s broader measure of memory puts the leaders closer together. Just 1.6 MiB separated Inuit and Rune.',
};

// Use the same values for the scroll sequence and the printable table.
const tests = [...$('#readings tbody').rows];
const stops = $('#stops');
const jumps = tests.map(({dataset, cells}, i) => {
  const stop = document.createElement('div');
  stop.id = dataset.test;
  stops.append(stop);
  const jump = document.createElement('a');
  jump.href = '#' + stop.id;
  jump.title = cells[0].firstChild.data.trim();
  jump.textContent = String(i + 1).padStart(2, '0');
  jump.setAttribute('aria-label', jump.textContent + ' ' + jump.title);
  $('#jump').append(jump);
  return jump;
});
const columns = [...$('#readings thead tr').cells].slice(1).map(cell => {
  const column = document.createElement('div');
  column.innerHTML = '<div class="bar" aria-hidden="true"></div><span></span><strong></strong><small></small>';
  column.querySelector('span').textContent = cell.textContent;
  $('.pin .columns').append(column);
  return column;
});
let active = -1;
function update() {
  const {top, height} = stops.getBoundingClientRect();
  if (!height) return; // Print uses the table instead of the scrolling chart.
  const index = Math.max(0, Math.min(tests.length - 1, Math.round(-top * tests.length / height)));
  if (index === active) return;
  active = index;
  const {dataset, cells} = tests[index];
  const unit = cells[0].querySelector('small').textContent;
  const values = [...cells].slice(1).map(cell => parseFloat(cell.textContent));
  const max = Math.max(...values);
  $('#story h2').textContent = dataset.test === 'edit' ? `${values[0]} ${unit}.` : jumps[index].title + '.';
  $('#story p').textContent = observations[dataset.test];
  columns.forEach((column, i) => {
    column.style.setProperty('--level', `${100 * values[i] / max}%`);
    column.querySelector('strong').textContent = `${values[i].toLocaleString('en-US')} ${unit}`;
    column.querySelector('small').textContent = cells[i + 1].querySelector('small').textContent;
  });
  jumps.forEach((link, i) => link.setAttribute('aria-current', index === i ? 'step' : 'false'));
  $('#previous').href = jumps[index - 1]?.hash || '#speed';
  $('#previous').hidden = !index;
  $('#forward').href = jumps[index + 1]?.hash || '#live';
  $('#forward').textContent = index === tests.length - 1 ? 'Time it ↓' : 'Scroll ↓';
}
$('.pin').hidden = false;
update();
addEventListener('scroll', update, {passive: true});
new ResizeObserver(update).observe(stops);

// docs/design/coverage.md. An unstudied capability is not a missing one.
const studies = [
  // B5, B1, B2, B4
  ['B1', ['CPU','Metal','Vulkan','GL'], 'Inuit draws directly with Metal and Vulkan. Its software painter runs without a GPU. GL includes OpenGL ES, optional on x86-64 Linux.', {
    Inuit: 'SSSP', Rune: 'SSSM', GPUI: 'PSSS', Slint: 'SSSS', Makepad: 'MSSS',
    Skia: 'SSSS', Impeller: 'MSSS', Rive: 'MSSS', WebRender: 'S??S', 'tiny-skia': 'SMMM',
  }],
  // D3, D4, D6, D8, D9
  ['D3', ['Paths','Gradients','Images','Glyphs','Shaping'], 'Inuit shapes text on native hosts. Its freestanding guest still needs the caller to supply memory for shaping.', {
    Inuit: 'SSSSP', Rune: 'SSSSS', GPUI: 'SSSSS', Skia: 'S?SSS', Impeller: 'SS?SM',
    Rive: 'SSSSM', WebRender: '?SSSM', 'Vello strips': 'SSSSM', 'tiny-skia': 'SSSMM', Slug: '???SS',
  }],
  // D11, D12, D13, D17, D18
  ['D11', ['Filters','Opacity','Transform','Damage','Tiles'], 'Rune and WebRender reuse painted tiles as you scroll. Inuit’s optional software cache reuses bands of visible pixels.', {
    Inuit: 'PSSPP', Rune: 'PPSSS', GPUI: 'PPM??', Skia: 'SSS??', Impeller: 'SSS??',
    WebRender: 'S?SSS', Masonry: '??SM?', 'Vello strips': 'PS???',
  }],
  // W1, W5, W6, W3, W4
  ['W1', ['macOS','Linux','Windows','iOS','Android'], 'Inuit draws on iOS and Android. The study covers an iPhone and an Android emulator, with hardware touch still unverified.', {
    Inuit: 'SPPPP', Rune: 'SSSPP', GPUI: 'SSSPM', Makepad: 'SSSSS', 'Native UI': 'SSSSS',
    Masonry: 'PPP?P', Fabric: '???SS', Halcyon: 'SPSPM', Impeller: 'PPPPP',
  }],
  // L1, L2, L3, L5, L8
  ['L1', ['Flex','Grid','Wrap','Scroll','Corners'], 'Inuit and Rune can clip child elements to a parent’s rounded corners. In the GPUI study, children had a rectangular mask.', {
    Inuit: 'SSSSS', Rune: 'SSSSS', GPUI: 'SSSSM', Masonry: 'P?S??', Fabric: 'P?SP?',
    'Native UI': 'PPSP?', Clay: 'PMPS?', Slint: 'SS???', Iced: 'S?S??', Halcyon: 'SMSPP',
  }],
];
const key = {S: ['●','Supported'], P: ['◐','Partial'], M: ['–','Missing'], '?': ['?','Unverified']};
const study = $('#study');
study.onchange = () => {
  const [anchor, labels, finding, rows] = studies[study.selectedIndex];
  $('#source').hash = anchor;
  $('#finding').textContent = finding;
  $('#engines thead tr').innerHTML = ['Renderer', ...labels].map(label => `<th>${label}</th>`).join('');
  const body = $('#engines tbody');
  body.replaceChildren();
  for (const [name, codes] of Object.entries(rows)) {
    const row = body.insertRow();
    row.append(document.createElement('th'));
    row.firstChild.textContent = name;
    for (const code of codes) {
      const cell = row.insertCell();
      const [mark, label] = key[code];
      cell.textContent = mark;
      cell.setAttribute('aria-label', label);
      cell.title = label;
    }
  }
};
study.onchange();
$('#engines').hidden = false;
