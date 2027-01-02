// Renders the boards to PNG in the folder above: node render.mjs [file.html ...] (all w*.html here when none is given).
// Uses Playwright from a checkout's web/ (SKYCTL_WEB, or ../../../../web from this folder), browsers from PLAYWRIGHT_BROWSERS_PATH.
import { createRequire } from 'module'
import path from 'path'
import fs from 'fs'
import { fileURLToPath } from 'url'
const here = path.dirname(fileURLToPath(import.meta.url))
const webs = [process.env.SKYCTL_WEB, path.join(here, '../../../../web')].filter(Boolean)
const web = webs.find(w => fs.existsSync(path.join(w, 'node_modules', '@playwright', 'test')))
const require = createRequire(path.join(web, 'package.json'))
const { chromium } = require('@playwright/test')
const files = process.argv.slice(2).length ? process.argv.slice(2) : fs.readdirSync(here).filter(f => /^w\d.*\.html$/.test(f))
const b = await chromium.launch()
for (const f of files) {
  const p = await b.newPage({ viewport: { width: 600, height: 600 }, deviceScaleFactor: 1 })
  p.on('pageerror', (e) => console.log(f, 'ERR', e.message))
  await p.goto('file://' + path.join(here, path.basename(f)))
  await p.addStyleTag({ content: '.toggle-red{display:none}' })
  const w = await p.evaluate(() => Math.ceil(Math.max(document.documentElement.scrollWidth, document.body.scrollWidth)))
  await p.setViewportSize({ width: w, height: 600 })
  await p.waitForTimeout(150)
  const out = path.join(here, '..', path.basename(f).replace(/\.html$/, '.png'))
  await p.screenshot({ path: out, fullPage: true })
  console.log(path.basename(out), w)
  await p.close()
}
await b.close()
