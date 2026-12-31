import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// K9 (cohesion review): on a phone the deep-sky workspace is a status view and a readable Logs view, at 390 x 844 and 844 x 390. The status is checked against a night
// the test makes the box say; Stop motion and Pause are on the compact run bar at 44 px; nothing needs desktop width; the page never scrolls.
test.beforeEach(async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone project only')
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => { await page.request.put('/api/box', { data: { mode: 'solar' } }) })

const SIZES: [number, number][] = [[390, 844], [844, 390]]
const NOW = 1_800_000_000
const overlay: { plan_run?: unknown | ((serverMs: number) => unknown); guide?: unknown; stalled?: boolean } = {}
async function patchStatus(page: Page) {
  for (const k of Object.keys(overlay)) delete (overlay as Record<string, unknown>)[k]
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      try {
        const s = JSON.parse(String(m))
        if ('plan_run' in overlay) s.plan_run = typeof overlay.plan_run === 'function' ? overlay.plan_run(s.server_time_unix_ms) : overlay.plan_run
        if ('guide' in overlay) { s.guide = overlay.guide; s.guide_camera = s.guide_camera ?? { name: 'Guide', width: 640, height: 480 } }
        if (overlay.stalled && s.camera) s.camera.stalled_s = 12
        ws.send(JSON.stringify(s))
      } catch { ws.send(m) }
    })
    ws.onMessage((m) => server.send(m))
  })
}
const night = (extra: object = {}) => ({
  run_id: 'run-1', plan_id: 'p', plan_name: 'Orion night', state: 'imaging', target_index: 2, targets_total: 3, target_id: 't2', target_name: 'Beta Field',
  message: 'Taking the frames of Beta Field', message_key: 'run.imaging', message_params: { target: 'Beta Field' }, started_unix: NOW - 600, ended_unix: null, ...extra,
})
const fixed = async (page: Page, what: string) => {
  expect(await page.evaluate(() => ({ h: document.documentElement.scrollHeight - window.innerHeight, w: document.documentElement.scrollWidth - window.innerWidth })), what).toEqual({ h: 0, w: 0 })
  expect((await overflowing(page)).filter((o) => !o.clippedBy), what).toEqual([])
}
const SHOTS = process.env.K9_SHOTS
const shot = async (page: Page, name: string) => { if (SHOTS) await page.screenshot({ path: `${SHOTS}/${name}.png` }) }
const tall = async (loc: ReturnType<Page['getByTestId']>, what: string) => expect((await loc.boundingBox())!.height, what).toBeGreaterThanOrEqual(43.5)

test('Glance says what the night does, what is next, and the four health chips match the box', async ({ page }) => {
  await patchStatus(page)
  overlay.plan_run = (ms: number) => night({ state: 'waiting', waiting_for: 'start_time', waiting_until_unix: Math.round(ms / 1000) + 1800 })
  for (const [w, h] of SIZES) {
    await page.setViewportSize({ width: w, height: h })
    await page.goto('/')
    await page.getByTestId('ds-nav-glance').click()
    const s = page.getByTestId('phone-status')
    await expect(s, `${w}x${h}`).toBeVisible()
    await expect(page.getByTestId('ps-now')).not.toBeEmpty()
    await expect(page.getByTestId('ps-next')).toContainText(/Next: .*in (29|30) minutes/)
    const chips = page.getByTestId('ps-chips').locator('li')
    await expect(chips).toHaveCount(4)
    // the simulators: a camera and a mount are connected, no guide camera, no focuser
    await expect(chips.nth(0)).toContainText('Camera')
    await expect(chips.nth(0)).not.toContainText('Not connected')
    await expect(chips.nth(1)).toContainText('Mount')
    await expect(chips.nth(2)).toContainText('No guide camera')
    await expect(chips.nth(3)).toContainText('Focus')
    await expect(page.getByTestId('ps-problems')).toHaveCount(0)
    await shot(page, `glance-${w}x${h}`)
    await fixed(page, `glance ${w}x${h}`)
  }
})

test('a problem says what to do about it', async ({ page }) => {
  await patchStatus(page)
  overlay.plan_run = night({ unguided: { reason: 'lost', since_unix: NOW - 60, seconds: 60 } })
  overlay.stalled = true
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  const p = page.getByTestId('ps-problems')
  await expect(p.locator('[data-problem="unguided"]')).toContainText('Press Pause on the bar')
  await expect(p.locator('[data-problem="camera"]')).toContainText('Unplug its USB cable')
  await expect(page.getByTestId('ps-chips').locator('li').first()).toContainText('Not answering')
  await shot(page, 'glance-problems')
  await fixed(page, 'problems')
})

test('the Run screen is the night read only with the compact run bar: Pause and Stop motion are reachable at 44 px', async ({ page }) => {
  await patchStatus(page)
  overlay.plan_run = night()
  for (const [w, h] of SIZES) {
    await page.setViewportSize({ width: w, height: h })
    await page.goto('/')
    await page.getByTestId('ds-nav-run').click()
    const bar = page.getByTestId('runbar')
    await expect(bar, `${w}x${h}`).toBeVisible()
    await expect(page.getByTestId('runbar-badge')).toHaveText('Running')
    await tall(page.getByTestId('ds-stop-motion'), 'Stop motion')
    await tall(page.getByTestId('ds-pause'), 'Pause')
    // the bar is inside the window, whole
    const box = (await bar.boundingBox())!
    expect(box.y + box.height).toBeLessThanOrEqual(h + 0.5)
    expect(box.x).toBeGreaterThanOrEqual(0)
    expect(box.x + box.width).toBeLessThanOrEqual(w + 0.5)
    // no Start on a phone, and the night is there to read
    await expect(page.getByTestId('plan-start')).toHaveCount(0)
    await expect(page.locator('[data-panel="ds.sequence_tree"]')).toBeVisible()
    await shot(page, `run-${w}x${h}`)
    await fixed(page, `run ${w}x${h}`)
  }
})

test('the Stop motion on the bar sends the stop', async ({ page }) => {
  const sent: string[] = []
  await page.route(/\/api\/mount\/stop/, (r) => { sent.push(r.request().method()); void r.fulfill({ json: {} }) })
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.getByTestId('ds-nav-live').click()
  await page.getByTestId('ds-stop-motion').click()
  await expect.poll(() => sent).toEqual(['POST'])
})

test('the bar has no Scopes destination, and More lists workspaces once each, with one line for what needs a wide screen', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await expect(page.getByTestId('ds-nav-scopes')).toHaveCount(0)
  await page.getByTestId('ds-nav-more').click()
  const more = page.getByTestId('phone-more')
  const rows = more.locator('.phone-group button')
  const names = await rows.allTextContents()
  expect(new Set(names).size, names.join(' | ')).toBe(names.length)
  for (const b of await rows.all()) await tall(b as never, 'a More row is 44 px')
  await expect(page.getByTestId('phone-edit-elsewhere')).toContainText('tablet or a laptop')
  await shot(page, 'more')
  await fixed(page, 'more')
})

const ev = (seq: number, event: string, severity: string, detail: Record<string, unknown> | null) => ({ type: 'event', v: 1, seq, t: `2026-12-21T2${seq % 10}:00:00.000Z`, event, severity, detail })

test('Logs: newest first, what needs you, tap an entry to read it, copy it, never HTML', async ({ page }) => {
  const told = (e: ReturnType<typeof ev>, text: string) => ({ ...e, story: { key: 'story.test', params: {}, text, lane: 'run', chapter: 'night', needs_you: false } })
  const events = [told(ev(1, 'capture_start', 'info', { frames: 40 }), 'The capture started.'), ev(2, 'frame_gap', 'warn', { missing: 3, note: '<img src=x onerror=alert(1)>' }), ev(3, 'usb_trouble', 'error', { port: 'usb2' }), told(ev(4, 'capture_end', 'info', null), 'The capture ended.')]
  await page.route(/\/api\/events\?/, (r) => {
    const u = new URL(r.request().url())
    return r.fulfill({ json: u.searchParams.get('limit') === '1' ? { head: 4, events: [] } : { head: 4, events } })
  })
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']).catch(() => undefined)
  for (const [w, h] of SIZES) {
    await page.setViewportSize({ width: w, height: h })
    await page.goto('/')
    await page.getByTestId('ds-nav-more').click()
    await page.getByRole('button', { name: 'Journal', exact: true }).click()
    const rows = page.getByTestId('ds-log-row')
    await expect(rows, `${w}x${h}`).toHaveCount(4)
    // newest first
    await expect(page.locator('[data-testid="ds-journal"] li').first()).toHaveAttribute('data-event', 'capture_end')
    for (const r of await rows.all()) await tall(r as never, 'a log row is 44 px')
    // only what needs you
    await page.getByRole('radio', { name: 'Needs you', exact: true }).click()
    await expect(rows).toHaveCount(2)
    await expect(page.locator('[data-testid="ds-journal"] li').first()).toHaveAttribute('data-event', 'usb_trouble')
    await page.getByRole('radio', { name: 'All', exact: true }).click()
    // tap to read: the raw fields as text, the markup is not interpreted
    const warn = page.locator('li[data-event="frame_gap"]')
    await warn.getByTestId('ds-log-row').click()
    await expect(warn.getByTestId('ds-log-row')).toHaveAttribute('aria-expanded', 'true')
    // the raw name and fields are behind the switch
    await warn.getByTestId('logs-names').check()
    await expect(warn.locator('pre')).toContainText('<img src=x onerror=alert(1)>')
    await expect(warn.locator('img')).toHaveCount(0)
    await warn.getByTestId('ds-log-copy').click()
    await expect(warn.getByRole('status')).toBeVisible()
    await shot(page, `logs-${w}x${h}`)
    await fixed(page, `logs ${w}x${h}`)
    await warn.getByTestId('logs-names').uncheck()
    await warn.getByTestId('ds-log-row').click()
    await expect(warn.getByTestId('ds-log-open')).toHaveCount(0)
  }
})

test('an idle Glance says "Nothing is running." once, and the Run state badge says Ready (UI review F17)', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/')
  await page.getByTestId('ds-nav-glance').click()
  await expect(page.getByTestId('ps-now')).toHaveText('Nothing is running.')
  await expect(page.getByText('Nothing is running.')).toHaveCount(1)
  await expect(page.locator('[data-panel="ds.run_state"]').getByTestId('pf-badge')).toHaveText('Ready')
})
