// Checks every device frame of the pages in the night and the red theme: text under 12 px, text contrast under 4.5:1
// against the ground it sits on, and anything drawn outside its card or its frame (clipped or overflowing).
// Usage: PLAYWRIGHT_BROWSERS_PATH=<dir> node check.mjs <path to web/>
// The approved chrome the pages reuse is reported apart (rail and phone-bar labels, badges: DESIGN.md's own exceptions).
import fs from 'node:fs'; import path from 'node:path'; import { pathToFileURL, fileURLToPath } from 'node:url'
const here = path.dirname(fileURLToPath(import.meta.url))
const web = process.argv[2] ?? path.join(here, '..', '..', '..', 'web')
const { chromium } = await import(pathToFileURL(path.join(web, 'node_modules', 'playwright', 'index.mjs')).href)
const list = fs.readFileSync(path.join(here, 'shots.txt'), 'utf8').trim().split('\n').map((l) => l.split(' ')[0])
const b = await chromium.launch(); const p = await b.newPage({ viewport: { width: 1500, height: 1000 } })
let bad = 0
for (const file of list) {
  for (const red of [false, true]) {
    await p.goto('about:blank'); await p.goto(pathToFileURL(path.join(here, file + '.html')).href + (red ? '#red' : '')); await p.waitForTimeout(200)
    const res = await p.evaluate(() => {
      const out = { small: [], chrome: [], contrast: [], clip: [], dim: [] }
      const lum = (c) => { const m = c.match(/[\d.]+/g).map(Number); const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4 }; return [0.2126 * f(m[0]) + 0.7152 * f(m[1]) + 0.0722 * f(m[2]), m[3] ?? 1] }
      const ground = (el) => { for (let e = el; e; e = e.parentElement) { const bg = getComputedStyle(e).backgroundColor; const a = bg.match(/[\d.]+/g); if (a && (a[3] === undefined || Number(a[3]) > 0.5)) return bg } return 'rgb(14,12,11)' }
      const chromeSel = '.rail, .pbar, .badge, .tax, .logo, .rig, .clock, .runbar, .stat, .top2'
      document.querySelectorAll('.dev').forEach((dev, di) => {
        const dr = dev.getBoundingClientRect()
        const walker = document.createTreeWalker(dev, NodeFilter.SHOW_TEXT)
        for (let n = walker.nextNode(); n; n = walker.nextNode()) {
          const t = n.textContent.trim(); if (!t) continue
          const el = n.parentElement; const cs = getComputedStyle(el)
          if (cs.display === 'none' || cs.visibility === 'hidden') continue
          const fs = parseFloat(cs.fontSize)
          const inSvg = el.closest('svg')
          const where = `${di + 1}: "${t.slice(0, 40)}"`
          if (fs < 11.95) (el.closest(chromeSel) ? out.chrome : out.small).push(`${where} ${fs}px`)
          const r = el.getBoundingClientRect()
          if (r.width && (r.right > dr.right + 1 || r.bottom > dr.bottom + 1 || r.left < dr.left - 1)) out.clip.push(`${where} outside the frame`)
          const card = el.closest('.card, .tsheet, .pop3')
          if (card && !inSvg) { const cr = card.getBoundingClientRect(); if (r.width && (r.bottom > cr.bottom + 1 || r.right > cr.right + 1)) out.clip.push(`${where} outside its card`) }
          if (!inSvg && !el.closest('.chip, .pic, .tl, .picbox')) {
            const [lf] = lum(cs.color); const [lb] = lum(ground(el))
            const ratio = (Math.max(lf, lb) + 0.05) / (Math.min(lf, lb) + 0.05)
            if (ratio < 4.5 && !el.closest('button.pri, .seg button.on')) {
              // the red theme's dim ink (#e00000, 4.1:1) and greyed ink (#c00000, 3.2:1) are DESIGN.md's palette: counted apart
              if ((cs.color === 'rgb(224, 0, 0)' && ratio >= 4) || (cs.color === 'rgb(192, 0, 0)' && ratio >= 3)) out.dim.push(where); else out.contrast.push(`${where} ${ratio.toFixed(2)}`)
            }
          }
        }
      })
      return out
    })
    const tag = `${file}${red ? ' red' : ''}`
    for (const k of ['small', 'clip', 'contrast']) for (const m of res[k]) { console.log(`${tag} ${k} ${m}`); bad++ }
    if (res.dim.length) console.log(`${tag} dim and greyed ink of the approved red palette (#e00000 4.1:1, #c00000 3.2:1): ${res.dim.length} texts`)
    if (res.chrome.length) console.log(`${tag} approved chrome under 12 px: ${res.chrome.length} (rail, phone bar, badges)`)
  }
}
await b.close()
console.log(bad ? `${bad} problems` : 'no problems')
process.exit(bad ? 1 : 0)
