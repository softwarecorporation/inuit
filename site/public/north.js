const landscape = document.querySelector('.landscape');
landscape.onclick = () => {
  const day = document.body.classList.toggle('day');
  landscape.setAttribute('aria-pressed', day);
  landscape.querySelector('span').textContent = day ? 'Switch to night' : 'Switch to daylight';
};

const layers = document.querySelectorAll('figcaption button');
const bounds = document.querySelectorAll('#layout rect');
layers.forEach((button, i) => {
  button.onclick = () => {
    layers.forEach((layer, j) => {
      layer.setAttribute('aria-pressed', i === j);
      bounds[j].style.display = i === j ? 'block' : 'none';
    });
    document.querySelector('output').value = `${bounds[i].getAttribute('width')} × ${bounds[i].getAttribute('height')} pt`;
  };
});

// Keep links to the original scrolling scenes working.
const scene = location.hash.slice(1);
if (['intro', 'wave', 'beat'].includes(scene)) location.replace('/demos/#' + scene);
if (['speed', 'engines'].includes(scene)) location.replace('/benchmarks/#' + scene);
