const $ = selector => document.querySelector(selector);
// docs/benchmarks/renderers.md, December 24. The three columns share a zero baseline.
const timings = [
  ['µs', 322, 395, 2599], ['µs', 59, 283, 2571], ['ms', 19.9, 20.1, 57.3],
  ['µs', 408, 469, 2797], ['µs', 322, 395, 2635], ['µs', 109, 433, 317],
  ['MiB', 31.5, 44.4, 62.5], ['MiB', 102.3, 103.9, 123.1],
];
const metric = $('#metric');
metric.onchange = () => {
  const [unit, ...values] = timings[metric.selectedIndex];
  $('figure').innerHTML = ['Inuit', 'Rune', 'GPUI'].map((name, i) => `
    <div>${name}<svg aria-hidden="true"><line pathLength="1" y1="4" y2="4" x2="${100 * values[i] / Math.max(...values)}%"/></svg>
    <span>${values[i].toLocaleString('en-US')} ${unit}</span></div>`).join('');
};
metric.onchange();

// docs/design/coverage.md. An unstudied capability is not a missing one.
const studies = [
  ['B1', ['CPU','Metal','Vulkan','D3D','GL'], {
    Inuit: 'SSSMP', Rune: 'SSSSM', GPUI: 'PSSSS', Slint: 'SSSSS', Makepad: 'MSSSS',
    Skia: 'SSSSS', Impeller: 'MSS?S', Rive: 'MSSSS', WebRender: 'S???S', 'tiny-skia': 'SMMMM',
  }],
  // D3, D4, D6, D8, D9
  ['D3', ['Paths','Gradients','Images','Glyphs','Shaping'], {
    Inuit: 'SSSSP', Rune: 'SSSSS', GPUI: 'SSSSS', Skia: 'S?SSS', Impeller: 'SS?SM',
    Rive: 'SSSSM', WebRender: '?SSSM', 'Vello strips': 'SSSSM', 'tiny-skia': 'SSSMM', Slug: '???SS',
  }],
  // D11, D12, D13, D17, D18
  ['D11', ['Filters','Opacity','Transform','Damage','Tiles'], {
    Inuit: 'PSSPP', Rune: 'PPSSS', GPUI: 'PPM??', Skia: 'SSS??', Impeller: 'SSS??',
    WebRender: 'S?SSS', Masonry: '??SM?', 'Vello strips': 'PS???',
  }],
];
const key = {S: ['●','Supported'], P: ['◐','Partial'], M: ['–','Missing'], '?': ['?','Unverified']};
const study = $('#study');
study.onchange = () => {
  const [anchor, labels, rows] = studies[study.selectedIndex];
  $('#source').hash = anchor;
  $('thead tr').innerHTML = ['Renderer', ...labels].map(label => `<th>${label}</th>`).join('');
  $('tbody').replaceChildren();
  for (const [name, codes] of Object.entries(rows)) {
    const row = $('tbody').insertRow();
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
