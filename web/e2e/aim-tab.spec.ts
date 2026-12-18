import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Aim tab after the critique of 2026-12-14 (proposal A): the first screen shows the mount and the one action; the readout is a neutral fact;
// the pointing offset is one row; the site is asked for once. On the simulators; status is patched on the WebSocket for states they cannot be put in.

const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const tab = (page: Page, name: string) => page.getByRole('tab', { name: new RegExp('^' + name) }).click()
// eslint-disable-next-line @typescript-eslint/no-explicit-any
async function patchStatus(page: Page, patch: (s: any) => void) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}
const panel = (page: Page) => page.getByRole('tabpanel').first()

test.describe('Aim tab', () => {
  test.beforeEach(async ({ page }, info) => {
    test.skip(info.project.name !== 'phone', 'the sizes are set in each test')
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await put(page, '/profile', { id: 'sun_ha' })
    await page.request.post('/api/mount/tracking', { data: { rate: 'solar' } }) // an earlier test may have left another rate, which adds the advice block
  })
  test.afterEach(async ({ page }) => {
    await page.unrouteAll()
    await put(page, '/profile', { id: 'sun_ha' })
  })

  test('with no mount connected the Aim tab keeps the Polar alignment row, greyed with its reason, and no meridian message shows', async ({ page }) => {
    await patchStatus(page, (s) => { s.mount = null; s.auto_flip = { ...(s.auto_flip ?? {}), enabled: true, stage: 'waiting', message: 'The planet is past the meridian; the mount flips when it reaches its own (about 0 min).' } })
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(panel(page).getByText('Connect the mount').first()).toBeVisible()
    await panel(page).getByText('Polar alignment').first().click()
    await expect(page.getByRole('button', { name: /^Expose done: solve and keep position/ })).toBeDisabled()
    await expect(page.locator('#why-polar')).toContainText('Connect the mount first')
    await expect(page.getByText('past the meridian')).toHaveCount(0)
  })

  test('the first screen shows the mount, tracking and the Go to button, on every phone size and on a tablet', async ({ page }) => {
    for (const [w, h] of [[390, 844], [412, 915], [1180, 820]]) {
      await page.setViewportSize({ width: w, height: h })
      await page.goto('/')
      await tab(page, 'Aim')
      const box = (await panel(page).boundingBox())!
      for (const el of [page.locator('.mount-head'), page.getByRole('switch', { name: /tracking$/ }), page.getByRole('group', { name: 'Tracking rate' }), page.getByTestId('goto-launch-btn')]) {
        const b = (await el.boundingBox())!
        expect(b.y, `${w}`).toBeGreaterThanOrEqual(box.y - 1)
        expect(b.y + b.height, `${w}`).toBeLessThanOrEqual(box.y + box.height + 1)
      }
    }
  })

  test('there is no slew pad button on the tab, no "off centre" and no "Move the image"', async ({ page }) => {
    await patchStatus(page, (s) => { s.sun = { pos: { x: 500, y: 300 }, radius: 200, partial: false } })
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(page.getByRole('button', { name: 'Open the slew pad' })).toHaveCount(0)
    await expect(panel(page)).not.toContainText(/off centre|Move the image|Open Go to|The Slew icon in the rail/)
    await expect(page.locator('.frame-readout')).toContainText(/^Sun: \d+ px from the middle of the picture\.$/)
  })

  test('while a Go to runs the Go to row is one line with its STOP, and the readout says only Slewing', async ({ page }) => {
    await patchStatus(page, (s) => { s.goto = { target: 'sun', phase: 'slewing', ra_hours: 1, dec_deg: 2, from_ra_hours: 3, from_dec_deg: 4, distance_deg: 12.4, attempt: 0 }; s.mount.slewing = true })
    await page.goto('/')
    await tab(page, 'Aim')
    const row = page.locator('.goto-running')
    await expect(row).toContainText('Going to the Sun · 12.4° left')
    await expect(page.getByTestId('goto-launch-btn')).toHaveCount(0)
    const stop = row.getByRole('button', { name: 'STOP' })
    expect((await stop.boundingBox())!.height).toBeGreaterThanOrEqual(43.5)
    await expect(page.locator('.frame-readout')).toHaveText('Slewing.')
  })

  test('the Go to button is greyed with its reason when the mount is parked and when there is no site', async ({ page }) => {
    await patchStatus(page, (s) => { s.mount.park = 'parked' })
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(page.getByTestId('goto-launch-btn')).toBeDisabled()
    await expect(page.locator('#why-goto-launch')).toHaveText('The mount is parked.')
    await page.unrouteAll()
    await patchStatus(page, (s) => { s.site = null })
    await page.reload()
    await tab(page, 'Aim')
    await expect(page.getByTestId('goto-launch-btn')).toBeDisabled()
    await expect(page.locator('#why-goto-launch')).toContainText('Needs your site')
  })

  test('the site is asked for once on the tab, and the flip, its summary and the clock only say they need it', async ({ page }) => {
    await patchStatus(page, (s) => { s.site = null })
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(page.locator('#why-site')).toHaveCount(1)
    await expect(page.locator('#why-site').getByRole('button', { name: 'Type it in' })).toBeVisible()
    await page.locator('summary', { hasText: 'Meridian flip' }).first().click()
    await expect(panel(page).getByRole('button', { name: 'Use my location' })).toHaveCount(1)
    await expect(panel(page).getByText('Set your site (Settings, Site and clock)')).toHaveCount(0)
    await expect(page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Meridian flip' }) }).locator('.disc-sum').first()).toContainText('needs your site')
  })

  test('the pointing offset is one row: closed it says not learned yet or the numbers, open it has both buttons side by side', async ({ page }) => {
    await page.goto('/')
    await tab(page, 'Aim')
    const row = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Pointing offset' }) })
    await expect(row.locator('.disc-sum')).toHaveText('not learned yet')
    await patchStatus(page, (s) => { s.mount.pointing_offset = { side: 'east', dra_deg: 0.48, ddec_deg: -0.96, age_s: 28800, derived: false, old: false } })
    await page.reload()
    await tab(page, 'Aim')
    await expect(row.locator('.disc-sum')).toContainText('+0.48°, −0.96°')
    await expect(row.locator('.disc-sum')).toContainText('8 h ago')
    await row.locator('summary').click()
    const remember = row.getByRole('button', { name: 'Remember where it is now' })
    const forget = row.getByRole('button', { name: 'Forget it' })
    const [a, b] = [(await remember.boundingBox())!, (await forget.boundingBox())!]
    expect(Math.abs(a.y - b.y)).toBeLessThan(4) // side by side
    expect(a.height).toBeGreaterThanOrEqual(43.5)
    expect(b.height).toBeGreaterThanOrEqual(43.5)
    await expect(row).toContainText('Frame the object as you like first')
  })

  test('the Moon profile advice to switch to Lunar sits right under the tracking switch and the rate buttons, above the Go to button', async ({ page }) => {
    await put(page, '/profile', { id: 'moon' })
    await page.goto('/')
    await tab(page, 'Aim')
    const advice = page.locator('.needs', { hasText: 'Switch to Lunar' })
    await expect(advice).toBeVisible()
    const [r, a, g] = [(await page.getByRole('group', { name: 'Tracking rate' }).boundingBox())!, (await advice.boundingBox())!, (await page.getByTestId('goto-launch-btn').boundingBox())!]
    expect(a.y).toBeGreaterThanOrEqual(r.y + r.height - 1)
    expect(a.y + a.height).toBeLessThanOrEqual(g.y + 1)
    await expect(page.getByTestId('goto-launch-btn')).toHaveText(/^Go to the Moon/)
  })

  test('the Meridian flip row has a summary and holds the automatic flip in a second row', async ({ page }) => {
    await page.goto('/')
    await tab(page, 'Aim')
    const row = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Meridian flip$/ }) })
    await expect(row.locator('.disc-sum').first()).toContainText(/^auto (on|off) · (crosses in|crossed)/)
    await row.locator('summary').first().click()
    await expect(row.getByRole('button', { name: 'Record position' })).toBeVisible()
    await expect(row.getByRole('switch', { name: 'Flip automatically' })).toBeHidden()
    await row.getByText('Automatic flip and turning').click()
    await expect(row.getByRole('switch', { name: 'Flip automatically' })).toBeVisible()
  })

  test('a mount used before and found again is one Connect button; the form is behind Change mount', async ({ page }) => {
    await page.request.post('/api/mount/disconnect')
    await put(page, '/ui', { key: 'mount.driver', value: 'zwo' })
    await put(page, '/ui', { key: 'mount.device', value: '/dev/ttyACM9' })
    const ports = [{ path: '/dev/ttyACM9', label: 'usb-ZWO_AM3-if00', driver: 'zwo', model: 'ZWO AM3' }]
    await page.route('**/api/mount/ports', (r) => r.fulfill({ json: ports }))
    await page.route('**/api/mount/detect', (r) => r.fulfill({ json: ports }))
    try {
      await page.setViewportSize({ width: 390, height: 844 })
      await page.goto('/')
      await tab(page, 'Aim')
      const btn = page.getByRole('button', { name: 'Connect ZWO AM3 (USB cable)' })
      await expect(btn).toBeInViewport()
      await expect(page.getByRole('button', { name: 'Find my mount' })).toBeHidden()
      await page.getByText('Change mount').click()
      await expect(page.getByRole('button', { name: 'Find my mount' })).toBeVisible()
    } finally {
      await put(page, '/ui', { key: 'mount.device', value: '' })
    }
  })

  test('without a known mount the Connect button is right under the fields, above the driver notes, on a phone', async ({ page }) => {
    await page.request.post('/api/mount/disconnect')
    await page.setViewportSize({ width: 390, height: 844 })
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(page.getByRole('button', { name: 'Connect mount' })).toBeInViewport()
  })
})
