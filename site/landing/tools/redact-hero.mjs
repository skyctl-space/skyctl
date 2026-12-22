// Makes the pictures that come from the owner's iPad screenshots (user-shots/). Each job has its own output names.
// Removed from both: the iPad status strip (time, date, battery), the bottom status bar (version, build hash) and the
// pointing box (RA, Dec, altitude, azimuth, meridian time: they give away the place), painted over with a plain panel.
import { createRequire } from 'node:module'; import path from 'node:path'; import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url)); const root = path.join(here, '..');
const sharp = createRequire(path.join(here, 'package.json'))('sharp');
const jobs = [
  // the home hero: the Sun's disc, no coronagraph (the panel is grey, the disc is grey there)
  { src: 'recording-guiding-sun-disc-0817.png', fill: '#1d1d1d', view: 'hero-app-view.png', full: 'hero-app-full.png' },
  // the section "the whole observatory on one screen": the Prominence view (the panel is the black sky)
  { src: 'recording-guiding-prominence-0818.png', fill: '#000', view: 'section-prominence-view.png' },
];
for (const j of jobs) {
  const src = path.join(root, 'user-shots', j.src);
  const box = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="2360" height="1640"><rect x="219" y="1036" width="336" height="184" rx="10" fill="${j.fill}"/></svg>`);
  // the part of the box that sat on the light gap left of the picture is painted with that gap's own colour
  const gap = await sharp(src).extract({ left: 185, top: 1036, width: 1, height: 190 }).resize({ width: 34, height: 190, fit: 'fill', kernel: 'nearest' }).toBuffer();
  const base = await sharp(src).composite([{ input: gap, left: 185, top: 1036 }, { input: box }]).png().toBuffer();
  await sharp(base).extract({ left: 193, top: 185, width: 1430, height: 1040 }).toFile(path.join(root, 'src/img-src', j.view));
  if (j.full) await sharp(base).extract({ left: 0, top: 62, width: 2360, height: 1408 }).toFile(path.join(root, 'src/img-src', j.full));
}
