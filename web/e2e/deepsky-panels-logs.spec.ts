import { expect, Page, test } from '@playwright/test'
import fs from 'node:fs'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// The Logs screen of Deep sky (visual mockup 10-logs): the timeline, the story, one event opened, and what is behind the menu. The night is a made-up one
// (events, the sky, a run's frames), so the screen is the same on every run; the box itself is the simulators'.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

/** A local moment of the night of 22 December (an hour before 12 is the next morning). */
const at = (h: number, m: number) => new Date(2026, 11, h < 12 ? 23 : 22, h, m)
const sec = (h: number, m: number) => ({ t: Math.round(at(h, m).getTime() / 1000), t_local: `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}` })
const ev = (seq: number, h: number, m: number, event: string, lane: string | null, chapter: string, text: string, needs = false, detail: Record<string, unknown> | null = null, severity = 'info') => ({
  type: 'event', v: 1, seq, t: at(h, m).toISOString(), event, severity, detail, ...(lane ? { story: { key: `story.test_${seq}`, params: {}, text, lane, chapter, needs_you: needs } } : {}),
})
const EVENTS = [
  ev(1, 15, 35, 'mode_deepsky', 'box', 'setup', 'Switched to deep sky; connected six devices (the AM5 over USB)'),
  ev(2, 15, 40, 'no_capture_drive', 'box', 'setup', 'No capture drive: saving to the SD card', true, null, 'warn'),
  ev(3, 16, 0, 'cooler_on', 'camera', 'setup', 'Cooler 45 → 0 °C in 6 minutes, 83 % power'),
  ev(4, 16, 8, 'gain_changed', 'camera', 'setup', "Camera was at the Sun's gain 299, offset 12: set to 100 / 50", true),
  ev(5, 16, 32, 'calibration_done', 'camera', 'setup', 'Dark master 60 s ready (20 frames, 0 °C)'),
  ev(6, 17, 14, 'calibration_done', 'camera', 'setup', 'Dark master 120 s ready (20 frames, 0 °C)'),
  ev(7, 18, 40, 'autofocus_end', 'focus', 'night', 'Autofocus on Ha: 12 480, HFR 2.1 px', false, { state: 'done', latitude_deg: 12.3 }),
  ev(8, 18, 53, 'goto', 'mount', 'night', '1 California: Go to, plate solve 0.4′ off, centred'),
  ev(9, 19, 0, 'capture_start', 'run', 'night', 'The capture started.'),
  ev(10, 19, 1, 'buffer_sized', null, 'night', ''),
  ev(11, 19, 2, 'guiding_start', 'guiding', 'night', 'Guiding started.'),
]
const FRAMES = Array.from({ length: 34 }, (_, i) => {
  const n = i + 1, t = new Date(at(19, 5).getTime() + i * 180_000).toISOString().slice(0, 19)
  const bad = n === 33
  return { n, file: `f${n}.fits`, node: 'b1', filter: 'Ha', t, exposure_s: 120, temp_c: 0, hfr_px: bad ? 3.9 : 2, fwhm_px: 4, stars: bad ? 610 : 1450, guide_rms_arcsec: n === 20 ? 1.4 : 0.65, ...(bad ? { left_out: { reason: 'few_stars' } } : {}) }
})
const NIGHT = {
  date: '2026-12-22', window: { start: sec(12, 0), end: sec(11, 0) },
  twilight: Object.fromEntries(['sunset', 'civil', 'nautical', 'astronomical'].map((k) => [k, { state: 'crosses', dusk: k === 'sunset' ? sec(17, 30) : sec(18, 52), dawn: k === 'sunset' ? sec(6, 0) : sec(5, 31) }])),
  dark: [{ start: sec(18, 52), end: sec(5, 31) }], moon: { illuminated: 0.97, phase: 'full', waxing: true, up: [] },
}
// a grey star field: the picture of a frame
const STARS = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 150 100"><rect width="150" height="100" fill="#222"/><ellipse cx="55" cy="55" rx="34" ry="12" fill="#555" transform="rotate(-28 55 55)"/>${Array.from({ length: 24 }, (_, i) => `<circle cx="${(i * 53) % 147}" cy="${(i * 37) % 97}" r="${1 + (i % 3)}" fill="#ddd"/>`).join('')}</svg>`
// the cooler going down from 45 to 0 degrees in six minutes, then holding
const COOLER = { on: true, on_since_unix_ms: at(16, 0).getTime(), samples: Array.from({ length: 61 }, (_, i) => ({ t: at(16, i).getTime(), temp_c: Math.max(0, 45 - i * 7.5), power_pct: 83, target_c: 0 })) }

async function night(page: Page) {
  await page.route(/\/api\/events\?/, (r) => {
    const u = new URL(r.request().url())
    return r.fulfill({ json: u.searchParams.get('limit') === '1' ? { head: 11, events: [] } : { head: 11, events: EVENTS } })
  })
  await page.route(/\/api\/sky\/night/, (r) => r.fulfill({ json: NIGHT }))
  await page.route(/\/api\/run\/r1\/frames$/, (r) => r.fulfill({ json: { run_id: 'r1', frames: FRAMES, pending: 0 } }))
  await page.route(/\/thumb\.jpg/, (r) => r.fulfill({ contentType: 'image/svg+xml', body: STARS }))
  await page.route(/\/api\/camera\/cooler\/history/, (r) => r.fulfill({ json: COOLER }))
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      const s = String(m)
      const j = JSON.parse(s) as Record<string, unknown>
      ws.send('camera' in j ? JSON.stringify({ ...j, hand_run: { run_id: 'r1', state: 'done' } }) : s)
    })
  })
  await page.clock.setFixedTime(at(22, 14))
}

/** With SKYCTL_LOGS_SHOTS=<folder>, a picture of the screen for the pull request. */
const shot = async (page: Page, name: string) => { if (process.env.SKYCTL_LOGS_SHOTS) { fs.mkdirSync(process.env.SKYCTL_LOGS_SHOTS, { recursive: true }); await page.screenshot({ path: `${process.env.SKYCTL_LOGS_SHOTS}/${name}.png` }) } }

test('the night as a timeline, the story in sentences and one event opened with its pictures', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has its own test')
  await night(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/logs')
  const screen = page.getByTestId('logs-screen')
  await expect(screen.getByTestId('logs-timeline').locator('.lg-lane')).toHaveCount(7)
  await expect(screen.getByTestId('logs-now')).toContainText('now')
  await expect(screen.getByTestId('logs-sky')).toBeVisible()
  await expect(screen.getByTestId('logs-focus')).toHaveCount(1)
  await expect(screen.getByTestId('logs-guide').first()).toBeAttached()
  // the story: chapters, sentences, the raw name hidden, the detail-only event left out
  const story = screen.getByTestId('ds-journal')
  await expect(story.locator('.lg-chapter')).toHaveText(['Setting up', 'The night'])
  await expect(story.getByText('No capture drive: saving to the SD card')).toBeVisible()
  await expect(story.locator('li[data-event="buffer_sized"]')).toHaveCount(0)
  await expect(story.locator('code')).toHaveCount(0)
  await expect(screen.getByTestId('logs-count')).toHaveText('11 of 12 events · the rest under ⋯')
  // the newest thing that needs a look is open: the frame the box left out, with its pictures and what the box did
  const open = screen.getByTestId('logs-event')
  await expect(open.getByRole('heading')).toContainText('Frame 33 left out')
  await expect(open.getByTestId('logs-thumb')).toHaveCount(2)
  await expect(open).toContainText('610 stars against about 1450 before')
  await expect(open).toContainText('carried on with frame 34')
  await shot(page, 'night')
  // the filter
  await screen.getByRole('radio', { name: 'Needs you', exact: true }).click()
  await expect(story.locator('li[data-event]')).toHaveCount(3)
  await screen.getByRole('radio', { name: 'All', exact: true }).click()
  // another event, then the events around it
  await story.getByText('Autofocus on Ha').click()
  await open.getByRole('button', { name: 'Events around it' }).click()
  await expect(story.locator('li[data-event]')).toHaveCount(1)
  await open.getByRole('button', { name: 'The whole night' }).click()
  // the raw names, behind one switch, with the site masked until asked
  await open.getByTestId('logs-names').check()
  await expect(story.locator('li[data-event="autofocus_end"] code')).toHaveText('autofocus_end')
  await expect(open.locator('pre')).toContainText('••••')
  await expect(open.locator('pre')).not.toContainText('12.3')
  // a mark of the timeline opens its event
  await screen.getByTestId('logs-need').first().click()
  await expect(open).toContainText('No capture drive')
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'red' } })
  await page.reload()
  await expect(open.getByRole('heading')).toContainText('Frame 33 left out')
  await shot(page, 'red')
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
  await page.reload()
  for (const [name, w, h] of [['portrait', 820, 1180], ['desktop', 1440, 900]] as const) {
    await page.setViewportSize({ width: w, height: h })
    await expect(open).toBeVisible()
    expect((await overflowing(page)).filter((o) => !o.clippedBy), name).toEqual([])
    await shot(page, name)
  }
})

test('the menu holds all the events, the mount commands, the security log and the diagnostics', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no menu')
  await night(page)
  const t0 = '2026-12-22T20:00:00.000Z'
  await page.route(/\/api\/debug\/mount\?/, (r) => r.fulfill({ json: [{ t: t0, cmd: ':GMGE#', reply: '12.34&-56.78#', ms: 60 }, { t: t0, cmd: ':GU#', reply: 'nNGM#', ms: 55 }] }))
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/logs')
  const screen = page.getByTestId('logs-screen')
  const menu = async (item: string) => { await screen.getByRole('button', { name: 'Menu of Logs' }).click(); await page.getByTestId(`pm-${item}`).click() }
  await menu('all-events')
  await expect(screen.getByTestId('ds-journal').locator('li[data-event="buffer_sized"]')).toHaveCount(1)
  await menu('mount_log')
  const side = screen.getByTestId('logs-side')
  // the site's coordinates are hidden until Show is pressed
  await expect(side).toContainText('nNGM#')
  await expect(side).not.toContainText('12.34')
  await side.getByTestId('ds-site-mask').getByRole('button', { name: 'Show' }).click()
  await expect(side).toContainText('12.34&-56.78#')
  await side.getByRole('button', { name: 'What is Mount commands?' }).click()
  await expect(page.getByRole('dialog', { name: 'Mount commands' })).toContainText('The last 100 commands and replies, newest first')
  await page.keyboard.press('Escape')
  await menu('audit')
  await side.getByText('Security log').last().click()
  await expect(side.getByTestId('audit-list').or(side.getByRole('note'))).toBeAttached()
  await menu('diagnostics')
  const make = side.getByRole('button', { name: 'Make the diagnostic file' })
  // either the file can be made (after the question) or the box says why not
  const { available, reason } = await (await page.request.get('/api/diag')).json() as { available: boolean; reason?: string }
  if (available) {
    await make.click()
    await expect(side.getByRole('alertdialog')).toBeVisible()
    await side.getByRole('button', { name: 'Cancel' }).click()
  } else {
    if (reason) await expect(side.getByText(reason)).toBeVisible()
    await expect(make).toHaveCount(0)
  }
  await side.getByRole('button', { name: 'Back to the event' }).click()
  await expect(screen.getByTestId('logs-event')).toBeVisible()
})

test('on a phone the journal is under More', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByRole('button', { name: 'Journal', exact: true }).click()
  await expect(page.locator('[data-panel="ds.journal"]').getByRole('radiogroup', { name: 'Show' })).toBeVisible()
})
