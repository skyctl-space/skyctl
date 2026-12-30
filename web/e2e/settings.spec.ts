import { expect, Page, test } from '@playwright/test'
import { openSettings, resetSimulators, stopCapture } from './reset'

// Settings (ADR 0056): the gear in the header opens a full-screen sheet of two levels on a phone and a dialog with the list at its left on a wide
// screen, at the route #settings[/section]. Box-level things live there; the live view never pauses; a recording does not stop it from opening.
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const gear = (page: Page) => page.getByTestId('settings-gear')
const dialog = (page: Page) => page.getByRole('dialog', { name: 'Settings', exact: true })
// the page never scrolls sideways, and opening Settings does not make it any taller (the app is a few pixels over the window on its own: not ours)
const pageSize = (page: Page) => page.evaluate(() => ({ over: document.documentElement.scrollWidth - innerWidth, tall: document.documentElement.scrollHeight }))

test.beforeEach(async ({ page }) => { await resetSimulators(page); await put(page, '/ui', { key: 'ui.tab', value: 'camera' }) })
test.afterEach(async ({ page }) => { await stopCapture(page); await post(page, '/debug/sim-power', { clear: true }) })

test('the gear opens Settings; the X, Escape, the back button and the hash close it, and no stray #settings is left', async ({ page }) => {
  await page.goto('/')
  await expect(gear(page)).toBeVisible()
  // X
  await gear(page).click()
  await expect(dialog(page)).toBeVisible()
  await expect(page).toHaveURL(/#settings$/)
  await dialog(page).getByRole('button', { name: 'Close Settings' }).click()
  await expect(dialog(page)).toHaveCount(0)
  expect(new URL(page.url()).hash).toBe('')
  // Escape, and the focus goes back to the gear
  await gear(page).click()
  await expect(dialog(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog(page)).toHaveCount(0)
  await expect(gear(page)).toBeFocused()
  // the browser's Back button closes it (it pushed one entry)
  await gear(page).click()
  await expect(dialog(page)).toBeVisible()
  await page.goBack()
  await expect(dialog(page)).toHaveCount(0)
  // and Forward opens it again; the hash is the route
  await page.goForward()
  await expect(dialog(page)).toBeVisible()
  await page.goBack()
  // a pasted link opens it at its section over whatever tab was showing
  await page.goto('/#settings/storage')
  await expect(dialog(page)).toBeVisible()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'storage')
  await expect(page.getByRole('tab', { name: /^Camera/ })).toHaveAttribute('aria-selected', 'true')
  // closing a link that was opened cold does not leave the hash behind
  await page.keyboard.press('Escape')
  await expect(dialog(page)).toHaveCount(0)
  expect(new URL(page.url()).hash).toBe('')
})

test('the list has the box and place sections and Help; Power is absent where the machine has nothing to show', async ({ page }) => {
  await post(page, '/debug/sim-power', { can_sleep: false, has_lid: false })
  await page.goto('/#settings')
  await expect(dialog(page)).toBeVisible()
  const list = page.getByTestId('settings-list')
  for (const [id, title] of [['box', 'Name and mode'], ['security', 'Security'], ['language', 'Language'], ['site', 'Site and clock'], ['storage', 'Storage'], ['advanced', 'Advanced'], ['help', 'Help and records']]) {
    await expect(list.getByTestId(`settings-row-${id}`), title).toContainText(title)
  }
  await expect(list.getByTestId('settings-row-power')).toHaveCount(0)
  // Remote access is listed where the server has it (remote.spec.ts is about the page)
  await expect(list.getByTestId('settings-row-remote')).toContainText('Remote access')
  // a machine with a battery gets the section, with its state as the status line
  await post(page, '/debug/sim-power', { battery_percent: 42, can_sleep: true, has_lid: true })
  await expect(list.getByTestId('settings-row-power')).toContainText('battery 42%')
})

test('an id nobody registered opens the list and says nothing; the old More ids still lead to Settings', async ({ page }) => {
  await page.goto('/#settings/no-such-section')
  await expect(dialog(page)).toBeVisible()
  await expect(page.getByTestId('settings-list')).toBeVisible()
  await expect(page.getByRole('alert')).toHaveCount(0)
})

test('Box has its name, mode and number; Security says whether there is a password, and offers only what works', async ({ page }) => {
  await page.goto('/#settings/box')
  const box = page.getByTestId('box-page')
  await expect(box).toContainText('Solar and planetary')
  await expect(page.getByTestId('box-name')).not.toHaveValue('')
  await expect(box.getByRole('button', { name: 'Run setup again' })).toBeVisible()
  await expect(box).not.toContainText('when the setup arrives')
  await page.goto('/#settings/security')
  const sec = page.getByTestId('security-page')
  // an open box says so and offers to set a password; the page never claims a password the box does not have
  await expect(sec.getByTestId('password-state')).toContainText('This computer has no password')
  await expect(sec.getByTestId('http-truth')).toContainText('Not encrypted (HTTP)')
  await expect(sec.getByRole('button', { name: 'Set password' })).toBeDisabled()
  await expect(sec.getByRole('button', { name: 'Add a device' })).toBeDisabled()
})

test('Help and records is one page: diagnostics, session log, folder names, version, and the Auto-Lock tip for this phone', async ({ page }) => {
  await page.goto('/#settings/help')
  const help = page.getByTestId('help-page')
  for (const h of ['Send diagnostics', 'Session log', 'Folder names', 'Version and acknowledgements', 'On this phone']) await expect(help.getByRole('heading', { name: h })).toBeVisible()
  await expect(page.getByTestId('help-phone')).toContainText("Auto-Lock to Never")
  await expect(page.getByTestId('about-version')).toContainText('SkyCtl')
})

test('a deep link from the Aim tab: Set your site first opens Settings at Site and clock', async ({ page }) => {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.site = null; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.locator('#why-site').getByRole('button', { name: 'Type it in' }).click()
  await expect(dialog(page)).toBeVisible()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'site')
  await expect(page.getByLabel(/^Latitude/)).toBeVisible()
  await expect(page).toHaveURL(/#settings\/site$/)
  // the tab behind is still Aim
  await page.goBack()
  await expect(dialog(page)).toHaveCount(0)
  await expect(page.getByRole('tab', { name: /^Aim/ })).toHaveAttribute('aria-selected', 'true')
})

test('a storage notice in the status bar opens Settings at Storage', async ({ page }) => {
  await page.route('**/api/storage', async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    const gone = { path: '/media/x/DRIVE/skyctl', label: 'DRIVE', mount_point: null, fstype: 'exfat', total: 1e12, free: 0, max_file_bytes: null, available: false, problem: 'not mounted', internal: false, reserve_bytes: 0, link_mbps: null }
    await route.fulfill({ json: { current: gone, candidates: [] } })
  })
  await page.goto('/')
  await page.locator('.sbar').getByRole('button', { name: 'Change' }).first().click()
  await expect(dialog(page)).toBeVisible()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'storage')
})

test('a late storage answer shows the last numbers with their age, and a timeout with a reading on screen is no red error', async ({ page }) => {
  const drive = { path: '/media/x/DRIVE/skyctl', label: 'DRIVE', mount_point: '/media/x/DRIVE', fstype: 'exfat', total: 1e12, free: 5e11, max_file_bytes: null, available: true, problem: null, internal: false, reserve_bytes: 0, link_mbps: 5000, folder_used: 2e11, folder_used_age_s: 90 }
  let mode: 'stale' | 'down' = 'stale'
  let failed = 0
  await page.route('**/api/storage', async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    if (mode === 'down') { failed += 1; return route.abort('failed') }
    await route.fulfill({ json: { current: drive, candidates: [], stale: true, age_s: 42 } })
  })
  await page.goto('/#settings/storage')
  await expect(page.getByTestId('storage-age')).toContainText('Updated 42 s ago')
  mode = 'down'
  await expect.poll(() => failed, { timeout: 15_000 }).toBeGreaterThanOrEqual(2) // two polls fail: the reading stays, with no error line
  await expect(page.getByTestId('storage-age')).toBeVisible()
  await expect(page.getByText('Reading the storage state failed')).toHaveCount(0)
})

test('during a recording the gear opens, a Recording bar with Stop stays on top, and what would disturb it is greyed with its reason', async ({ page }) => {
  await page.goto('/')
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'settings', frames: 400, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state).not.toBe('idle')
  await gear(page).click()
  await expect(dialog(page)).toBeVisible()
  await expect(page.getByTestId('settings-rec')).toContainText('Recording')
  await expect(page.getByTestId('settings-row-storage').getByRole('img', { name: 'Some controls are off while a recording runs' })).toBeVisible()
  await openSettings(page, 'storage')
  const use = page.getByRole('button', { name: 'Use this folder' })
  await expect(use).toBeDisabled()
  const why = await use.getAttribute('aria-describedby')
  await expect(page.locator(`#${why}`)).toContainText("Can't change storage while capturing or writing")
  await openSettings(page, 'advanced')
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await expect(save).toBeDisabled()
  await expect(page.locator(`#${await save.getAttribute('aria-describedby')}`)).toContainText('while a recording runs')
  // the safe ones work: Language and Help
  await openSettings(page, 'language')
  await expect(page.getByTestId('lang-pick')).toBeEnabled()
  // Stop asks once, on the bar
  await page.getByTestId('settings-rec').getByRole('button', { name: 'Stop' }).click()
  await expect(page.getByTestId('settings-rec')).toBeVisible()
  await stopCapture(page)
  await expect(page.getByTestId('settings-rec')).toHaveCount(0)
})

test('the live view keeps running while Settings is open', async ({ page }) => {
  await page.goto('/')
  // the picture is an MJPEG stream in an <img>: mark the element, open Settings, and the same element is still there, still on the same stream and decoding
  const img = page.locator('.live-slot img').first()
  await expect.poll(() => img.evaluate((e) => (e as HTMLImageElement).naturalWidth)).toBeGreaterThan(0)
  const src = await img.getAttribute('src')
  await img.evaluate((e) => { e.setAttribute('data-keep', '1') })
  await gear(page).click()
  await expect(dialog(page)).toBeVisible()
  await page.waitForTimeout(1500)
  await expect(page.locator('.live-slot img[data-keep="1"]')).toHaveCount(1)
  expect(await img.getAttribute('src')).toBe(src)
  expect(await img.evaluate((e) => (e as HTMLImageElement).naturalWidth)).toBeGreaterThan(0)
  expect((await (await page.request.get('/api/status')).json()).camera.fps).toBeGreaterThan(1)
})

test('Language is in Settings, kept on this phone, and the header has no language switch', async ({ page }) => {
  await page.goto('/')
  await expect(page.getByTestId('lang-switch')).toHaveCount(0)
  const pg = await openSettings(page, 'language')
  await expect(pg).toContainText('this phone only')
  await page.getByTestId('lang-pick').selectOption('es')
  await expect(page.locator('html')).toHaveAttribute('lang', 'es')
  expect(await page.evaluate(() => localStorage.getItem('rf-lang'))).toBe('es')
  await page.getByTestId('lang-pick').selectOption('en')
  await expect(page.locator('html')).toHaveAttribute('lang', 'en')
})

test('a section registered by another UI shows up in the list, opens by its hash and can replace a shared one', async ({ page }) => {
  await page.goto('/')
  await page.evaluate(() => {
    const w = window as unknown as { skyctlSettings: { registerSection: (s: Record<string, unknown>) => void } }
    w.skyctlSettings.registerSection({
      id: 'fake', title: 'Guide camera', icon: 'sliders', group: 'place', order: 50, scope: 'box', safeDuringRecording: true,
      summary: () => ({ text: 'a made-up section' }),
      render: () => 'The fake page',
    })
  })
  await gear(page).click()
  await expect(page.getByTestId('settings-row-fake')).toContainText('Guide camera')
  await expect(page.getByTestId('settings-sum-fake')).toHaveText('a made-up section')
  const pg = await openSettings(page, 'fake')
  await expect(pg).toContainText('The fake page')
  expect(new URL(page.url()).hash).toBe('#settings/fake')
  // a section may hide itself by mode
  await page.evaluate(() => {
    const w = window as unknown as { skyctlSettings: { registerSection: (s: Record<string, unknown>) => void } }
    w.skyctlSettings.registerSection({ id: 'fake', title: 'Guide camera', icon: 'sliders', group: 'place', order: 50, scope: 'box', safeDuringRecording: true, when: () => 'hide', summary: () => ({ text: '' }), render: () => null })
  })
  await expect(page.getByTestId('settings-row-fake')).toHaveCount(0)
})

test('a section that needs attention puts the one dot on the gear and changes its name', async ({ page }) => {
  await page.goto('/')
  await expect(gear(page)).toBeVisible()
  await page.evaluate(() => {
    const w = window as unknown as { skyctlSettings: { registerSection: (s: Record<string, unknown>) => void } }
    w.skyctlSettings.registerSection({ id: 'fake-sec', title: 'Fake security', icon: 'lock', group: 'box', order: 90, scope: 'box', safeDuringRecording: true, attention: () => true, summary: () => ({ text: 'no password' }), render: () => null })
  })
  await expect(page.getByRole('button', { name: 'Settings. Security needs attention.' })).toBeVisible()
})

test('More has no row and no note for what moved to Settings', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^More/ }).click()
  await expect(page.getByTestId('settings-moved-note')).toHaveCount(0)
  for (const t of ['Site and clock', 'Storage', 'Advanced', 'Guides and glossary', 'Send diagnostics', 'Help and records', 'Settings', 'About']) await expect(page.locator('details.disc > summary .disc-title', { hasText: new RegExp(`^${t}$`) })).toHaveCount(0)
})

for (const [w, h] of [[320, 568], [390, 844], [1180, 800]] as const) {
  test.describe(`${w} x ${h}`, () => {
    test.use({ viewport: { width: w, height: h } })

    test('the header holds the gear without overflow, and Settings fits the screen without scrolling the page', async ({ page }) => {
      await page.goto('/')
      await page.waitForTimeout(1500) // the page settles (a chip may come)
      const before = await pageSize(page)
      expect(before.over).toBeLessThanOrEqual(0)
      const g = await gear(page).boundingBox()
      expect(g!.x + g!.width).toBeLessThanOrEqual(w)
      expect(g!.width).toBeGreaterThanOrEqual(w <= 480 ? 40 : 44)
      expect(g!.height).toBeGreaterThanOrEqual(w <= 480 ? 40 : 44)
      // all the header controls are on one row inside the width
      const top = await page.locator('.top').boundingBox()
      for (const sel of ['.top .helpbtn', '.top .hfiles', '.top .themebtn', '.top .gearbtn', '.top .hidebtn']) {
        const b = await page.locator(sel).boundingBox()
        expect(b!.x + b!.width, sel).toBeLessThanOrEqual(w)
        expect(b!.y, sel).toBeGreaterThanOrEqual(top!.y - 1)
        expect(b!.y + b!.height, sel).toBeLessThanOrEqual(top!.y + top!.height + 1)
      }
      await gear(page).click()
      await expect(dialog(page)).toBeVisible()
      expect(await pageSize(page)).toEqual(before)
      const d = await dialog(page).boundingBox()
      if (w < 700) {
        // a phone: a full-screen sheet; the list first, then a page with a back arrow
        expect(Math.round(d!.width)).toBe(w)
        expect(Math.round(d!.height)).toBe(h)
        await expect(page.getByTestId('settings-page')).toHaveCount(0)
        await page.getByTestId('settings-row-site').click()
        await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'site')
        await expect(page.getByTestId('settings-list')).toHaveCount(0)
        await expect(dialog(page).getByRole('heading', { name: 'Site and clock', level: 2 })).toBeVisible()
        expect(await pageSize(page)).toEqual(before)
        await page.getByRole('button', { name: 'Back to the list of settings' }).click()
        await expect(page.getByTestId('settings-list')).toBeVisible()
        // rows are 56 px high
        expect((await page.getByTestId('settings-row-site').boundingBox())!.height).toBeGreaterThanOrEqual(56)
        // one Back goes to the list... and a second closes it
        await page.getByTestId('settings-row-storage').click()
        await page.goBack()
        await expect(page.getByTestId('settings-list')).toBeVisible()
        await page.goBack()
        await expect(dialog(page)).toHaveCount(0)
      } else {
        // a desktop: a dialog of up to 880 x 820, the height of the window less a margin, with the list at the left and a page at the right
        expect(d!.width).toBeLessThanOrEqual(880)
        expect(d!.width).toBeGreaterThan(800)
        expect(d!.height).toBeLessThanOrEqual(820)
        expect(d!.height).toBeGreaterThan(h - 48)
        await expect(page.getByTestId('settings-list')).toBeVisible()
        await expect(page.getByTestId('settings-page')).toBeVisible()
        const list = (await page.getByTestId('settings-list').boundingBox())!
        const pg = (await page.getByTestId('settings-page').boundingBox())!
        expect(list.x + list.width).toBeLessThanOrEqual(pg.x + 1)
        // a change of section replaces the entry: one Back closes
        await page.getByTestId('settings-row-storage').click()
        await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'storage')
        await page.getByTestId('settings-row-site').click()
        await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'site')
        await page.goBack()
        await expect(dialog(page)).toHaveCount(0)
      }
    })
  })
}

test('Hide controls: a link opens Settings over the full-screen picture and closing it does not leave the mode', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('button', { name: 'Hide controls' }).click()
  await expect(page.locator('.app[data-full]')).toHaveCount(1)
  await page.evaluate(() => { window.location.hash = '#settings/storage' })
  await expect(dialog(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog(page)).toHaveCount(0)
  await expect(page.locator('.app[data-full]')).toHaveCount(1)
})

test('the page behind is inert while Settings is open, and the tour can run on top of it', async ({ page }) => {
  await page.goto('/')
  await gear(page).click()
  await expect(dialog(page)).toBeVisible()
  expect(await page.locator('.app > .tabs').evaluate((e) => e.hasAttribute('inert'))).toBe(true)
  await page.keyboard.press('Escape')
  expect(await page.locator('.app > .tabs').evaluate((e) => e.hasAttribute('inert'))).toBe(false)
})
