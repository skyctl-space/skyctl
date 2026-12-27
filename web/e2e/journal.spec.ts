import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The event journal (ADR 0054): a page that was away learns what happened while it was gone. The socket is cut with page.routeWebSocket (the server
// keeps running), events are made on the simulated mount, and the status bar sums them up when the socket is back.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

type Gate = { blocked: boolean; sockets: { close: () => void }[]; sent: string[] }
async function gate(page: Page): Promise<Gate> {
  const g: Gate = { blocked: false, sockets: [], sent: [] }
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    if (g.blocked) { ws.close(); return }
    const server = ws.connectToServer()
    g.sockets.push({ close: () => ws.close() })
    server.onMessage((m) => ws.send(m))
    ws.onMessage((m) => { g.sent.push(String(m)); server.send(m) })
  })
  return g
}
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })
const head = async (page: Page) => (await (await page.request.get('/api/status')).json()).event_head as number

test('the status carries the journal head, the epoch and the server clock; the journal route answers since', async ({ page }) => {
  const s = await (await page.request.get('/api/status')).json()
  expect(typeof s.epoch).toBe('string')
  expect(s.epoch.length).toBeGreaterThan(4)
  expect(s.server_time_unix_ms).toBeGreaterThan(1.7e12)
  const h0 = s.event_head as number
  await page.request.put('/api/guiding/params', { data: { window_s: 10, deadband_px: 2, gain: 0.5, speed: 0.5, fast_speed: 0.9, fast_above_px: 20 } })
  const j = await (await page.request.get(`/api/events?since=${h0}&epoch=${s.epoch}`)).json()
  expect(j.epoch).toBe(s.epoch)
  expect(j.gap).toBeNull()
  expect(typeof j.box_id).toBe('string')
  expect(j.events.length).toBeGreaterThanOrEqual(1)
  expect(j.events.every((e: { seq: number }) => e.seq > h0)).toBe(true)
  const old = await (await page.request.get('/api/events?since=3&epoch=an-earlier-run')).json()
  expect(old.gap.reason).toBe('epoch_changed')
})

test('a page that was away lists what happened, once, and dims the old values meanwhile', async ({ page }) => {
  test.setTimeout(60_000)
  const g = await gate(page)
  await page.goto('/')
  await expect(page.locator('.conn.ok')).toBeAttached() // hidden on a phone, present in the page
  expect((await post(page, '/mount/connect', { driver: 'simulator' })).ok()).toBe(true)
  await expect.poll(() => g.sent.some((m) => m.includes('"hello"')), { timeout: 10_000 }).toBe(true)
  await page.waitForTimeout(800)
  const seen: number = await page.evaluate(() => JSON.parse(sessionStorage.getItem('rf.journal') ?? '{}').seq ?? 0)
  await expect(page.locator('.app.stale')).toHaveCount(0)

  // away: the socket is cut and cannot come back
  g.blocked = true
  g.sockets.forEach((s) => s.close())
  await expect(page.locator('.app.stale')).toHaveCount(1, { timeout: 15_000 })
  await expect(page.locator('.conn.bad')).toBeAttached()
  await page.locator('.sbar-btn').click()
  await expect(page.locator('.sbar-pop')).toContainText('Connection lost')
  await page.locator('.sbar-btn').click()

  // while it is away: a short recording is made and saved (the mount's tracking switching is noise, not worth a line)
  expect((await post(page, '/capture/sequence', { name: 'journal-away', frames: 5, format: 'ser' })).ok()).toBe(true)
  await expect.poll(async () => (await head(page)) > seen + 1, { timeout: 30_000 }).toBe(true)
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 30_000 }).toBe('idle')

  // back: the page asks from where it was and the status bar lists the events, each once
  g.blocked = false
  await expect(page.locator('.app.stale')).toHaveCount(0, { timeout: 15_000 })
  await expect(page.locator('.conn.ok')).toBeAttached() // hidden on a phone, present in the page
  const bar = page.locator('.sbar-btn')
  await expect(bar).toContainText('While you were away', { timeout: 10_000 })
  await bar.click()
  const pop = page.locator('.sbar-pop')
  await expect(pop).toContainText('1 recording was saved')
  // a digest: sentences, once each, never an event's name or its JSON
  expect((await pop.innerText()).split('recording was saved').length - 1).toBe(1)
  await expect(pop).not.toContainText('capture_end')
  await expect(pop).not.toContainText('{')
  await expect(pop.getByRole('link')).toHaveCount(0)
  const resume = g.sent.filter((m) => m.includes('"hello"')).pop() ?? ''
  expect(JSON.parse(resume).resume.since).toBeGreaterThanOrEqual(seen)
  await pop.getByRole('button', { name: 'Dismiss' }).first().click()
  await expect(page.locator('.sbar-btn', { hasText: 'While you were away' })).toHaveCount(0)
})

test('a client that never sends a resume message gets the status and nothing else (the old behaviour)', async ({ page }) => {
  await page.goto('/')
  const msgs = await page.evaluate(() => new Promise<string[]>((resolve) => {
    const out: string[] = []
    const ws = new WebSocket(`ws://${location.host}/api/ws`)
    ws.onmessage = (e) => out.push(e.data)
    setTimeout(() => { ws.close(); resolve(out) }, 2500)
  }))
  expect(msgs.length).toBeGreaterThan(1)
  for (const m of msgs) { const v = JSON.parse(m); expect(v.type).toBeUndefined(); expect(v.version).toBeDefined() }
})

test('after a restart with nothing worth noting the entry says so and shows no empty list', async ({ page }) => {
  // a position from another run of the server: the server answers with an epoch change, the page says SkyCtl restarted
  await page.addInitScript(() => { if (!sessionStorage.getItem('rf.journal')) sessionStorage.setItem('rf.journal', JSON.stringify({ epoch: 'a-run-that-is-gone', seq: 1_000_000 })) })
  // the server keeps older events of its own, so its events and its other gaps are held back: only the epoch change reaches the page
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const j = JSON.parse(String(m)); if (j.type === 'event' || (j.type === 'gap' && j.reason !== 'epoch_changed')) return } catch { /* not JSON: pass it on */ } ws.send(m) })
    ws.onMessage((m) => server.send(m))
  })
  await page.goto('/')
  const bar = page.locator('.sbar-btn')
  await expect(bar).toContainText('While you were away: SkyCtl restarted', { timeout: 15_000 })
  await bar.click()
  const detail = page.locator('.sbar-pop .sbar-detail').first()
  await expect(detail).toContainText('SkyCtl was restarted while you were away')
  await expect(detail).toContainText('Nothing worth noting since then.')
  await expect(detail).not.toContainText('What it has recorded since:')
})
