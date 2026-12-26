// Renders the mockup pages to PNG: node render.mjs <width> file.html ...  (uses the installed Google Chrome through Playwright)
import { createRequire } from 'module'
const require = createRequire('/Volumes/Extreme Pro/sunrust/web/package.json')
const { chromium } = require('playwright')
const [w, ...files] = process.argv.slice(2)
const b = await chromium.launch({ channel: 'chrome' })
const p = await b.newPage({ viewport: { width: Number(w), height: 800 }, deviceScaleFactor: 1 })
for (const f of files) {
  await p.goto('file://' + process.cwd() + '/' + f)
  await p.waitForTimeout(150)
  const out = '../' + f.replace(/\.html$/, '.png')
  await p.screenshot({ path: out, fullPage: true })
  console.log(out)
}
await b.close()
