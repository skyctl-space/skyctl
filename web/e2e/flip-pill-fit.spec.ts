import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The flip pill and the strip's flip question must never lose what they say (validation report 2026-12-18, P1 2 to 4):
// no widget lies over the pill, the pill's reason is read in full, and the question in the strip keeps its countdown at 320 px.

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Patch = (s: any) => void

async function patchStatusLive(page: Page, fn: Patch) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); fn(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}
const pausedForFlip: Patch = (s) => { s.capture = { ...s.capture, state: 'bursts', paused: true, paused_reason: 'paused for the meridian flip', burst: 108, bursts_total: 240 } }
const needs = (reason: string): Patch => (s) => {
  s.flip = null
  s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.2, minutes_to_meridian: -12, rate: 'solar' }
  s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'done', message: '', resume_pending: false }
  s.last_flip = { result: 'the Sun was not found', ended_in: 'searching', finished_unix: Date.now() / 1000 - 20, total_s: 300 }
  s.flip_help = { reason, since_unix: Date.now() / 1000 - 20, deadline_unix: null, actions: ['resume', 'search_again', 'abort'], recording_paused: true }
  s.flip_abortable = true
  pausedForFlip(s)
}
const armed: Patch = (s) => {
  s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: -0.2, minutes_to_meridian: 12, rate: 'solar' }
  s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'waiting', message: '', resume_pending: false }
}

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

test('the Guiding widget never lies over the flip pill', async ({ page }) => {
  test.skip(!!test.info().project.use.isMobile, 'a phone starts with no widgets')
  await patchStatusLive(page, (s) => { armed(s); s.guiding = { ...s.guiding, state: 'guiding', error_px: 1.2 } })
  await page.goto('/')
  const pill = page.getByTestId('flip-strip')
  const widget = page.locator('.hud-w[data-hud="guide"]')
  await expect(pill).toBeVisible()
  await expect(widget).toBeVisible()
  await expect.poll(async () => {
    const a = await pill.boundingBox(), b = await widget.boundingBox()
    return !!a && !!b && a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
  }).toBe(false)
})

for (const [w, h] of [[390, 844], [320, 640]] as const) {
  test(`the needs-you pill shows its whole reason at ${w} px`, async ({ page }) => {
    test.skip(!test.info().project.use.isMobile, 'a phone check')
    await page.setViewportSize({ width: w, height: h })
    await patchStatusLive(page, needs('search_failed'))
    await page.goto('/')
    const head = page.getByTestId('flip-strip').locator('.fp-head')
    await expect(head).toContainText('Flip needs you: Sun not found')
    const fit = await head.evaluate((e) => ({ x: e.scrollWidth <= e.clientWidth, y: e.scrollHeight <= e.clientHeight }))
    expect(fit).toEqual({ x: true, y: true })
  })
}

test('the question in the strip keeps its countdown at 320 px', async ({ page }) => {
  test.skip(!test.info().project.use.isMobile, 'a phone check')
  await page.setViewportSize({ width: 320, height: 640 })
  await patchStatusLive(page, (s) => {
    s.flip = { phase: 'centring', elapsed_s: 42, detail: '', auto: true, guiding_was_on: false, search: null, error_px: 84 }
    s.flip_target = { id: 'sun', name: 'Sun', ra_hours: 0, dec_deg: 0, hour_angle_h: 0.05, minutes_to_meridian: -3, rate: 'solar' }
    s.auto_flip = { enabled: true, record_min: 5, flip_min: 1, stage: 'flipping', message: '', resume_pending: false }
    s.flip_abortable = true
    pausedForFlip(s)
    s.flip_ask = { px: 84, dx: -80, dy: 20, tolerance_px: 30, remaining_s: 48 }
  })
  await page.goto('/')
  const count = page.getByTestId('strip-flip-countdown')
  await expect(count).toContainText('resumes in')
  const fit = await count.evaluate((e) => e.scrollWidth <= e.clientWidth)
  expect(fit).toBe(true)
})
// (diagnostic touch)
