import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'
import { showPanel } from './panel-menu'

// The Journal, Mount commands, Audit log and Diagnostics panels of the Deep sky screen, on the simulators.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)

test('the logs workspace shows what happened, the security log and the diagnostics', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/logs')
  await expect(panel(page, 'journal').getByTestId('ds-journal').locator('li').first()).toBeVisible()
  await expect(panel(page, 'mount_log')).toContainText('commands')
  await showPanel(page, 'audit', 'mount_log')
  await panel(page, 'audit').getByText('Security log').click()
  await expect(panel(page, 'audit').getByTestId('audit-list').or(panel(page, 'audit').getByRole('note'))).toBeAttached()
  await showPanel(page, 'diagnostics', 'mount_log')
  // either the file can be made (after the question) or the box says why not
  const d = panel(page, 'diagnostics')
  const make = d.getByRole('button', { name: 'Make the diagnostic file' })
  // the button is drawn before the box has answered, so ask the box which of the two the panel will settle on
  const { available, reason } = await (await page.request.get('/api/diag')).json() as { available: boolean; reason?: string }
  if (available) {
    await make.click()
    await expect(d.getByRole('alertdialog')).toBeVisible()
    await d.getByRole('button', { name: 'Cancel' }).click()
  } else {
    if (reason) await expect(d.getByText(reason)).toBeVisible()
    await expect(make).toHaveCount(0)
  }
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('on a phone the journal is under More', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await page.goto('/')
  await page.getByTestId('ds-nav-more').click()
  await page.getByRole('button', { name: 'Journal', exact: true }).click()
  await expect(panel(page, 'journal').getByRole('radiogroup', { name: 'Show' })).toBeVisible()
})

// L5 group 3: words first, Sun noise filtered (not deleted), the site's coordinates masked until asked
const ev = (seq: number, event: string, detail: Record<string, unknown> | null, severity = 'info') => ({ type: 'event', v: 1, seq, t: '2026-12-21T20:00:00.000Z', event, severity, detail })

test('the Journal says it in words, keeps the key small, puts the raw fields behind Details and hides the Sun model\'s noise until asked', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  const events = [ev(1, 'sun_predicted', { x: 1, y: 2 }), ev(2, 'frame_gap', { missing: 3 }), ev(3, 'security.wifi_applied', { ssid_hash: 'abc' }), ev(4, 'some_future_event', null)]
  await page.route(/\/api\/events\?/, (r) => {
    const u = new URL(r.request().url())
    return r.fulfill({ json: u.searchParams.get('limit') === '1' ? { head: 4, events: [] } : { head: 4, events } })
  })
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/logs')
  const j = panel(page, 'journal').getByTestId('ds-journal')
  const gap = j.locator('li[data-event="frame_gap"]')
  await expect(gap.locator('.ds-words')).toHaveText('A gap between frames')
  await expect(gap.locator('code.ds-key')).toHaveText('frame_gap')
  await expect(gap.locator('pre')).toBeHidden() // the raw fields are behind Details
  await gap.getByText('Details', { exact: true }).click()
  await expect(gap.locator('pre')).toContainText('"missing": 3')
  await expect(j.locator('li[data-event="security.wifi_applied"] .ds-words')).toHaveText('Wi-Fi settings applied')
  await expect(j.locator('li[data-event="some_future_event"] code')).toHaveText('some_future_event') // no sentence: the key is shown as it is
  // the Sun model's event is filtered, with a line that says so and a switch
  await expect(j.locator('li[data-event="sun_predicted"]')).toHaveCount(0)
  await expect(panel(page, 'journal').getByTestId('ds-sun-noise')).toContainText('1 Sun event hidden')
  await panel(page, 'journal').getByTestId('ds-sun-noise').getByRole('button', { name: 'Show' }).click()
  await expect(j.locator('li[data-event="sun_predicted"]')).toHaveCount(1)
})

test('Mount commands hide the site\'s coordinates (the read-back of the site) until Show is pressed', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  const t0 = '2026-12-21T20:00:00.000Z'
  await page.route(/\/api\/debug\/mount\?/, (r) => r.fulfill({ json: [{ t: t0, cmd: ':GMGE#', reply: '12.34&-56.78#', ms: 60 }, { t: t0, cmd: ':GU#', reply: 'nNGM#', ms: 55 }] }))
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/logs')
  const m = panel(page, 'mount_log')
  await expect(m).toContainText('nNGM#') // the other replies stay as they are
  await expect(m).not.toContainText('12.34')
  await expect(m).toContainText('••••')
  await m.getByTestId('ds-site-mask').getByRole('button', { name: 'Show' }).click()
  await expect(m).toContainText('12.34&-56.78#')
  await m.getByTestId('ds-site-mask').getByRole('button', { name: 'Hide' }).click()
  await expect(m).not.toContainText('12.34')
})
