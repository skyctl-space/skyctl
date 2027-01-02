#!/usr/bin/env node
// Renders the macOS disk image's background from its source, desktop/shell/dmg/background.svg, into background.png (660 x 400)
// and background@2x.png (1320 x 800) beside it; scripts/make-macos-dmg.sh joins the two into one TIFF. Edit the SVG, then:
//   (cd web && npm ci)                 # once: the browser tests' Playwright, and its Chromium (npx playwright install chromium)
//   node desktop/shell/dmg/render.mjs
// Run it on a Mac: the SVG's text is set in the system font (-apple-system), which is what the Finder window sits in; elsewhere a
// fallback font would be drawn. Commit the SVG and both PNGs together.
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '../../..');
const dir = join(root, 'desktop/shell/dmg');
const { chromium } = createRequire(join(root, 'web/package.json'))('@playwright/test');

if (process.platform !== 'darwin') console.warn('not on a Mac: the text will be drawn in a fallback font');
const svg = readFileSync(join(dir, 'background.svg'), 'utf8');
const [, w, h] = svg.match(/<svg[^>]*\swidth="(\d+)"[^>]*\sheight="(\d+)"/).map(Number);
const browser = await chromium.launch();
try {
  for (const [scale, name] of [[1, 'background.png'], [2, 'background@2x.png']]) {
    const page = await browser.newPage({ viewport: { width: w, height: h }, deviceScaleFactor: scale });
    await page.setContent(`<!doctype html><style>html,body{margin:0;background:#0E0C0B}svg{display:block}</style>${svg}`);
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({ path: join(dir, name), clip: { x: 0, y: 0, width: w, height: h } });
    await page.close();
    console.log(`${name}: ${w * scale} x ${h * scale}`);
  }
} finally {
  await browser.close();
}
