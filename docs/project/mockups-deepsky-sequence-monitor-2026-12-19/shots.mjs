// Screenshots + checks. From this folder: PLAYWRIGHT_BROWSERS_PATH=<repo>/.local/pw node shots.mjs
import { createRequire } from 'node:module'
import { fileURLToPath, pathToFileURL } from 'node:url'
import path from 'node:path'
import fs from 'node:fs'
const here = path.dirname(fileURLToPath(import.meta.url))
const { chromium } = createRequire(path.join(here, '../../../web/package.json'))('@playwright/test')
const pages = JSON.parse(fs.readFileSync(path.join(here, 'pages.json')))
fs.mkdirSync(path.join(here, 'shots'), { recursive: true })
const b = await chromium.launch()
for (const p of pages) {
  const [w, h] = p.includes('tablet') ? [1180, 820] : [1440, 900]
  const pg = await b.newPage({ viewport: { width: w, height: h } })
  await pg.goto(pathToFileURL(path.join(here, p + '.html')).href)
  const r = await pg.evaluate(() => { const o = []; for (const e of document.querySelectorAll('button')) { const r = e.getBoundingClientRect(); if (r.width && (r.height < 44 || r.right > innerWidth + 1 || r.bottom > innerHeight + 1)) o.push('SMALL/OUT ' + e.textContent.trim().slice(0, 20) + ' ' + Math.round(r.width) + 'x' + Math.round(r.height)) } for (const e of document.querySelectorAll('.card,.tg,.tree,.chip,.map')) { if (e.scrollHeight > e.clientHeight + 2 && getComputedStyle(e).overflow === 'hidden' && e.matches('.card,.tree')) o.push('CLIP ' + e.className + ' ' + e.scrollHeight + '>' + e.clientHeight) } return o })
  r.forEach((x) => console.log(p, x))
  await pg.screenshot({ path: path.join(here, 'shots', p + '.png') })
  await pg.close()
}
await b.close()
