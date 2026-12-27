// Renders the mockup pages to PNG: node render.mjs <width> file.html ...  (Playwright's Chromium from web/)
import { createRequire } from 'module'
const require = createRequire(new URL('../../../../web/package.json', import.meta.url))
const { chromium } = require('@playwright/test')
const [w, ...files] = process.argv.slice(2)
const b = await chromium.launch()
const p = await b.newPage({ viewport: { width: Number(w), height: 800 }, deviceScaleFactor: 1 })
for (const f of files) {
  await p.goto('file://' + process.cwd() + '/' + f)
  await p.waitForTimeout(150)
  const out = '../' + f.replace(/\.html$/, '.png')
  await p.screenshot({ path: out, fullPage: true })
  console.log(out)
}
await b.close()
