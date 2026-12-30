// Renders the boards to PNG in the folder above: node render.mjs [file.html ...] (all u*.html here when none is given).
// Uses Playwright from the main checkout's web/ (SKYCTL_WEB, or ../../../../web from this folder), browsers from PLAYWRIGHT_BROWSERS_PATH.
import { createRequire } from 'module'
import path from 'path'
import fs from 'fs'
import { fileURLToPath } from 'url'
const here = path.dirname(fileURLToPath(import.meta.url))
const webs = [process.env.SKYCTL_WEB, path.join(here, '../../../../web')].filter(Boolean)
const web = webs.find(w => fs.existsSync(path.join(w, 'node_modules', '@playwright', 'test')))
const require = createRequire(path.join(web, 'package.json'))
const { chromium } = require('@playwright/test')
const files = process.argv.slice(2).length ? process.argv.slice(2) : fs.readdirSync(here).filter(f => /^u\d.*\.html$/.test(f))
const b = await chromium.launch()
const p = await b.newPage({ viewport: { width: 1500, height: 800 }, deviceScaleFactor: 1 })
for (const f of files) {
  await p.goto('file://' + path.join(here, path.basename(f)))
  await p.waitForTimeout(100)
  const out = path.join(here, '..', path.basename(f).replace(/\.html$/, '.png'))
  await p.screenshot({ path: out, fullPage: true })
  console.log(path.basename(out))
}
await b.close()
