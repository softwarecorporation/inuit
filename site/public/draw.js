const terrain = document.querySelector('#terrain');
function stroke(d, delay, width = 1, fill = 'none') {
  const path = document.createElementNS(terrain.namespaceURI, 'path');
  path.setAttribute('d', d);
  path.setAttribute('fill', fill);
  path.setAttribute('stroke-width', width);
  path.setAttribute('pathLength', 1);
  path.style.animationDelay = `${delay}s`;
  terrain.append(path);
  return path;
}

// Cross sections of three ridges, sampled from skyline to shoreline.
function ridge(points, rows, base, depth, color) {
  const columns = points.map(([x, y, drift]) => {
    const column = [];
    for (let i = 0; i <= rows; i++) {
      const t = i / rows;
      const bend = Math.sin(t * Math.PI);
      const u = x + drift * t + bend * (14 * Math.sin(10*t + x/70) + 5 * Math.sin(23*t + x/20));
      const v = y + (base - y) * t + bend * (12 * Math.cos(6*t + x/48) + 4 * Math.sin(x/9 + 14*t));
      column.push(`${u.toFixed(1)},${v.toFixed(1)}`);
    }
    return column;
  });
  const row = i => 'M' + columns.map(c => c[i]).join(' ');
  stroke(`${row(0)}V${base}H${points[0][0]}Z`, depth, 0, color);
  for (let i = 0; i < rows; i++) {
    stroke(row(i), depth + .55*i/rows, i === 0 ? 2.4 : 1.05);
  }
  for (let j = 1; j < columns.length; j++) {
    const a = columns[j-1], b = columns[j];
    if (points[j][1] > points[j-1][1] + 16) {
      stroke('M' + [...a, ...b.slice().reverse()].join(' ') + 'Z', depth + .3, 0, 'url(#hatch)');
    }
    stroke('M' + b.join(' '), depth + .4, .85);
  }
}
ridge([[440,550,0],[590,427,-40],[623,439,-26],[716,330,-48],[747,350,-45],
  [779,325,-40],[867,378,-10],[1030,315,0],[1193,303,0],[1270,224,12],
  [1296,238,18],[1380,161,22],[1470,239,20]], 23, 557, .08, '#edf7ff');
ridge([[420,566,0],[620,481,-70],[675,470,-69],[730,409,-64],[782,387,-70],
  [824,312,-64],[857,305,-62],[907,228,-50],[932,237,-48],[986,154,-35],
  [1021,220,-32],[1040,224,-22],[1095,318,-5],[1142,283,0],[1208,392,8],
  [1248,389,16],[1330,478,29],[1480,540,38]], 39, 567, .24, '#f5fcff');
ridge([[-30,444,0],[32,466,15],[81,462,23],[135,493,25],[210,511,29],
  [301,539,20],[401,544,23],[503,565,20],[666,572,0],[760,550,-6],[840,513,-20],
  [893,507,-26],[965,446,-30],[1021,421,-30],[1069,381,-24],[1112,411,-26],
  [1150,430,-24],[1210,413,-30],[1280,340,-30],[1310,347,-33],[1370,276,-35],
  [1404,282,-25],[1470,206,-20]], 32, 578, .42, '#ccedff');

stroke('M0 578H1440', .7, 2);
for (let i = 0; i < 125; i++) {
  const x = (i * 311) % 1440;
  const y = 581 + (i * 17 % 97) ** 2 / 80;
  stroke(`M${x} ${y}h${12 + (i * 59 % 138)}`, .7 + i/210, i%4 === 0 ? 1.6 : .8);
}
for (let i = 0; i < 17; i++) {
  const x = 1118 + 24 * Math.sin(i * 9);
  const w = 150 - i * 8;
  stroke(`M${x-w/2} ${583+i*6}h${w}`, .8 + i/40, 3).setAttribute('stroke', '#ff6939');
}
for (const [x,y,r] of [[730,174,18],[775,149,11],[789,190,8]]) {
  stroke(`M${x-r} ${y}q${r} 0 ${r} ${r/2}q0 -${r/2} ${r} -${r*.8}`, .6, 2.6);
}

const replay = document.querySelector('#replay');
replay.hidden = false;
replay.onclick = () => {
  for (const animation of document.querySelector('.hero').getAnimations({subtree:true})) {
    animation.currentTime = 0;
    animation.play();
  }
};
const observer = new IntersectionObserver(entries => {
  for (const entry of entries) {
    if (!entry.isIntersecting) continue;
    entry.target.classList.add('draw');
    observer.unobserve(entry.target);
  }
});
document.querySelectorAll('figure, h2').forEach(el => observer.observe(el));
