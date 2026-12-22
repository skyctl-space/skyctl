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
  ['section-prominence', 'section-prominence-view.png', [640, 960, 1430]], // the Prominence view, lower on the home page (redacted by tools/redact-hero.mjs)
  ['lanes', 'disc-and-prominence.jpg', [640, 1100]],
  ['app-saturn', 'app-saturn-phone.jpg', [390, 780], { left: 0, top: 0, width: 1206, height: 2030 }], // Saturn recording on a phone in the red theme (2026-12-15); the status bar with the version is cut off
  ['moon-app', 'moon-app.webp', [720, 1240, 1860]], // a Moon calibration in the red night theme (2026-12-15), the whole screen
  ['skymap-demo', 'skymap-demo.jpg', [640, 960, 1430]], // the sky map demo in a browser (the original capture is lost: this is the published 1430 px picture, re-encoded here)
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

// Open Graph image, 1200x630: the prominence view with the guider on it on the right, the name and the line on the left.
const sun = await sharp(path.join(root, 'src', 'img-src', 'hero-app-view.png'))
  .resize({ width: 520, height: 378 }).toBuffer();
const mask = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="760" height="630"><defs><linearGradient id="g" x1="0" x2="1"><stop offset="0" stop-color="#0E0C0B" stop-opacity="1"/><stop offset="0.35" stop-color="#0E0C0B" stop-opacity="0"/></linearGradient></defs><rect width="760" height="630" fill="url(#g)"/></svg>`);
// The mark is ONE file, src/mark.svg: the build copies it to dist/favicon.svg (header, footer, tab icon); here it becomes the touch icon and sits in the Open Graph image.
const markSvg = fs.readFileSync(path.join(here, 'mark.svg'));
const frame = Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" width="528" height="386"><rect x="1" y="1" width="526" height="384" rx="8" fill="none" stroke="#8E8379" stroke-width="2"/></svg>');
const mark = (px) => sharp(markSvg, { density: 900 }).resize(px, px).png().toBuffer();
const text = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630">
<rect width="1200" height="630" fill="#0E0C0B"/>
<text x="124" y="102" font-family="Georgia, 'Times New Roman', serif" font-size="46" fill="#F3EBE2">SkyCtl</text>
<text font-family="Georgia, 'Times New Roman', serif" font-size="54" fill="#F3EBE2" letter-spacing="-1"><tspan x="64" y="290">Automate your</tspan><tspan x="64" y="356">astrophotography.</tspan></text>
<text x="64" y="500" font-family="Helvetica, Arial, sans-serif" font-size="26" fill="#B9ADA2">Open source. Run it from a phone,</text>
<text x="64" y="540" font-family="Helvetica, Arial, sans-serif" font-size="26" fill="#B9ADA2">script it, or let an AI help.</text>
</svg>`);
await sharp({ create: { width: 1200, height: 630, channels: 3, background: '#0E0C0B' } })
  .composite([{ input: text, left: 0, top: 0 }, { input: frame, left: 636, top: 126 }, { input: sun, left: 640, top: 130 }, { input: await mark(46), left: 64, top: 64 }])
  .jpeg({ quality: 80, mozjpeg: true }).toFile(path.join(dist, 'og-image.jpg'));
await sharp({ create: { width: 180, height: 180, channels: 3, background: '#0E0C0B' } })
  .composite([{ input: await mark(132), left: 24, top: 24 }]).png().toFile(path.join(dist, 'apple-touch-icon.png'));
fs.writeFileSync(path.join(here, 'img-manifest.json'), JSON.stringify(manifest, null, 1));
console.log('images done');
