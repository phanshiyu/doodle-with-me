// A pasted image too large for the app is drawn again smaller, with the same shape, until it fits.

/** How much smaller each try is than the one before. */
const STEP = 0.75;
const MOST_TRIES = 10;
const QUALITY = 0.85;

/** The image as a data URL of at most `most` characters, or nothing if it can't be made to fit. */
export async function shrunk(data: string, most: number): Promise<string | undefined> {
  const image = new Image();
  image.src = data;
  try {
    await image.decode();
  } catch {
    return undefined;
  }
  const canvas = document.createElement("canvas");
  // The first try aims a little under the size asked for.
  let scale = Math.min(1, Math.sqrt(most / data.length));
  for (let tries = 0; tries < MOST_TRIES; tries += 1, scale *= STEP) {
    canvas.width = Math.round(image.naturalWidth * scale);
    canvas.height = Math.round(image.naturalHeight * scale);
    const context = canvas.getContext("2d");
    if (context === null || canvas.width === 0 || canvas.height === 0) return undefined;
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    let made = canvas.toDataURL("image/webp", QUALITY);
    // Safari makes a PNG when asked for webp. A jpeg has nothing see-through, so it gets paper.
    if (!made.startsWith("data:image/webp")) {
      context.globalCompositeOperation = "destination-over";
      context.fillStyle = "white";
      context.fillRect(0, 0, canvas.width, canvas.height);
      made = canvas.toDataURL("image/jpeg", QUALITY);
    }
    if (made.length <= most) return made;
  }
  return undefined;
}
