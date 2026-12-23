// Screenshots of every device frame (and the boards), with control counts and clipping checks.
//   PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs [path to web/ with @playwright/test]
import { createRequire } from 'node:module'
import { fileURLToPath, pathToFileURL } from 'node:url'
import path from 'node:path'
import fs from 'node:fs'
const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2] || path.join(here, '../../../../web')
const { chromium } = createRequire(path.join(web, 'package.json'))('@playwright/test')
fs.mkdirSync(path.join(here, 'shots'), { recursive: true })
const pages = fs.readdirSync(here).filter((f) => /^\d\d-.*\.html$/.test(f)).map((f) => f.slice(0, -5))
const red = ['04-sequence-night', '11-run-states']
const b = await chromium.launch()
for (const name of pages) {
  for (const theme of red.includes(name) ? ['', '#red'] : ['']) {
    const p = await b.newPage({ viewport: { width: 1240, height: 900 } })
    p.on('pageerror', (e) => console.log(name, 'ERR', e.message))
    await p.goto(pathToFileURL(path.join(here, name + '.html')).href + theme)
    await p.addStyleTag({ content: '.toggle-red,.toggle-new{display:none}' })
    await p.waitForTimeout(200)
    const info = await p.evaluate(() => {
      const out = []
      const C = 'button, .inp, .sw, a.link, .brow, summary, .row, .step, .tgt'
      document.querySelectorAll('.dev').forEach((d, i) => {
        const msg = []
        const ins = d.querySelector('.insp .bd, .mrail .bd, .sheet .insp')
        if (ins) {
          const all = [...ins.querySelectorAll('button, .inp, .sw, a.link, .brow, summary, .menu')]
          const before = all.filter((e) => !e.closest('details.adv') || e.tagName === 'SUMMARY')
          msg.push(`inspector ${before.length}`)
          const sc = ins.scrollHeight > ins.clientHeight + 2
          if (sc) msg.push(`inspector scrolls ${ins.scrollHeight}>${ins.clientHeight}`)
        }
        const ws = d.querySelector('.wsp')
        if (ws) msg.push(`workspace ${ws.querySelectorAll(C).length}`)
        for (const e of d.querySelectorAll('.card .bd, .pop, .sheet')) {
          if (e.classList.contains('scroll')) continue
          if (e.scrollHeight > e.clientHeight + 2 && getComputedStyle(e).overflow !== 'visible') msg.push('CLIP ' + (e.closest('.card')?.querySelector('h3')?.textContent || e.className) + ` ${e.scrollHeight}>${e.clientHeight}`)
        }
        const r = d.getBoundingClientRect()
        out.push({ i, msg, x: r.x, y: r.y, w: r.width, h: r.height })
      })
      const bw = document.querySelector('.boardw')
      return { devs: out, board: bw ? (() => { const r = bw.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height, h: r.height } })() : null }
    })
    const sfx = theme ? '-red' : ''
    if (info.board && !info.devs.length) {
      await p.setViewportSize({ width: 1240, height: Math.ceil(info.board.h + 60) })
      await p.screenshot({ path: path.join(here, 'shots', `${name}${sfx}.png`), clip: { x: info.board.x, y: info.board.y, width: info.board.width, height: info.board.height } })
    } else if (info.board) {
      await p.setViewportSize({ width: 1240, height: Math.ceil(info.board.y + info.board.h + 40) })
      await p.screenshot({ path: path.join(here, 'shots', `${name}-board${sfx}.png`), clip: { x: info.board.x, y: info.board.y, width: info.board.width, height: info.board.height } })
    }
    const devs = await p.$$('.dev')
    for (const [k, d] of devs.entries()) {
      await d.screenshot({ path: path.join(here, 'shots', `${name}-${k + 1}${sfx}.png`) })
      if (!theme) console.log(`${name}-${k + 1}: ${info.devs[k].msg.join(' | ')}`)
    }
    await p.close()
  }
}
await b.close()
