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

  test('with no mount connected the Aim tab shows the connect form and no meridian message, and has no Polar alignment (it is a deep-sky panel)', async ({ page }) => {
    await patchStatus(page, (s) => { s.mount = null; s.auto_flip = { ...(s.auto_flip ?? {}), enabled: true, stage: 'waiting', message: 'The planet is past the meridian; the mount flips when it reaches its own (about 0 min).' } })
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(panel(page).getByText('Connect the mount').first()).toBeVisible()
    await expect(panel(page).getByText('Polar alignment')).toHaveCount(0)
    await expect(page.getByText('past the meridian')).toHaveCount(0)
  })

  test('the first screen shows the mount, tracking and the Go to button, on every phone size and on a tablet', async ({ page }) => {
    for (const [w, h] of [[390, 844], [412, 915], [1180, 820]]) {
      await page.setViewportSize({ width: w, height: h })
      await page.goto('/')
      await tab(page, 'Aim')
      const box = (await panel(page).boundingBox())!
      for (const el of [page.getByRole('switch', { name: /tracking$/ }), page.getByTestId('goto-launch-btn'), page.locator('.offset-block .btnrow')]) {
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

  test('the Go to Sun confirmation always says to check the solar filter, and nothing is ticked for you', async ({ page }) => {
    // the button needs the Sun up, at whatever hour this runs: a site on the equator where it is noon now
    const now = new Date()
    const noonAt = (12 - now.getUTCHours() - now.getUTCMinutes() / 60) * 15
    await put(page, '/site', { latitude: 0, longitude: noonAt < -180 ? noonAt + 360 : noonAt })
    await page.goto('/')
    await tab(page, 'Aim')
    await page.getByTestId('goto-launch-btn').click()
    await page.getByRole('button', { name: /^Go to Sun$/ }).click()
    const ask = page.getByRole('alertdialog', { name: /^Go to (the )?Sun/ })
    await expect(ask).toContainText('Check that a solar filter is on the front of the telescope before the Sun is in view.')
    await expect(ask.getByRole('checkbox')).toHaveCount(0)
    await expect(ask.getByRole('button', { name: /^Go to (the )?Sun/ })).toBeEnabled()
  })

  test('with the Sun below the horizon Go to the Sun is greyed and the line under it says why', async ({ page }) => {
    await patchStatus(page, (s) => { s.sky_sun = { ...s.sky_sun, altitude_deg: -12 } })
    await page.goto('/')
    await tab(page, 'Aim')
    const btn = page.getByTestId('goto-launch-btn')
    await expect(btn).toBeDisabled()
    await expect(page.locator('#why-goto-below-launch')).toContainText('below the horizon')
    await expect(btn).toHaveAttribute('aria-describedby', 'why-goto-below-launch')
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

  test('the Centre-the-Sun chip stays until it is answered: it has no discard cross, and a tap asks the server to learn (#1277)', async ({ page }) => {
    await patchStatus(page, (s) => { if (s.mount) s.mount.pointing_prompt = 'sun' })
    const learn = page.waitForRequest((r) => r.url().endsWith('/api/mount/pointing-offset') && r.method() === 'POST')
    await page.goto('/')
    const chip = page.getByRole('button', { name: /Sun framed\? Learn now/ })
    await expect(chip).toBeVisible()
    await expect(page.getByRole('button', { name: /Hide the pointing chip/ })).toHaveCount(0)
    await chip.click()
    expect((await learn).postDataJSON()).toEqual({ learn: true })
    await expect(chip).toBeVisible() // answering is the server's business: the chip goes when the prompt does
  })

  test('the pointing offset is an open block: Learn now and Forget side by side, the side and the age in its head, the flip jump with Clear', async ({ page }) => {
    await page.goto('/')
    await tab(page, 'Aim')
    const block = page.locator('.offset-block')
    await expect(block).toContainText('not learned yet')
    await expect(block).toContainText('Frame the Sun as you like, then tap Learn now.')
    await expect(block.getByRole('button', { name: 'Forget' })).toBeDisabled()
    let state: 'east' | 'derived' = 'east' // one patch for the whole test: a second route would not replace the first
    await patchStatus(page, (st) => {
      if (state === 'east') st.mount.pointing_offset = { side: 'east', dra_deg: 0.48, ddec_deg: -0.96, age_s: 28800, derived: false, old: false }
      else { st.mount.pointing_offset = { side: 'west', dra_deg: 0.48, ddec_deg: -0.96, age_s: 28800, derived: true, old: true }; st.mount.flip_jump = { dra_deg: -0.6, ddec_deg: 1.32, n: 1, age_s: 90000, } }
    })
    await page.reload()
    await tab(page, 'Aim')
    await expect(block.locator('.ob-tag')).toHaveText('east side · 8 h ago')
    await expect(block.locator('.ob-nums')).toHaveText('+0.48° across · −0.96° up')
    await expect(block.locator('.ob-sides')).toContainText('East side')
    const [a, b] = [(await block.getByRole('button', { name: 'Learn now' }).boundingBox())!, (await block.getByRole('button', { name: 'Forget' }).boundingBox())!]
    expect(Math.abs(a.y - b.y)).toBeLessThan(4) // side by side
    expect(a.height).toBeGreaterThanOrEqual(43.5)
    expect(b.height).toBeGreaterThanOrEqual(43.5)
    // no flip jump known: said, and Clear is greyed
    await expect(block.locator('.ob-sides')).toContainText('none yet: the next flip will search')
    await expect(block.getByRole('button', { name: 'Clear' })).toBeDisabled()
    // an offset worked out from the other side, and a learned flip jump
    state = 'derived'
    await page.reload()
    await tab(page, 'Aim')
    await expect(block.locator('.ob-tag')).toHaveText('other side · old')
    await expect(block.locator('.ob-nums')).toContainText('from the east side')
    await expect(block.locator('.ob-sides')).toContainText('RA −0.60°, Dec +1.32°')
    await expect(block.getByRole('button', { name: 'Clear' })).toBeEnabled()
  })

  test('Where it points and Tracking rate are rows (the rate in the Setup group), and there is no Next button', async ({ page }) => {
    await page.goto('/')
    await tab(page, 'Aim')
    await expect(page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Where it points' }) })).toBeVisible()
    await expect(page.locator('h3.grp', { hasText: 'Setup' })).toBeVisible()
    const rate = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Tracking rate' }) })
    await expect(rate.locator('.disc-sum')).toHaveText('Solar')
    await rate.locator('summary').click()
    await expect(rate.getByRole('group', { name: 'Tracking rate' })).toBeVisible()
    await expect(page.getByRole('button', { name: /^Next/ })).toHaveCount(0)
  })

  test('the Moon profile advice to switch to Lunar sits right under the tracking switch and the rate buttons, above the Go to button', async ({ page }) => {
    await put(page, '/profile', { id: 'moon' })
    await page.goto('/')
    await tab(page, 'Aim')
    const advice = page.locator('.needs', { hasText: 'Use Lunar rate' })
    await expect(advice).toBeVisible()
    const [r, a, g] = [(await page.getByRole('switch', { name: /tracking$/ }).boundingBox())!, (await advice.boundingBox())!, (await page.getByTestId('goto-launch-btn').boundingBox())!]
    expect(a.y).toBeGreaterThanOrEqual(r.y + r.height - 1)
    expect(a.y + a.height).toBeLessThanOrEqual(g.y + 1)
    await expect(page.getByTestId('goto-launch-btn')).toHaveText(/^Go to the Moon/)
  })

  test('at home with the Sun profile and the Star rate the card offers only the rate: it sets it, starts no tracking and the mount does not move', async ({ page }) => {
    const mount = async () => (await (await page.request.get('/api/status')).json()).mount
    expect((await page.request.post('/api/mount/home', { data: { confirm: true } })).ok()).toBe(true)
    await expect.poll(async () => (await mount()).at_home).toBe(true)
    expect((await page.request.post('/api/mount/tracking', { data: { rate: 'sidereal' } })).ok()).toBe(true)
    await expect.poll(async () => (await mount()).rate).toBe('sidereal')
    expect((await mount()).tracking).toBe(false)
    await page.goto('/')
    await tab(page, 'Aim')
    const card = page.locator('.needs', { hasText: 'Solar (Sun) suits' })
    await expect(card).toContainText('The tracking rate is Star; Solar (Sun) suits this profile. Tracking stays off.')
    await expect(page.getByRole('button', { name: /and track/ })).toHaveCount(0)
    const before = (await mount()).pointing
    await card.getByRole('button', { name: 'Use Solar rate' }).click()
    await expect.poll(async () => (await mount()).rate).toBe('solar')
    await expect(card).toHaveCount(0)
    const after = await mount()
    expect(after.tracking).toBe(false)
    expect(after.at_home).toBe(true)
    expect(after.slewing).toBeFalsy()
    expect([after.pointing.ra_hours, after.pointing.dec_deg]).toEqual([before.ra_hours, before.dec_deg]) // the sky's own numbers (age, altitude) move with the clock
    await expect(page.getByRole('switch', { name: /tracking$/ })).not.toBeChecked()
  })

  test('already tracking at the wrong rate the card says so and the button changes only the rate', async ({ page }) => {
    await put(page, '/profile', { id: 'moon' })
    expect((await page.request.post('/api/mount/tracking', { data: { enabled: true, rate: 'solar' } })).ok()).toBe(true)
    await page.goto('/')
    await tab(page, 'Aim')
    const card = page.locator('.needs', { hasText: 'Tracking is Solar' })
    await expect(card).toContainText('Switch to Lunar (Moon)?')
    await card.getByRole('button', { name: 'Switch to Lunar' }).click()
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).mount.rate).toBe('lunar')
    expect((await (await page.request.get('/api/status')).json()).mount.tracking).toBe(true)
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

  test('Focus after the flip is on by default, greyed with its reason without a focuser, and switches off and on with one', async ({ page }) => {
    await page.request.post('/api/focuser/close')
    await put(page, '/mount/flip-autofocus', { enabled: true, span: 200 })
    await page.goto('/')
    await tab(page, 'Aim')
    const row = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Meridian flip$/ }) })
    await row.locator('summary').first().click()
    await row.getByText('Automatic flip and turning').click()
    const box = row.getByTestId('flip-autofocus')
    const sw = box.getByRole('switch', { name: 'Focus after the flip' })
    await expect(sw).toBeDisabled()
    await expect(box).toContainText('Needs a focuser: connect one in the Focus tab.')
    try {
      await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
      await expect(sw).toBeEnabled()
      await expect(sw).toBeChecked()
      await expect(box).toContainText('200 steps either side')
      await sw.click()
      await expect(sw).not.toBeChecked()
      await expect.poll(async () => (await (await page.request.get('/api/status')).json()).flip_autofocus.enabled).toBe(false)
      await sw.click()
      await expect(sw).toBeChecked()
    } finally {
      await put(page, '/mount/flip-autofocus', { enabled: true, span: 200 })
      await page.request.post('/api/focuser/close')
    }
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
