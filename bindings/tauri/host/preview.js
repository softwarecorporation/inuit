// Pass @tauri-apps/api/core's invoke and a 320 × 80 canvas.
export async function drawPreview(invoke, canvas, label) {
  const bytes = await invoke('inuit_preview', { label });
  const image = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
  try {
    canvas.getContext('2d').drawImage(image, 0, 0);
  } finally {
    image.close();
  }
}
