// Screenshots of the Record tab, the recording bar and the status-bar messages, on the simulators, for docs/project/mockups/record-tab/built/.
// Run from web/ with a server on the simulators serving web/dist:
//   RF_URL=http://127.0.0.1:18172 PLAYWRIGHT_BROWSERS_PATH=<dir> node e2e/record-tab-shots.mjs <out-dir>
// The recording states are mocked on the WebSocket (nothing records), so the numbers are invented.
import { requireNeutralHost } from './neutral-host.mjs'
import { chromium } from '@playwright/test'
import fs from 'node:fs'

const base = process.env.RF_URL ?? 'http://127.0.0.1:18172'
await requireNeutralHost(base)
const out = process.argv[2] ?? 'shots'
fs.mkdirSync(out, { recursive: true })
const sizes = { phone: { width: 390, height: 844 }, tablet: { width: 1180, height: 820 } }

const RECORDING = { state: 'bursts', burst: 2, bursts_total: 6, done: 84, total: 200, next_in_s: 12, eta_s: 540, buffer_queued: 6, buffer_capacity: 120, disk_mb_s: 38 }
const STOPPING = { state: 'idle', stopping: { writing_frames: 38, stacks_pending: 0, since_s: 2 } }

const post = (path, data = {}) => fetch(`${base}/api${path}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(data) })
await post('/camera/open', { driver: 'simulator', id: 'sim0' })
await post('/mount/connect', { driver: 'simulator' })
await new Promise((r) => setTimeout(r, 3000))

const browser = await chromium.launch()
for (const [dev, viewport] of Object.entries(sizes)) {
  const shot = async (name, mock, storageWarning, act) => {
    const ctx = await browser.newContext({ viewport, deviceScaleFactor: 1, colorScheme: 'dark' })
    const page = await ctx.newPage()
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => {
        try { const s = JSON.parse(String(m)); if (mock) Object.assign(s.capture, mock); if (storageWarning) s.capture.drive_mb_s = 1; ws.send(JSON.stringify(s)) } catch { ws.send(m) }
      })
      ws.onMessage((m) => server.send(m))
    })
    if (storageWarning) {
      await page.route('**/api/storage', async (route) => {
        if (route.request().method() !== 'GET') return route.continue()
        const r = await route.fetch(); const j = await r.json()
        j.current.internal = false; j.current.max_file_bytes = null // so that the two messages are the ones of the plan and the drive
        j.current.link_mbps = 5000
        await route.fulfill({ response: r, json: j })
      })
    }
    await fetch(`${base}/api/ui`, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key: 'capture.frames', value: '100' }) }) // the form is saved on the server: start each shot from the same plan
    await page.addInitScript(() => { localStorage.removeItem('rf.msgGone'); localStorage.setItem('rf.tab', 'record') })
    await page.goto(base)
    await page.evaluate(() => fetch('/api/ui', { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ key: 'ui.tour_seen', value: true }) }))
    await page.reload()
    await page.getByRole('tab', { name: /^Record/ }).click()
    await page.waitForTimeout(1500)
    if (act) await act(page)
    await page.waitForTimeout(500)
    await page.screenshot({ path: `${out}/${dev}-${name}.png` })
    await ctx.close()
  }
  await shot('1-idle', null, false)
  await shot('2-recording', RECORDING, false)
  await shot('3-stop-confirmation', RECORDING, false, (p) => p.getByRole('button', { name: 'Stop', exact: true }).click())
  await shot('4-stopping', STOPPING, false)
  await shot('5-two-messages', null, true, async (p) => {
    await p.locator('.rec-row', { hasText: 'What to record' }).click()
    await p.getByRole('radio', { name: 'Sequence' }).check()
    await p.getByRole('dialog').getByRole('button', { name: 'Done' }).click()
    await p.locator('.rec-row', { hasText: 'How much and how often' }).click()
    await p.getByLabel('Frames', { exact: true }).fill('200000')
    await p.getByRole('dialog').getByRole('button', { name: 'Done' }).click()
    await p.locator('.sbar-btn').click()
  })
  await shot('6-summary-row-sheet', null, false, (p) => p.locator('.rec-row', { hasText: 'How much and how often' }).click())
}
await browser.close()
