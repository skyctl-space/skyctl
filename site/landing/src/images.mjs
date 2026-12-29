// Converts the source pictures to AVIF, WebP and JPEG at a few widths and writes src/img-manifest.json.
// Run: node src/images.mjs   (needs sharp: tools/node_modules)
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, '..');
const require = createRequire(path.join(root, 'tools', 'package.json'));
const sharp = require('sharp');
const dist = path.resolve(root, process.env.SITE_OUT || 'dist'); // SITE_OUT=dist-hero writes a candidate next to dist
const out = path.join(dist, 'img');
fs.mkdirSync(out, { recursive: true });

// name, source file, widths
const jobs = [
  ['hero', 'sun-ha-processed.jpg', [640, 960, 1400]],
  ['saturn', 'saturn.jpg', [360]],
  ['app-track', 'app-track-phone.png', [390, 780], { left: 0, top: 0, width: 780, height: 1512 }], // the status bar (it carries a version number) is cut off
  ['app-record', 'app-record-phone.png', [390, 780], { left: 0, top: 0, width: 780, height: 1508 }], // the same cut
  ['app-desk', 'app-track-desktop.png', [720, 1240, 1860], { left: 0, top: 0, width: 2480, height: 1512 }], // the same cut, on a wide screen
  ['hero-view', 'hero-app-view.png', [640, 960, 1430]], // the home hero on a phone: the prominence view with the guider (redacted by tools/redact-hero.mjs)
  ['hero-full', 'hero-app-full.png', [720, 1400]], // the whole screen of the iPad, for wide screens
  ['section-prominence', 'section-prominence-view.png', [640, 960, 1430]], // the Prominence view, lower on the home page (the practice Sun: tools/capture-app.mjs)
  ['lanes', 'disc-and-prominence.jpg', [640, 1100]],
  ['app-saturn', 'app-saturn-phone.jpg', [390, 780], { left: 0, top: 0, width: 1206, height: 2030 }], // Saturn recording on a phone in the red theme (2026-12-15); the status bar with the version is cut off
  ['moon-app', 'moon-app.webp', [720, 1240, 1860]], // a Moon calibration in the red night theme (2026-12-15), the whole screen
  ['skymap-demo', 'skymap-demo.jpg', [640, 960, 1430]], // the sky map demo in a browser (the original capture is lost: this is the published 1430 px picture, re-encoded here)
  // The SkyCtl Imager page (/imager/). The window is the built window with its test data (skyctl-imager docs/screens/library-window/L02-connect.png);
  // the two board photos are skyctl-imager's ui-assets/cm4/ (the owner's own unit, serial sticker blurred, no metadata).
  ['imager-window', 'imager-window-connect.png', [720, 1100]],
  ['imager-cm4-board', 'imager-cm4-board.jpg', [480, 900]],
  ['imager-cm4-pads', 'imager-cm4-pads.jpg', [480, 840]],
];
const manifest = {};
for (const [name, file, widths, crop] of jobs) {
  const src0 = path.join(root, 'src', 'img-src', file);
  const src = crop ? await sharp(src0).extract(crop).toBuffer() : src0;
  const meta = await sharp(src).metadata();
  const entry = { w: meta.width, h: meta.height, widths: [], };
  for (const w of widths) {
    const width = Math.min(w, meta.width);
    const h = Math.round((meta.height * width) / meta.width);
    const base = sharp(src).resize({ width });
    await base.clone().avif({ quality: 52, effort: 6 }).toFile(path.join(out, `${name}-${width}.avif`));
    await base.clone().webp({ quality: 74 }).toFile(path.join(out, `${name}-${width}.webp`));
    await base.clone().jpeg({ quality: 72, mozjpeg: true }).toFile(path.join(out, `${name}-${width}.jpg`));
    entry.widths.push({ width, height: h });
  }
  manifest[name] = entry;
}

// The mark is ONE file, src/mark.svg: the build copies it to dist/favicon.svg (header, footer, tab icon); here it becomes the touch icon, and tools/og-card.mjs draws it on the share card.
const markSvg = fs.readFileSync(path.join(here, 'mark.svg'));
const mark = (px) => sharp(markSvg, { density: 900 }).resize(px, px).png().toBuffer();
// Open Graph image, 1200x630: drawn by tools/og-card.mjs (the site's fonts need a browser).
await sharp(path.join(here, 'img-src', 'og-card.png')).jpeg({ quality: 85, mozjpeg: true }).toFile(path.join(dist, 'og-image.jpg'));
await sharp({ create: { width: 180, height: 180, channels: 3, background: '#0E0C0B' } })
  .composite([{ input: await mark(132), left: 24, top: 24 }]).png().toFile(path.join(dist, 'apple-touch-icon.png'));
fs.writeFileSync(path.join(here, 'img-manifest.json'), JSON.stringify(manifest, null, 1));
console.log('images done');
