// Renders the picker mockups (p01, p02) to PNG. Copy it into a checkout's web/ (so that Playwright resolves) and give it this src folder:
//   PLAYWRIGHT_BROWSERS_PATH=<dir> node render.mjs <this folder>/src
import { chromium } from '@playwright/test'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
const src = path.resolve(process.argv[2] ?? path.dirname(fileURLToPath(import.meta.url))), out = path.dirname(src)
const boards = [['p01-picker-phone', 390, 844], ['p01-picker-desktop', 1180, 820], ['p02-settings-display', 1440, 900]]
const b = await chromium.launch()
for (const [name, width, height] of boards) {
  const p = await b.newPage({ viewport: { width, height }, deviceScaleFactor: 2 })
  await p.goto('file://' + path.join(src, name + '.html')); await p.screenshot({ path: path.join(out, name + '.png') }); await p.close()
}
await b.close()
