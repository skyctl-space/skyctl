// Renders the mockup pages to PNG at the device's size: node render.mjs [file.html ...] (all *.html here when none is given).
// A page whose name has "-phone" is 390 x 844, any other 1180 x 820. Uses Playwright from this checkout's web/, or the main
// checkout's when this is a worktree under .local/ (or SKYCTL_WEB); browsers from PLAYWRIGHT_BROWSERS_PATH.
import { createRequire } from 'module'
import path from 'path'
import { fileURLToPath } from 'url'
import fs from 'fs'
const here = path.dirname(fileURLToPath(import.meta.url))
const webs = [process.env.SKYCTL_WEB, '../../../web/', '../../../../../web/'].filter(Boolean).map(w => w.startsWith('/') ? w : fileURLToPath(new URL(w, import.meta.url)))
const web = webs.find(w => fs.existsSync(path.join(w, 'node_modules', '@playwright', 'test')))
const require = createRequire(path.join(web, 'package.json'))
const { chromium } = require('@playwright/test')
const files = process.argv.slice(2).length ? process.argv.slice(2) : fs.readdirSync(here).filter(f => f.endsWith('.html')).map(f => path.join(here, f))
const b = await chromium.launch()
for (const f of files) {
  const phone = /-phone\.html$/.test(f)
  const p = await b.newPage({ viewport: phone ? { width: 390, height: 844 } : { width: 1180, height: 820 }, deviceScaleFactor: 1 })
  await p.goto('file://' + path.resolve(f))
  await p.waitForTimeout(100)
  const out = f.replace(/\.html$/, '.png')
  await p.screenshot({ path: out })
  await p.close()
  console.log(path.basename(out))
}
await b.close()
