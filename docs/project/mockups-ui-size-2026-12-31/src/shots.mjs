// Mockup screenshots: the built app on the simulators with a prototype stylesheet injected (see ../README.md)
import { chromium } from '@playwright/test'
import fs from 'node:fs'
const out = process.argv[2]; const cssDir = process.argv[3]; fs.mkdirSync(out, { recursive: true })
const SOLAR = 'http://127.0.0.1:18431', DEEP = 'http://127.0.0.1:18432'
const css = (n) => n ? fs.readFileSync(`${cssDir}/${n}.css`, 'utf8') : ''
const b = await chromium.launch()
const scrub = (p) => p.evaluate(() => { const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT); let n; while ((n = w.nextNode())) { if (/\.local\b/.test(n.nodeValue)) n.nodeValue = n.nodeValue.replace(/[A-Za-z0-9-]+\.local/g, 'skyctl.local') } })
const measure = (p) => p.evaluate(() => { const g = (s) => { const e = document.querySelector(s); return e ? Math.round(e.getBoundingClientRect().height) : null }; const pic = document.querySelector('.stage, .live'); const r = pic?.getBoundingClientRect(); return { top: g('.top'), tabs: g('.tabs'), sbar: g('.sbar'), panel: g('.panel'), pic: r ? `${Math.round(r.width)}x${Math.round(r.height)}` : null, overflow: document.documentElement.scrollHeight - innerHeight } })
const res = {}
async function shot(name, base, vp, touch, cssName, tab, density) {
  const ctx = await b.newContext({ viewport: vp, deviceScaleFactor: 2, isMobile: touch && vp.width < 700, hasTouch: touch, colorScheme: 'dark' })
  const p = await ctx.newPage(); await p.goto(base + '/'); await p.waitForTimeout(2200)
  if (cssName) await p.addStyleTag({ content: css(cssName) })
  if (density) await p.evaluate((d) => { document.documentElement.dataset.density = d }, density)
  if (tab) { const t = p.getByRole('tab', { name: new RegExp('^' + tab) }); if (await t.count()) await t.first().click() }
  await p.waitForTimeout(800); await scrub(p)
  res[name] = await measure(p)
  await p.screenshot({ path: `${out}/${name}.png` }); await ctx.close()
}
const phone = { width: 390, height: 844 }, laptop = { width: 1440, height: 900 }, ipad = { width: 1180, height: 820 }
for (const [lvl, c] of [['gloves', null], ['standard', 'standard'], ['compact', 'compact-touch']]) await shot(`phone-solar-camera-${lvl}`, SOLAR, phone, true, c, 'Camera')
for (const [lvl, c] of [['gloves', null], ['standard', 'standard'], ['compact', 'compact-touch']]) await shot(`phone-solar-aim-${lvl}`, SOLAR, phone, true, c, 'Aim')
for (const [lvl, c] of [['gloves', null], ['standard', 'standard'], ['compact', 'compact']]) await shot(`laptop-solar-aim-${lvl}`, SOLAR, laptop, false, c, 'Aim')
for (const [lvl, d] of [['gloves', 'gloves'], ['standard', 'touch'], ['compact', 'fine']]) await shot(`ipad-deepsky-monitor-${lvl}`, DEEP, ipad, true, null, null, d)
fs.writeFileSync(`${out}/measure.json`, JSON.stringify(res, null, 1)); console.log(JSON.stringify(res, null, 1))
await b.close()
