// Renders the mockup pages to PNG: cd src && node render.mjs .. file.html ...  (Google Chrome through Playwright)
import { createRequire } from 'module'
const require = createRequire(process.env.PW_FROM || '/Volumes/Extreme Pro/sunrust/web/package.json')
const { chromium } = require('playwright')
const [outDir, ...files] = process.argv.slice(2)
const b = await chromium.launch({ channel: 'chrome' })
const p = await b.newPage({ viewport: { width: 1200, height: 800 }, deviceScaleFactor: 1 })
for (const f of files) {
  await p.goto('file://' + process.cwd() + '/' + f)
  await p.waitForTimeout(150)
  const w = await p.evaluate(() => Math.ceil(document.querySelector('.board').scrollWidth + 60))
  await p.setViewportSize({ width: Math.max(w, 800), height: 800 })
  await p.waitForTimeout(100)
  const out = outDir + '/' + f.replace(/\.html$/, '.png')
  await p.screenshot({ path: out, fullPage: true })
  console.log(out)
}
await b.close()
