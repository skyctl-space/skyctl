// Screenshots and picture sizes of every tab on a phone, for docs/project/mockups-landscape-phone-2026-12-29/.
// Run from web/ with a server on the simulators (SKYCTL_HOSTNAME=skybox) serving web/dist:
//   RF_URL=http://127.0.0.1:18301 PLAYWRIGHT_BROWSERS_PATH=<dir> node e2e/landscape-shots.mjs <out-dir> <prefix>
// The recording state is mocked on the WebSocket (nothing records), so the numbers are invented.
import { requireNeutralHost } from './neutral-host.mjs'
import { chromium } from '@playwright/test'
import fs from 'node:fs'

const base = process.env.RF_URL ?? 'http://127.0.0.1:18301'
await requireNeutralHost(base)
const out = process.argv[2] ?? 'shots'
const prefix = process.argv[3] ?? 'shot'
fs.mkdirSync(out, { recursive: true })
const sizes = [[390, 844], [844, 390], [932, 430], [667, 375]]
const tabs = ['camera', 'focus', 'aim', 'track', 'record', 'more']
const RECORDING = { state: 'bursts', burst: 2, bursts_total: 6, done: 84, total: 200, next_in_s: 12, eta_s: 540, buffer_queued: 6, buffer_capacity: 120, disk_mb_s: 38 }
const post = (path, data = {}) => fetch(`${base}/api${path}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(data) })
await fetch(`${base}/api/box`, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ setup: { step: 'done' } }) })
await post('/camera/open', { driver: 'simulator', id: 'sim0' })
await post('/mount/connect', { driver: 'simulator' })
await new Promise((r) => setTimeout(r, 3000))
const browser = await chromium.launch()
const result = []
for (const [width, height] of sizes) {
  for (const rec of [false, true]) {
    const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 2, hasTouch: true, isMobile: true, colorScheme: 'dark' })
    const page = await ctx.newPage()
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); if (rec) Object.assign(s.capture, RECORDING); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto(base)
    await page.evaluate(() => fetch('/api/ui', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key: 'ui.tour_seen', value: true }) }))
    await page.reload()
    for (const tab of tabs) {
      await page.getByRole('tab', { name: new RegExp('^' + tab, 'i') }).click()
      await page.waitForTimeout(700)
      const box = await page.locator('.live').first().boundingBox()
      const scroll = await page.evaluate(() => [document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth])
      result.push({ size: `${width}x${height}`, rec, tab, live: box && { x: Math.round(box.x), y: Math.round(box.y), w: Math.round(box.width), h: Math.round(box.height) }, pageScroll: scroll })
      await page.screenshot({ path: `${out}/${prefix}-${width}x${height}-${rec ? 'rec-' : ''}${tab}.png` })
    }
    await ctx.close()
  }
}
await browser.close()
fs.writeFileSync(`${out}/${prefix}-measurements.json`, JSON.stringify(result, null, 1))
console.log(result.map((r) => `${r.size} ${r.rec ? 'rec' : 'idle'} ${r.tab}: ${JSON.stringify(r.live)} scroll ${r.pageScroll}`).join('\n'))
