// Regenerates every PNG/ICO of the SkyCtl icon from the SVGs in this folder.
//   cd web && npm ci && cd ..
//   node assets/brand/render.mjs                      (uses Playwright's own Chromium: `npx playwright install chromium`)
//   CHROME=/path/to/chrome node assets/brand/render.mjs   (or any installed Chrome/Chromium)
// Outputs go to web/public (the app) and docs/img (the manual's favicon). Nothing else reads the PNGs.
import { createRequire } from 'node:module'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const root = path.resolve(here, '..', '..')
const { chromium } = createRequire(path.join(root, 'web', 'package.json'))('playwright-core')

const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : {})
const page = await browser.newPage({ deviceScaleFactor: 1 })

async function png(svg, size) {
  await page.setViewportSize({ width: size, height: size })
  const data = Buffer.from(fs.readFileSync(path.join(here, svg))).toString('base64')
  await page.setContent(`<body style="margin:0;background:transparent"><img src="data:image/svg+xml;base64,${data}" width="${size}" height="${size}" style="display:block"></body>`)
  await page.waitForFunction(() => document.images[0].complete)
  return page.screenshot({ omitBackground: true, type: 'png' })
}
const out = (rel, buf) => fs.writeFileSync(path.join(root, rel), buf)

// the Home Screen and install icons: the badge on the dark tile
out('web/public/apple-touch-icon.png', await png('tile-square.svg', 180)) // iOS rounds it itself: full bleed
out('web/public/icon-192.png', await png('tile.svg', 192))
out('web/public/icon-512.png', await png('tile.svg', 512))
out('web/public/icon-maskable-512.png', await png('tile-maskable.svg', 512)) // badge inside the 80 % safe zone

// the manual's tab icon: an .ico with the 16, 32 and 48 px images of the small variant (PNG inside)
const sizes = [16, 32, 48]
const imgs = []
for (const s of sizes) imgs.push(await png('mark-small.svg', s))
const head = Buffer.alloc(6 + 16 * sizes.length)
head.writeUInt16LE(1, 2)
head.writeUInt16LE(sizes.length, 4)
let off = head.length
sizes.forEach((s, i) => {
  const e = 6 + 16 * i
  head.writeUInt8(s, e); head.writeUInt8(s, e + 1)
  head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6)
  head.writeUInt32LE(imgs[i].length, e + 8); head.writeUInt32LE(off, e + 12)
  off += imgs[i].length
})
out('docs/img/favicon.ico', Buffer.concat([head, ...imgs]))

await browser.close()
console.log('done')
