import { expect, Page, test } from '@playwright/test'
import { resetSimulators, tool } from './reset'

// Controls on the picture (docs/project/proposal-picture-controls.md): the slew pad, the Go to card, one card at a time, the mode switch and
// the record control. On the simulators.

const noonSite = () => {
  const utcH = (Date.now() % 86_400_000) / 3_600_000
  const lon = (((11 - utcH) * 15 + 180) % 360 + 360) % 360 - 180
  return { latitude: 20, longitude: lon }
}
const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { goto: unknown }

test.describe('Controls on the picture', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  test.afterEach(async ({ page }) => {
    await page.request.post('/api/mount/stop')
    await page.request.put('/api/profile', { data: { id: 'sun_ha' } })
    await page.request.put('/api/ui', { data: { key: 'ui.tab', value: 'camera' } })
    await page.request.post('/api/notices/ack', { data: {} })
  })

  test('the slew pad is on the picture on every tab, closes with Close and Escape, and the Aim tab points to it', async ({ page }) => {
    await page.goto('/')
    const chip = page.getByRole('button', { name: 'Slew pad' })
    await expect(chip).toBeVisible()
    await chip.click()
    const card = page.getByRole('dialog', { name: 'Slew pad' })
    await expect(card).toBeVisible()
    await expect(card.getByRole('button', { name: 'STOP' })).toBeVisible()
    await expect(card.getByRole('button', { name: 'North: hold to move' })).toBeEnabled()
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(card).toBeHidden()
    await chip.click()
    await expect(card).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(card).toBeHidden()
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await expect(page.getByRole('button', { name: 'Slew pad', exact: true })).toBeVisible()
    // the tab no longer carries a second button for it: the rail's Slew icon is the way in
    await expect(page.getByRole('button', { name: 'Open the slew pad' })).toHaveCount(0)
    await page.getByRole('button', { name: 'Slew pad', exact: true }).click()
    await expect(card).toBeVisible()
  })

  test('only one card is open on the picture: opening the plate solve card closes the slew pad', async ({ page }) => {
    await page.request.put('/api/profile', { data: { id: 'moon' } })
    await page.goto('/')
    await page.getByRole('button', { name: 'Slew pad' }).click()
    await expect(page.getByRole('dialog', { name: 'Slew pad' })).toBeVisible()
    // the card can sit over the tools drawer on a short picture (the vitals row takes 45 px of it): the click goes to the button itself
    await (await tool(page, page.getByTestId('solve-open'))).dispatchEvent('click')
    await expect(page.getByTestId('solve-card')).toBeVisible()
    await expect(page.getByRole('dialog', { name: 'Slew pad' })).toBeHidden()
  })

  test('the Go to card starts a Go to itself: the target list and the button are in it, and the progress takes its place once it runs', async ({ page }) => {
    test.setTimeout(60_000)
    expect((await page.request.put('/api/site', { data: noonSite() })).ok()).toBe(true)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await page.getByTestId('goto-launch-btn').click()
    const card = page.getByRole('dialog', { name: 'Go to' })
    await expect(card).toBeVisible()
    // idle: the control is in the card (the Aim tab only has a button that opens it)
    await expect(card.getByRole('button', { name: /^Go to (Sun|\u2026)/ })).toBeVisible()
    await card.getByRole('button', { name: /^Go to Sun/ }).click()
    await expect(card.getByRole('alertdialog', { name: 'Go to the Sun' })).toBeVisible()
    await card.getByRole('button', { name: 'Cancel' }).click()
    await card.getByRole('button', { name: /^Go to Sun/ }).click()
    await card.getByRole('alertdialog').getByRole('button', { name: 'Go to Sun' }).click()
    // running: where it goes, how far is left, STOP
    await expect(card).toContainText('Going to the Sun', { timeout: 10_000 })
    await expect(card.getByText('Left')).toBeVisible()
    await card.getByRole('button', { name: 'STOP' }).first().click()
    await expect.poll(async () => (await status(page)).goto, { timeout: 10_000 }).toBeNull()
  })

  test('the Aim tab offers to learn where the object is (the pointing offset) in an open block, and says plainly when it cannot; the card does not repeat it', async ({ page }) => {
    expect((await page.request.put('/api/site', { data: noonSite() })).ok()).toBe(true)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    const block = page.locator('.offset-block')
    await expect(block).toBeVisible()
    await block.getByRole('button', { name: 'Learn now' }).click()
    // either it learned (the tag shows the side, Forget is enabled) or it says why not, in words: never silent
    await expect(block.getByRole('button', { name: 'Forget', disabled: false }).or(page.locator('.error, .err, [role=alert]').first())).toBeVisible({ timeout: 25_000 })
    if (await block.getByRole('button', { name: 'Forget' }).isEnabled()) await block.getByRole('button', { name: 'Forget' }).click()
    await page.getByTestId('goto-launch-btn').click()
    await expect(page.getByRole('dialog', { name: 'Go to' })).toBeVisible()
    await expect(page.getByRole('dialog', { name: 'Go to' }).getByRole('button', { name: 'Learn now' })).toHaveCount(0)
  })

  test('the Aim tab Go to section is a launcher: its button opens the card over the picture, with no Go to button of its own; the rail icon is greyed without a mount', async ({ page }) => {
    expect((await page.request.put('/api/site', { data: noonSite() })).ok()).toBe(true) // the Sun must be up for the launcher to be enabled
    for (const [w, h] of [[320, 640], [360, 740], [390, 844], [412, 915], [1180, 820]]) {
      await page.setViewportSize({ width: w, height: h })
      await page.goto('/')
      await page.getByRole('tab', { name: /^Aim/ }).click()
      await expect(page.getByRole('button', { name: /^Go to (Sun|\u2026)/ })).toHaveCount(0)
      const open = page.getByTestId('goto-launch-btn')
      await open.scrollIntoViewIfNeeded()
      await open.click()
      const card = page.getByRole('dialog', { name: 'Go to' })
      await expect(card).toBeVisible()
      await expect(card.getByLabel('Go to target')).toBeVisible()
      // the card stays clear of the tab bar and inside the screen. A card is placed and may still be moving when it first shows: poll for the rule to hold
      // (a one-shot reading of its box caught it half way on a loaded runner), and say what was measured when it never does
      const where = async () => {
        const box = (await card.boundingBox())!
        const tabs = (await page.getByRole('tablist').first().boundingBox())!
        // no overlap with the tab bar, wherever the layout puts it (top on a phone, bottom on a desktop)
        const ok = (box.y >= tabs.y + tabs.height - 1 || box.y + box.height <= tabs.y + 1) && box.y + box.height <= h + 1 && box.x >= 0 && box.x + box.width <= w + 1
        return ok ? 'inside' : `box ${JSON.stringify(box)} tabs ${JSON.stringify(tabs)} in ${w} x ${h}`
      }
      await expect.poll(where, { timeout: 5000 }).toBe('inside')
      await card.getByRole('button', { name: 'Close' }).click()
    }
  })

  test('the Aim tab fits a tablet without scrolling its Go to section away: the launcher is on screen at 1180 x 820', async ({ page }) => {
    await page.setViewportSize({ width: 1180, height: 820 })
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await expect(page.getByTestId('goto-launch-btn')).toBeInViewport()
  })

  test('a Go to shows its card with where it goes and how far is left; Close keeps the rail icon with its distance; STOP ends it', async ({ page }) => {
    test.setTimeout(60_000)
    expect((await page.request.put('/api/site', { data: noonSite() })).ok()).toBe(true)
    await page.goto('/')
    expect((await page.request.post('/api/mount/goto', { data: { target: 'sun', confirm: true, allow_unsynced_clock: true, allow_below_horizon: false } })).ok()).toBe(true)
    const card = page.getByRole('dialog', { name: 'Go to' })
    await expect(card).toBeVisible({ timeout: 10_000 })
    await expect(card).toContainText('Going to the Sun')
    await expect(card.getByText('Left')).toBeVisible()
    await expect(card.getByRole('button', { name: 'STOP' })).toBeVisible()
    // Close hides the card, the Go to goes on, a chip stays
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(card).toBeHidden()
    expect((await status(page)).goto).not.toBeNull()
    const chip = page.getByTestId('goto-open')
    await expect(chip).toHaveAttribute('aria-pressed', 'false')
    await expect(chip.locator('.rail-badge')).toBeVisible()
    await chip.click()
    await expect(card).toBeVisible()
    await card.getByRole('button', { name: 'STOP' }).click()
    await expect.poll(async () => (await status(page)).goto, { timeout: 10_000 }).toBeNull()
  })

  test('the mode switch is beside the record button on every tab, and Snap is only there in video mode', async ({ page }) => {
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.exposureMode'))
    await page.reload()
    const mode = page.getByRole('radiogroup', { name: 'Exposure mode' })
    await expect(mode).toBeVisible()
    await expect(page.getByRole('button', { name: 'Snap', exact: true })).toBeVisible()
    await mode.getByRole('radio', { name: 'Still' }).click()
    await expect(page.getByRole('button', { name: 'Snap', exact: true })).toHaveCount(0)
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await expect(mode).toBeVisible()
    await mode.getByRole('radio', { name: 'Video' }).click()
    await expect(page.getByRole('button', { name: 'Snap', exact: true })).toBeVisible()
  })

  test('the rail is left of the picture on every tab; Go to and Focus are always there and grey out, with their reason, without a mount or a focuser', async ({ page }, info) => {
    await page.request.post('/api/mount/disconnect')
    await page.goto('/')
    const rail = page.getByRole('navigation', { name: 'Picture panels and tools' })
    await expect(rail).toBeVisible()
    const live = (await page.locator('.live').boundingBox())!
    expect((await rail.boundingBox())!.x + (await rail.boundingBox())!.width, 'the rail is outside the picture').toBeLessThanOrEqual(live.x + 1)
    const goto = page.getByTestId('goto-open')
    // the rail scrolls when it is taller than its room (a phone in portrait): an arrow says so
    if (info.project.name === 'phone') {
      await expect(rail.getByRole('button', { name: /More below/ })).toBeVisible()
      await rail.getByRole('button', { name: /More below/ }).click()
      await expect(rail.getByRole('button', { name: /More above/ })).toBeVisible({ timeout: 3000 })
    }
    await goto.scrollIntoViewIfNeeded()
    await expect(goto).toHaveAttribute('aria-disabled', 'true')
    await goto.click({ force: true })
    await expect(rail.getByRole('status')).toContainText('Connect the mount')
    const focus = page.getByTestId('focus-open')
    await focus.scrollIntoViewIfNeeded()
    await expect(focus).toHaveAttribute('aria-disabled', 'true')
    await focus.click({ force: true })
    await expect(rail.getByRole('status')).toContainText('No focuser')
    for (const t of ['Aim', 'Track', 'Record', 'More']) {
      await page.getByRole('tab', { name: new RegExp('^' + t) }).click()
      await expect(rail).toBeVisible()
    }
  })

  test('a card can be dragged over the whole page, never over the header, the tab bar or the status line, and is kept after a reload', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.card.slew'))
    await page.reload()
    await page.getByRole('button', { name: 'Slew pad', exact: true }).click()
    const card = page.getByRole('dialog', { name: 'Slew pad' })
    await expect(card).toBeVisible()
    const head = (await card.locator('.card-strip').boundingBox())!
    const header = (await page.locator('.top').boundingBox())!
    const sbar = (await page.locator('.sbar').boundingBox())!
    // far past the left edge and the top: it is stopped at the edge of the screen, below the header
    await page.mouse.move(head.x + 20, head.y + 60)
    await page.mouse.down()
    await page.mouse.move(-400, -400, { steps: 8 })
    await page.mouse.up()
    const box = (await card.boundingBox())!
    expect(box.x).toBeGreaterThanOrEqual(0)
    expect(box.y).toBeGreaterThanOrEqual(header.y + header.height - 1)
    // over the tab panel on the right is allowed (the whole page), the status line and the tab bar are not covered
    await page.mouse.move(box.x + 20, box.y + 60)
    await page.mouse.down()
    await page.mouse.move(1500, 1500, { steps: 8 })
    await page.mouse.up()
    const far = (await card.boundingBox())!
    expect(far.x + far.width).toBeLessThanOrEqual(1281)
    expect(far.y + far.height).toBeLessThanOrEqual(sbar.y + 1)
    await page.reload()
    await page.getByRole('button', { name: 'Slew pad', exact: true }).click()
    const again = (await page.getByRole('dialog', { name: 'Slew pad' }).boundingBox())!
    expect(Math.abs(again.x - far.x)).toBeLessThan(2)
  })

  test('the record button is still while nothing records (also in Still mode), and Region steps out of Hide controls', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('radio', { name: 'Still' }).click()
    await page.waitForTimeout(2500)
    const glyph = page.locator('.quick-rec .rec-glyph')
    await expect(glyph).toBeVisible()
    await expect(glyph).not.toHaveClass(/pulse/)
    await expect(glyph.locator('circle[stroke-dasharray]')).toHaveCount(0)
    await page.getByRole('radio', { name: 'Video' }).click()
    await page.getByRole('button', { name: 'Hide controls' }).click()
    await expect(page.locator('.tabs')).toBeHidden()
    await (await tool(page, page.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Region…' }))).click()
    await expect(page.getByTestId('region-panel')).toBeVisible()
    await expect(page.getByRole('button', { name: 'Hide controls' })).toBeVisible()
    await page.getByRole('button', { name: 'Cancel' }).click()
  })

  test('no word on the rail overflows its icon', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 }) // tall enough for the words
    await page.goto('/')
    // the wide fonts of other systems (a Raspberry Pi's DejaVu, Windows' Verdana) are what overflowed first
    await page.addStyleTag({ content: '* { font-family: Verdana, "DejaVu Sans", sans-serif !important; letter-spacing: .02em !important }' })
    await expect(page.locator('.rail-label').first()).toBeVisible()
    const bad = await page.evaluate(() => [...document.querySelectorAll('.rail-label')].filter((e) => (e as HTMLElement).scrollWidth > (e as HTMLElement).clientWidth + 0.5).map((e) => e.textContent))
    // 'Prominence' is 82 px in a bold Verdana at the 12 px floor (#1394), in a 70 px label: it ends in an ellipsis there, by design; every other word fits
    expect(bad.filter((w) => w !== 'Prominence')).toEqual([])
  })

  test('a chip can be discarded, and comes back when its condition ends and happens again', async ({ page }) => {
    await page.request.put('/api/mount/auto-site-time', { data: { enabled: false } })
    await page.goto('/')
    await page.evaluate(() => sessionStorage.removeItem('rf.chipsGone'))
    await page.request.post('/api/debug/sim-mount-clock', { data: { time_offset_s: 600, latitude_deg: 40, longitude_east_deg: -105 } })
    const chip = page.locator('.chip.notes')
    await expect(chip).toBeVisible()
    await page.getByRole('button', { name: 'Hide the notes chip' }).click()
    await expect(chip).toHaveCount(0)
    await page.reload()
    await expect(page.locator('.chips-wrap .chip.notes')).toHaveCount(0) // still discarded after a reload
    // the condition ends and happens again: the chip is back
    await page.request.post('/api/mount/sync-site-time')
    await expect.poll(async () => page.evaluate(() => sessionStorage.getItem('rf.chipsGone')), { timeout: 15_000 }).toBe('[]')
    await page.request.post('/api/debug/sim-mount-clock', { data: { time_offset_s: 600, latitude_deg: 40, longitude_east_deg: -105 } })
    await expect(page.locator('.chip.notes')).toBeVisible({ timeout: 15_000 })
    await page.request.post('/api/mount/sync-site-time')
    await page.request.put('/api/mount/auto-site-time', { data: { enabled: true } })
  })

  test('Video and Still each keep their own exposure, remembered per camera', async ({ page }) => {
    test.setTimeout(150_000)
    const exposure = async () => ((await (await page.request.get('/api/status')).json()) as { camera: { controls: { id: string; value: number }[] } }).camera.controls.find((c) => c.id === 'exposure_us')!.value
    const manual = async () => ((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure
    const setExp = (v: number) => page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: v } })
    // The page starts with nothing remembered: cleared before it runs (clearing after it had loaded, and reloading, let the first page write the old exposure back
    // into the memory, and the second put it on the camera after this test had set its own: the video exposure then came back as the old one, #474).
    await page.addInitScript(() => { if (!sessionStorage.getItem('exposureTestCleared')) { sessionStorage.setItem('exposureTestCleared', '1'); localStorage.removeItem('rf.exposureMode'); localStorage.removeItem('rf.exposureMemory') } })
    await page.goto('/')
    const memory = (mode: string) => page.evaluate((m) => { const all = JSON.parse(localStorage.getItem('rf.exposureMemory') ?? '{}') as Record<string, Record<string, { exposureUs: number }>>; return all['simulator:sim0']?.[m]?.exposureUs ?? null }, mode)
    await expect.poll(() => memory('video'), { message: 'the page has finished its start: it knows this camera' }).not.toBeNull()
    await setExp(3000)
    await expect.poll(exposure).toBe(3000)
    await expect(page.getByText('3.00 ms').first()).toBeVisible() // the screen has it too before the mode is switched
    await expect.poll(() => memory('video'), { message: 'the page remembers it for Video' }).toBe(3000)
    const mode = page.getByRole('radiogroup', { name: 'Exposure mode' })
    await mode.getByRole('radio', { name: 'Still' }).click()
    await expect.poll(manual, { timeout: 30_000 }).toBe(true)
    await expect.poll(exposure, { timeout: 30_000 }).toBeGreaterThanOrEqual(1_000_000) // a still starts long
    await setExp(1_500_000)
    await expect.poll(exposure).toBe(1_500_000)
    await expect(page.getByText('1.50 s').first()).toBeVisible()
    await mode.getByRole('radio', { name: 'Video' }).click()
    await expect.poll(manual, { timeout: 30_000 }).toBe(false)
    await expect.poll(exposure, { timeout: 30_000 }).toBe(3000) // video's own exposure is back
    await expect(page.getByText('3.00 ms').first()).toBeVisible()
    await mode.getByRole('radio', { name: 'Still' }).click()
    await expect.poll(manual, { timeout: 30_000 }).toBe(true)
    await expect.poll(exposure, { timeout: 30_000 }).toBe(1_500_000) // and still's
    // another camera has its own memory: its still starts at the first-time setting, not at this camera's 1.5 s
    await page.request.post('/api/camera/close')
    await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim_osc' } })
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { id: string } | null }).camera?.id, { timeout: 30_000 }).toBe('sim_osc')
    await expect.poll(exposure, { timeout: 15_000 }).not.toBe(1_500_000)
    await expect.poll(async () => (await page.evaluate(() => localStorage.getItem('rf.exposureMemory')) ?? '').includes('simulator:sim0'), { timeout: 5000 }).toBe(true)
    await mode.getByRole('radio', { name: 'Video' }).click() // at once after the open: the page's own push of Still must not outlast this press (#474)
    await expect.poll(manual, { timeout: 30_000 }).toBe(false)
    await expect(mode.getByRole('radio', { name: 'Video' })).toHaveAttribute('aria-checked', 'true') // and the page shows what the server has
    await page.request.post('/api/camera/close')
    await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
    await setExp(2000) // the next test starts from a quick camera
    await page.request.put('/api/preview', { data: { stretch: false } })
  })

  test('a page that loads does not send its remembered exposure to the box', async ({ page }) => {
    test.setTimeout(60_000)
    const exposure = async () => ((await (await page.request.get('/api/status')).json()) as { camera: { controls: { id: string; value: number }[] } }).camera.controls.find((c) => c.id === 'exposure_us')!.value
    await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
    await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 3000 } })
    await expect.poll(exposure).toBe(3000)
    // an old exposure in this browser's memory (what the page used to put back when it loaded)
    await page.addInitScript(() => {
      if (sessionStorage.getItem('seededMemory')) return
      sessionStorage.setItem('seededMemory', '1')
      localStorage.setItem('rf.exposureMode', 'video')
      localStorage.setItem('rf.exposureMemory', JSON.stringify({ 'simulator:sim0': { video: { exposureUs: 7800, stretch: false } } }))
    })
    await page.goto('/')
    // the page has finished its start when it follows the box: its memory now holds what the box reports, not the old value
    await expect.poll(() => page.evaluate(() => (JSON.parse(localStorage.getItem('rf.exposureMemory') ?? '{}') as Record<string, Record<string, { exposureUs: number }>>)['simulator:sim0']?.video?.exposureUs ?? null)).toBe(3000)
    expect(await exposure()).toBe(3000)
    await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } }) // the next test starts from a quick camera
  })

  test('a refused switch to Still on load keeps Still (issue 247) and tries again', async ({ page }) => {
    test.setTimeout(60_000)
    const manual = async () => ((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure
    await page.request.put('/api/camera/manual-exposure', { data: { enabled: false } })
    await page.addInitScript(() => { if (!sessionStorage.getItem('seeded')) { sessionStorage.setItem('seeded', '1'); localStorage.setItem('rf.exposureMode', 'long') } })
    let refusals = 0
    await page.route('**/api/camera/manual-exposure', (route) => {
      if (route.request().method() === 'PUT' && refusals < 2) { refusals++; return route.fulfill({ status: 409, contentType: 'application/json', body: JSON.stringify({ error: 'the camera is busy' }) }) }
      return route.continue()
    })
    await page.goto('/')
    const mode = page.getByRole('radiogroup', { name: 'Exposure mode' })
    await expect(mode.getByRole('radio', { name: 'Still' })).toHaveAttribute('aria-checked', 'true')
    await expect.poll(() => refusals, { timeout: 10_000 }).toBe(2)
    expect(await page.evaluate(() => localStorage.getItem('rf.exposureMode'))).toBe('long')
    await expect(mode.getByRole('radio', { name: 'Still' })).toHaveAttribute('aria-checked', 'true')
    await expect.poll(manual, { timeout: 15_000 }).toBe(true) // asked again, the server follows
    expect(await page.evaluate(() => localStorage.getItem('rf.exposureMode'))).toBe('long')
    await mode.getByRole('radio', { name: 'Video' }).click()
    await expect.poll(manual, { timeout: 10_000 }).toBe(false)
    await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 2000 } })
    await page.request.put('/api/preview', { data: { stretch: false } })
  })
})
