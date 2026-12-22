// Screenshots at 1180 x 820. From the repository root:
//   PLAYWRIGHT_BROWSERS_PATH=.local/playwright-browsers node docs/project/deep-sky/visual/shots.mjs
import { createRequire } from 'node:module'
import { fileURLToPath, pathToFileURL } from 'node:url'
import path from 'node:path'
const here = path.dirname(fileURLToPath(import.meta.url))
const { chromium } = createRequire(path.join(here, '../../../../web/package.json'))('@playwright/test')
const pages = ['00-language', '01-approved-vs-built', '02-topbar', '03-equipment', '04-equipment-sct', '05-equipment-readiness',
  '06-optical-setup', '07-monitor', '08-monitor-focus', '09-review', '10-logs', '11-equipment-sct-oag', '12-equipment-newton', '13-drawing-prompt', '14-drawing-preview', '15-equipment-redcat', '16-equipment-c11-picture']
const red = ['03-equipment', '07-monitor', '10-logs', '14-drawing-preview', '15-equipment-redcat', '16-equipment-c11-picture']
const b = await chromium.launch()
async function shot(name, hash, out) {
  const p = await b.newPage({ viewport: { width: 1180, height: 820 } })
  p.on('pageerror', (e) => console.log(name, 'ERR', e.message))
  await p.goto(pathToFileURL(path.join(here, name + '.html')).href + hash)
  await p.addStyleTag({ content: '.toggle-red{display:none}' })
  await p.waitForTimeout(250)
  // checks: buttons under 32 px drawn or clipped text in callouts
  const issues = await p.evaluate(() => {
    const o = []
    for (const e of document.querySelectorAll('.dev button')) { const r = e.getBoundingClientRect(); if (r.width && (r.right > 1181 || r.bottom > 821)) o.push('OUT ' + e.textContent.trim().slice(0, 24)) }
    for (const e of document.querySelectorAll('.dev .card, .dev .co')) { if (e.scrollHeight > e.clientHeight + 2 && getComputedStyle(e).overflow === 'hidden') o.push('CLIP ' + (e.querySelector('h3,.t')?.textContent || '').trim().slice(0, 30) + ' ' + e.scrollHeight + '>' + e.clientHeight) }
    const ws = document.querySelector('.dev .wsp')
    if (ws) o.push('controls ' + ws.querySelectorAll('button, .inp, .sw, a.link, .co, .seg button').length)
    return o
  })
  if (issues.length) console.log(name + hash, issues.join(' | '))
  await p.screenshot({ path: path.join(here, 'shots', out + '.png') })
  await p.close()
}
for (const n of pages) await shot(n, '', n)
for (const n of red) await shot(n, '#red', n + '-red')
await b.close()
