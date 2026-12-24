// Screenshots of every device frame and board, night and (for three pages) red, with a clipping check.
//   PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs [path to web/ with @playwright/test] [only pages whose name starts with this, e.g. 1]
import { createRequire } from 'node:module'
import { fileURLToPath, pathToFileURL } from 'node:url'
import path from 'node:path'
import fs from 'node:fs'
const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2] || path.join(here, '../../../web')
const { chromium } = createRequire(path.join(web, 'package.json'))('@playwright/test')
fs.mkdirSync(path.join(here, 'shots'), { recursive: true })
const pages = fs.readdirSync(here).filter((f) => /^\d\d-.*\.html$/.test(f) && f.startsWith(process.argv[3] || '')).map((f) => f.slice(0, -5))
const red = ['02-fleet-ipad', '07-joined-monitor', '09-phone', '14-one-monitor', '16-three-heads']
const b = await chromium.launch()
for (const name of pages) {
  for (const theme of red.includes(name) ? ['', '#red'] : ['']) {
    const p = await b.newPage({ viewport: { width: 1340, height: 900 } })
    p.on('pageerror', (e) => console.log(name, 'ERR', e.message))
    await p.goto(pathToFileURL(path.join(here, name + '.html')).href + theme)
    await p.addStyleTag({ content: '.toggle-red,.toggle-new{display:none}' })
    await p.waitForTimeout(200)
    const sfx = theme ? '-red' : ''
    const clips = await p.evaluate(() => {
      const out = []
      for (const d of document.querySelectorAll('.dev')) {
        const msg = []
        for (const e of d.querySelectorAll('.card .bd, .sc, .pop, .pop2, .task')) {
          if (e.scrollHeight > e.clientHeight + 2 && getComputedStyle(e).overflow !== 'visible') msg.push('CLIP ' + (e.closest('.card')?.querySelector('h3')?.textContent || e.className) + ` ${e.scrollHeight}>${e.clientHeight}`)
        }
        out.push(msg)
      }
      return out
    })
    const devs = await p.$$('.dev')
    if (name === '09-phone') {
      const box = await p.evaluate(() => { const r = document.querySelector('.dev').parentElement.getBoundingClientRect(); return { x: r.x, y: r.y, width: Math.min(r.width, 1300), height: r.height } })
      await p.screenshot({ path: path.join(here, 'shots', `${name}${sfx}.png`), clip: box })
    } else {
      for (const [k, d] of devs.entries()) await d.screenshot({ path: path.join(here, 'shots', `${name}-${k + 1}${sfx}.png`) })
    }
    const bw = await p.$('.boardw')
    if (bw) await bw.screenshot({ path: path.join(here, 'shots', `${name}-board${sfx}.png`) })
    if (!theme) clips.forEach((m, i) => console.log(`${name}-${i + 1}: ${m.join(' | ') || 'ok'}`))
    await p.close()
  }
}
await b.close()
