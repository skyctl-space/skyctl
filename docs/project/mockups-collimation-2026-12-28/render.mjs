// Renders the mockup pages to PNG: node render.mjs <width> file.html ...  (Playwright's Chromium from the main checkout's web/, or SKYCTL_WEB)
import { createRequire } from 'module'
import path from 'path'
import { fileURLToPath } from 'url'
import fs from 'fs'
// this checkout's web/, or the main checkout's when this is a worktree under .local/ (or SKYCTL_WEB)
const webs = [process.env.SKYCTL_WEB, '../../../web/', '../../../../../web/'].filter(Boolean).map(w => w.startsWith('/') ? w : fileURLToPath(new URL(w, import.meta.url)))
const web = webs.find(w => fs.existsSync(path.join(w, 'node_modules', '@playwright', 'test')))
const require = createRequire(path.join(web, 'package.json'))
const { chromium } = require('@playwright/test')
const [w, ...files] = process.argv.slice(2)
const b = await chromium.launch()
const p = await b.newPage({ viewport: { width: Number(w), height: 800 }, deviceScaleFactor: 1 })
for (const f of files) {
  await p.goto('file://' + path.resolve(f))
  await p.waitForTimeout(150)
  const out = f.replace(/\.html$/, '.png')
  await p.screenshot({ path: out, fullPage: true })
  console.log(out)
}
await b.close()
