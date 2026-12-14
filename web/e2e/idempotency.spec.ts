import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { API_SLOW_TIMEOUT_MS, API_TIMEOUT_MS, timeoutFor } from '../src/api'

// A command that changes something carries an Idempotency-Key (ADR 0056). When the answer is lost on the way back (the request reached the
// server, the page saw a network failure) the page sends it again with the SAME key and the server answers from its memory: the command runs once.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await page.request.put('/api/eclipse', { data: { mode: 'auto' } }) })

const tab = (page: Page, t: string) => page.getByRole('tab', { name: new RegExp('^' + t) }).click()

test('a call whose answer was lost is sent again with the same key and the server runs it once', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  const keys: (string | undefined)[] = []
  const replays: (string | undefined)[] = []
  let attempts = 0
  await page.route('**/api/eclipse', async (route) => {
    const req = route.request()
    if (req.method() !== 'PUT') return route.continue()
    attempts++
    keys.push(req.headers()['idempotency-key'])
    if (attempts === 1) {
      await route.fetch() // the server gets it and runs it ...
      return route.abort('failed') // ... and the answer never comes back
    }
    return route.continue()
  })
  page.on('response', (r) => { if (r.url().endsWith('/api/eclipse') && r.request().method() === 'PUT') replays.push(r.headers()['idempotent-replay']) })

  await tab(page, 'More')
  const eclipse = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Eclipse/ }) })
  if (!(await eclipse.evaluate((e) => (e as HTMLDetailsElement).open))) await eclipse.locator('summary').click()
  await eclipse.getByText('Force', { exact: true }).click()

  await expect.poll(() => attempts).toBe(2)
  expect(keys[0], 'the first attempt has a key').toBeTruthy()
  expect(keys[1], 'the second attempt has the same key').toBe(keys[0])
  await expect.poll(() => replays.length).toBe(1) // only the second attempt got an answer
  expect(replays[0], 'the server said it was an answer from its memory').toBe('true')
  // the command ran once: one journal event carries the key as its request id
  const ev = await (await page.request.get('/api/events?since=0&limit=2000')).json()
  expect(ev.events.filter((e: { event: string; request_id?: string }) => e.event === 'eclipse_settings' && e.request_id === keys[0]).length).toBe(1)
  // and the page shows the change without an error
  expect((await (await page.request.get('/api/status')).json()).eclipse_settings.mode).toBe('force')
})

test('every state-changing call has its own fresh key', async ({ page }) => {
  await page.goto('/')
  const seen: { method: string; key?: string }[] = []
  await page.route('**/api/**', (route) => { const r = route.request(); if (r.url().includes('/api/eclipse')) seen.push({ method: r.method(), key: r.headers()['idempotency-key'] }); return route.continue() })
  await page.setViewportSize({ width: 390, height: 844 })
  await tab(page, 'More')
  const eclipse = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Eclipse/ }) })
  if (!(await eclipse.evaluate((e) => (e as HTMLDetailsElement).open))) await eclipse.locator('summary').click()
  await eclipse.getByText('Force', { exact: true }).click()
  await expect.poll(() => seen.filter((s) => s.method === 'PUT').length).toBe(1)
  await eclipse.getByText('Off', { exact: true }).click()
  await expect.poll(() => seen.filter((s) => s.method === 'PUT').length).toBe(2)
  const puts = seen.filter((s) => s.method === 'PUT')
  expect(puts[0].key && puts[1].key && puts[0].key !== puts[1].key).toBeTruthy()
})

test('calls that wait for a device, a drive or a job get the long timeout, settings keep the short one', () => {
  for (const p of ['/camera/open', '/mount/connect', '/mount/search-home', '/files/list?path=a', '/files/archive', '/stack/measure', '/storage', '/capture/stop', '/focuser/move', '/calibration/masters', '/diag/collect', '/optics/setups/main/apply']) expect(timeoutFor(p), p).toBe(API_SLOW_TIMEOUT_MS)
  for (const p of ['/ui', '/preview', '/profile', '/tracking/start', '/guiding/stop', '/mount/stop', '/mount/slew', '/site', '/optics', '/optics/setups', '/notices/ack']) expect(timeoutFor(p), p).toBe(API_TIMEOUT_MS)
})
