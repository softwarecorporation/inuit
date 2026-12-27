const seat = document.querySelector('#studio button');
const screens = document.querySelectorAll('#studio img');
const bindings = document.querySelectorAll('#view code');
seat.hidden = false;
seat.onclick = () => {
  const reserved = screens[0].hidden ? 0 : 1;
  screens.forEach((screen, i) => screen.hidden = bindings[i].hidden = i !== reserved);
  seat.setAttribute('aria-label', reserved ? 'Cancel booking' : 'Reserve a place');
  document.querySelector('#sdks output').value = `reserved = ${reserved}`;
};
