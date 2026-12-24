import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// Darks per lane, S1 (docs/project/darks-per-lane): a lane stacked without a dark is ONE message in the status bar, however many stacks there are.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

/** The status (the live socket and the first read) with the calibration verdict put into it; the server's own side is the Rust engine test. */
async function withLanes(page: Page, lanes: unknown[]) {
  const patch = (s: any) => { s.calibration = { lanes } } // eslint-disable-line @typescript-eslint/no-explicit-any
  await page.route('**/api/status', async (route) => {
    const response = await route.fetch()
    const s = await response.json()
    patch(s)
    await route.fulfill({ response, json: s })
  })
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

const fine = { match: 'exact', differs: [], problem: null }
const disc = { lane: 'disc', exposure_us: 1230, gain: 100, dark: fine, flat: fine }
const prom = { lane: 'prominence', exposure_us: 9840, gain: 100, dark: { match: 'nearest', differs: ['exposure'], problem: 'differs' }, flat: fine }

test('a lane without a dark is one dismissible message with its exposure and a way to the darks', async ({ page }) => {
  await withLanes(page, [disc, prom])
  await page.goto('/')
  const bar = page.locator('.sbar')
  await expect(bar).toContainText('prominence lane: stacked without a dark')
  await bar.locator('.sbar-btn').click()
  const pop = page.locator('.sbar-pop')
  // one message about the lane, whatever else the box has to say
  await expect(pop.locator('.sbar-msg', { hasText: 'stacked without a dark' })).toHaveCount(1)
  await expect(pop).toContainText('prominence (9.84 ms, gain 100): the dark in the library differs in exposure.')
  await expect(pop.locator('.sbar-msg', { hasText: 'stacked without a dark' }).getByRole('button', { name: 'Darks and flats' })).toBeVisible()
  await pop.locator('.sbar-msg', { hasText: 'stacked without a dark' }).getByRole('button', { name: 'Dismiss' }).click()
  await expect(bar).not.toContainText('stacked without a dark')
  // the next stacks say the same: the dismissal holds, also after a reload
  await page.reload()
  await expect(bar).toBeVisible()
  await expect(bar).not.toContainText('stacked without a dark')
})
