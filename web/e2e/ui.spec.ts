import { expect, Page, test } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import path from 'node:path'
import { openSettings, resetSimulators, stopCapture, tool } from './reset'

const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })

/** Opens the newest day folder in the file manager (the top shows the days, stacks and logs) and the folder of a target inside it. */
async function openDay(fm: import('@playwright/test').Locator, target = 'sun_ha') {
  await fm.locator('.fm-row[data-type="day"]').first().locator('.fm-open').click()
  await expect(fm.locator('.fm-crumbs')).toContainText('›')
  // recordings are in a folder per target, camera and optical setup inside the day (ADR 0024): the one the last recording went to
  const last = ((await (await fm.page().request.get('/api/status')).json()).capture.last_file as string | null) ?? ''
  const folder = last.split('/')[1] || target
  await fm.locator('.fm-row[data-type="folder"]', { hasText: folder }).first().locator('.fm-open').click()
}


/** Opens a section of the More tab, leaving it open if it already is (the open section is remembered). */
async function openMoreItem(page: Page, title: string) {
  const d = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: new RegExp(`^${title}$`) }) })
  if (!(await d.evaluate((e) => (e as HTMLDetailsElement).open))) await d.locator('summary').click()
}

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

/** The Record tab lists one row per decision; a row opens a sheet with only its fields, Done closes it. */
const openRow = (page: Page, title: string) => page.locator('.rec-row', { hasText: title }).click()
const doneSheet = (page: Page) => page.getByRole('dialog').getByRole('button', { name: 'Done' }).click()

test('every tab renders without horizontal overflow or console errors', async ({ page }) => {
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  page.on('console', (m) => { if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errors.push(m.text()) })
  page.on('response', (r) => { if (r.status() >= 400) errors.push(`${r.status()} ${r.url()}`) })
  await page.goto('/')
  for (const t of ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) {
    await page.getByRole('tab', { name: new RegExp('^' + t) }).click()
    const over = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)
    expect(over, `${t} overflows horizontally`).toBe(false)
  }
  expect(errors.join('\n')).toBe('')
})

test('Go to Sun: needs a site, asks for confirmation, ends with solar tracking on', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByTestId('goto-open').click()
  const hasSite = !!(await (await page.request.get('/api/status')).json()).site
  if (!hasSite) await expect(page.getByRole('button', { name: 'Go to Sun' })).toBeDisabled() // no site yet
  // a site where it is local solar noon right now keeps the Sun high at any hour of the test
  const lon = (((12 - (new Date().getUTCHours() + new Date().getUTCMinutes() / 60)) * 15 + 180) % 360) - 180
  expect((await put(page, '/site', { latitude: 0, longitude: lon })).ok()).toBe(true)
  await expect(page.getByRole('button', { name: 'Go to Sun' })).toBeEnabled()
  await page.getByRole('button', { name: 'Go to Sun' }).click()
  const dialog = page.getByRole('alertdialog', { name: 'Go to the Sun' })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: 'Go to Sun' }).click()
  await expect(page.getByText(/Going to the Sun/).first()).toBeVisible()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).mount.tracking, { timeout: 15_000 }).toBe(true)
})

test('Go to the Moon and planets: one target selector, a greyed-out button below the horizon, tracking at the right rate', async ({ page }) => {
  await put(page, '/site', { latitude: 40, longitude: -105 })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByTestId('goto-launch-btn').click()
  const status = async () => (await page.request.get('/api/status')).json()
  await expect.poll(async () => (await status()).sky_targets?.length ?? 0).toBe(8)
  const targets: { id: string; name: string; altitude_deg: number }[] = (await status()).sky_targets
  expect(targets.map((t) => t.id)).toEqual(['moon', 'mercury', 'venus', 'mars', 'jupiter', 'saturn', 'uranus', 'neptune'])
  const select = page.getByLabel('Go to target')
  await expect(select.locator('option')).toHaveCount(9)
  for (const t of targets) {
    await select.selectOption(t.id)
    const goBtn = page.getByRole('button', { name: `Go to ${t.name}` })
    // below the horizon: the button is greyed out and the page says why
    if (t.altitude_deg < -1) {
      await expect(goBtn).toBeDisabled()
      await expect(page.getByText(/below the horizon: Go to is off/)).toBeVisible()
      continue
    }
    await expect(goBtn).toBeEnabled()
    await goBtn.click()
    const dialog = page.getByRole('alertdialog', { name: `Go to ${t.name}` })
    await expect(dialog).toBeVisible()
    await expect(dialog.getByRole('button', { name: `Go to ${t.name}` })).toBeVisible()
    await dialog.getByRole('button', { name: 'Cancel' }).click()
  }
  // the API: unknown targets are refused, below the horizon needs the explicit flag, and the mount tracks at the target's rate
  expect((await post(page, '/mount/goto', { target: 'pluto', confirm: true })).status()).toBe(400)
  expect((await post(page, '/mount/goto', { target: 'moon' })).status()).toBe(400) // no confirmation
  const down = targets.find((t) => t.altitude_deg < -1)
  if (down) {
    const r = await post(page, '/mount/goto', { target: down.id, confirm: true })
    expect(await r.text()).toContain('below the horizon')
  }
  // one the server would accept: a planet close to the Sun is refused while the Sun is up, which depends on the date and the hour
  let up: (typeof targets)[number] | undefined
  for (const t of [...targets].sort((a, b) => Number(b.altitude_deg > 5) - Number(a.altitude_deg > 5))) {
    const v = await (await post(page, '/mount/goto', { target: t.id, confirm: true, allow_below_horizon: true, check_only: true })).json()
    if (v.would === 'go') { up = t; break }
  }
  expect(up, 'no target that a Go to would accept').toBeTruthy()
  const r = await post(page, '/mount/goto', { target: up!.id, confirm: true, allow_below_horizon: true })
  expect(r.ok()).toBe(true)
  await expect.poll(async () => (await status()).mount.tracking, { timeout: 20_000 }).toBe(true)
  expect((await status()).mount.rate).toBe(up!.id === 'moon' ? 'lunar' : 'sidereal')
  // the card closes by itself a few seconds after a Go to ends: the launcher opens it again
  await expect.poll(async () => (await status()).goto, { timeout: 20_000 }).toBeNull()
  await expect(page.getByTestId('goto-card')).toBeHidden({ timeout: 15_000 })
  await page.getByTestId('goto-launch-btn').click()
  await select.selectOption('sun')
})

test('record a short sequence, check it, delete it', async ({ page }) => {
  await page.goto('/')
  // the first frame can still be on its way after the camera was (re)opened
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'e2e', frames: 10, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 15_000 }).toBe('idle')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await expect(fm).toBeVisible()
  await openDay(fm)
  const row = fm.locator('.fm-row', { hasText: 'e2e' })
  await expect(row).toHaveCount(1) // the .json notes file is not a row of its own
  await expect(fm.getByRole('button', { name: 'Export with calibration' })).toBeVisible({ timeout: 10_000 }) // the folder has a catalog.json
  await row.getByRole('button', { name: 'Check' }).click()
  await expect(row).toContainText('10/10 frames')
  // (whether the frame is flagged dark depends on the simulated sky at the time of day: not asserted here)
  await expect(row).toContainText(/brightness \d+%/)
  await row.getByRole('checkbox').check()
  await fm.getByRole('button', { name: /Delete 1 item/ }).click()
  await fm.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
  await expect(fm.locator('.fm-row', { hasText: 'e2e' })).toHaveCount(0)
  await page.keyboard.press('Escape')
  await expect(fm).toHaveCount(0)
})

test('flats and darks are one row in the Camera tab that opens the Darks and flats sheet, whose Library level holds the camera library', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await expect(page.getByText('Flats', { exact: true })).toHaveCount(0)
  await expect(page.getByText('Darks', { exact: true })).toHaveCount(0)
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const row = page.locator('[data-tour="flats-darks"]')
  await expect(row).toContainText('Flats and darks')
  await row.getByRole('button', { name: 'Manage' }).click()
  await expect(page.getByRole('dialog', { name: 'Darks and flats' })).toBeVisible()
  await page.getByRole('button', { name: 'Library (all masters)' }).click()
  const dlg = page.getByRole('dialog', { name: 'Flats and darks' })
  await expect(dlg.getByText('Automatic: newest flat that fits')).toBeVisible()
  await expect(dlg.getByRole('button', { name: /Start flats/ })).toBeVisible()
  await dlg.getByRole('radio', { name: 'Darks' }).click()
  await expect(dlg.getByText('Automatic: best match')).toBeVisible()
  await expect(dlg.getByRole('button', { name: /Capture darks/ })).toBeVisible()
  // a dark taken now is listed with a match tag and is the automatic pick
  await post(page, '/capture/darks', { frames: 3 })
  // the sheet stays open while darks are taken: wait for the run to end
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).darks.available, { timeout: 60_000 }).toBe(true)
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 60_000 }).toBe('idle')
  await expect(async () => {
    if ((await dlg.count()) === 0) {
      await row.getByRole('button', { name: 'Manage' }).click()
      await page.getByRole('button', { name: 'Library (all masters)' }).click()
    }
    await dlg.getByRole('radio', { name: 'Darks' }).click({ timeout: 2000 })
  }).toPass({ timeout: 20_000 })
  await expect(dlg.getByText('Matches').first()).toBeVisible({ timeout: 15_000 })
  await expect(dlg.getByText('Automatic pick')).toBeVisible()
  const lib = await (await page.request.get('/api/calibration')).json()
  expect(lib.dark.match).toBe('exact')
  expect(lib.files.some((f: { kind: string; chosen: boolean }) => f.kind === 'dark' && f.chosen)).toBe(true)
  // only the stacked master is kept (ADR 0033): the sheet says how many frames it is the average of, and the frames are gone
  const mine = lib.files.find((f: { kind: string; chosen: boolean }) => f.kind === 'dark' && f.chosen)
  expect(mine.master).toMatch(/_master\.fits$/)
  expect(mine.frames_kept).toBe(false)
  await expect(dlg.getByText(/master of 3 frames/).first()).toBeVisible()
  await expect(dlg.getByRole('switch', { name: 'Keep the individual frames of new flats and darks' })).not.toBeChecked()
  await page.keyboard.press('Escape')
  await expect(dlg).toHaveCount(0)
  await put(page, '/darks/applied', { enabled: false })
})

test('Prominence view toggles from the live view tools', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click() // the picture tools sit on the picture of the Camera tab
  await expect.poll(async () => !!(await (await page.request.get('/api/status')).json()).sun, { timeout: 10_000 }).toBe(true).catch(() => {})
  const btn = page.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Prominence' })
  await tool(page, btn)
  if ((await btn.getAttribute('aria-disabled')) === 'true') test.skip(true, 'the simulator scene has no Sun in view')
  await expect(btn).toHaveAttribute('aria-pressed', 'false') // the tap toggles what the screen shows: it must show "off" first
  await btn.click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).coronagraph.enabled).toBe(true)
  await tool(page, btn) // on a phone the Tools menu closed after the tap
  await expect(btn).toHaveAttribute('aria-pressed', 'true') // the UI follows the server
  await btn.click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).coronagraph.enabled).toBe(false)
})

test('frame size (ROI) changes the picture size and restores', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await page.getByText('Frame size').first().click()
  await page.getByRole('radio', { name: '50 %' }).click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).camera.width, { timeout: 10_000 }).toBeLessThan(1280)
  await page.getByRole('radio', { name: 'Full' }).click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).camera.width, { timeout: 10_000 }).toBe(1280)
})

test('Record offers sequence, prominence and HDR lanes in one form', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await openRow(page, 'What to record')
  await page.getByRole('radio', { name: 'HDR lanes' }).check()
  await page.getByRole('button', { name: 'Diamond ring' }).click()
  await expect(page.getByLabel('Lane 3 name')).toHaveValue('e3')
  await page.getByRole('radio', { name: '+ Prominence' }).check()
  await expect(page.getByText('Save the disc position with every prominence frame')).toBeVisible()
  await page.getByRole('radio', { name: 'Sequence' }).check()
  await doneSheet(page)
  await expect(page.locator('.quick-rec')).toBeVisible()
})

test('HDR lanes record into one folder per lane', async ({ page }) => {
  await page.goto('/')
  await expect.poll(async () => (await post(page, '/capture/lanes', { lanes: [{ name: 'x1', exposure_us: 200, frames: 3 }, { name: 'x2', exposure_us: 400, frames: 3 }], cycles: 1 })).text(), { timeout: 10_000 }).toContain('lanes')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 20_000 }).toBe('idle')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await openDay(fm)
  await expect(fm).toContainText('hdr_')
  await expect(fm.locator('.fm-row[data-type="hdr"]').first()).toContainText('HDR lanes')
})

test('the prominence recording with the coronagraph masks the disc in its lane only', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await openRow(page, 'What to record')
  await page.getByRole('radio', { name: '+ Prominence' }).check()
  await page.getByRole('switch', { name: /Save the disc position/ }).check()
  await doneSheet(page)
  await openRow(page, 'How much and how often')
  await page.getByLabel('Frames per lane').fill('3')
  await page.getByLabel('Number of cycles').fill('1')
  await doneSheet(page)
  await page.locator('.quick-rec').click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 20_000 }).toBe('idle')
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await openDay(fm)
  await expect(fm.locator('.fm-row[data-type="prominence"]').first()).toContainText('Prominence video')
  await fm.locator('.fm-row[data-type="prominence"]').first().locator('.fm-open').click()
  await expect(fm.locator('.fm-row[data-type="lane"]')).toHaveCount(2)
})

test('focus assist scores the image, falls when defocused and keeps a best marker', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Focus/ }).click()
  await page.getByRole('switch', { name: 'Show the score' }).check()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).focus.history.length, { timeout: 15_000 }).toBeGreaterThan(1)
  const sharp = (await (await page.request.get('/api/status')).json()).focus.lucky
  await page.request.put('/api/camera/control', { data: { id: 'sim_defocus', value: 12 } })
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).focus.lucky, { timeout: 15_000 }).toBeLessThan(sharp * 0.8)
  await expect(page.locator('.focus-score').getByText(/best \d/)).toBeVisible()
  await expect(page.getByRole('img', { name: /Focus score history/ })).toBeVisible()
  await page.request.put('/api/camera/control', { data: { id: 'sim_defocus', value: 0 } })
  await page.getByRole('switch', { name: 'Show the score' }).uncheck()
})

test('focus assist on a planet scores the planet and falls when it is defocused', async ({ page }) => {
  await put(page, '/profile', { id: 'planet' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 3 })
  await put(page, '/camera/control', { id: 'sim_defocus', value: 0 })
  await put(page, '/focus', { enabled: true, reset: true })
  const lucky = async () => (await (await page.request.get('/api/status')).json()).focus.lucky as number | null
  await expect.poll(lucky, { timeout: 20_000 }).not.toBeNull()
  const sharp = (await lucky())!
  expect(sharp).toBeGreaterThan(0)
  await put(page, '/camera/control', { id: 'sim_defocus', value: 8 })
  await expect.poll(lucky, { timeout: 20_000 }).toBeLessThan(sharp * 0.85)
  await put(page, '/camera/control', { id: 'sim_defocus', value: 0 })
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/focus', { enabled: false })
})

test('a dark names what differs from the camera, and each camera keeps its own dark', async ({ page }) => {
  const st = async () => (await page.request.get('/api/status')).json()
  const control = async (id: string) => ((await st()).camera.controls as { id: string; value: number }[]).find((c) => c.id === id)!.value
  await post(page, '/capture/darks', { frames: 5 })
  await expect.poll(async () => (await st()).darks.available, { timeout: 60_000 }).toBe(true)
  await expect.poll(async () => (await st()).capture.state, { timeout: 60_000 }).toBe('idle')
  expect((await st()).darks.differs).toEqual([])
  const offset = await control('offset')
  await put(page, '/camera/control', { id: 'offset', value: offset + 20 })
  await expect.poll(async () => (await st()).darks.differs, { timeout: 10_000 }).toContain('offset')
  await put(page, '/camera/control', { id: 'offset', value: offset })
  await expect.poll(async () => (await st()).darks.differs, { timeout: 10_000 }).toEqual([])
  // another camera has no dark of its own, and the first one gets its dark back
  await post(page, '/camera/close')
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
  await expect.poll(async () => (await st()).camera?.name ?? null, { timeout: 10_000 }).not.toBeNull()
  expect((await st()).darks.available).toBe(false)
  await post(page, '/camera/close')
  await post(page, '/camera/open', { driver: 'simulator', id: 'sim0' })
  await expect.poll(async () => (await st()).darks.available, { timeout: 10_000 }).toBe(true)
  await put(page, '/darks/applied', { enabled: false }) // leave the live view as the other tests expect it
})

test('recordings go to a folder named for target, camera and setup with a catalog, and darks to the camera library', async ({ page }) => {
  const st = async () => (await page.request.get('/api/status')).json()
  await post(page, '/capture/sequence', { name: 'layout', frames: 5, format: 'ser' })
  await expect.poll(async () => (await st()).capture.last_file, { timeout: 30_000 }).toMatch(/^\d{4}-\d\d-\d\d\/sun_ha_[A-Za-z0-9-]+\/seq_\d{6}_layout\.ser$/)
  const file: string = (await st()).capture.last_file
  const folder = file.slice(0, file.lastIndexOf('/'))
  // the catalog names the recording
  await expect.poll(async () => (await page.request.get(`/files/${folder}/catalog.json`)).ok(), { timeout: 20_000 }).toBe(true)
  let cat = await (await page.request.get(`/files/${folder}/catalog.json`)).json()
  expect(cat.version).toBe(1)
  expect(cat.recordings.map((r: { file: string }) => r.file)).toContain(file.slice(file.lastIndexOf('/') + 1))
  // a dark goes to the camera's library, and refreshing the catalog finds it
  await post(page, '/capture/darks', { frames: 3 })
  await expect.poll(async () => (await st()).darks.name, { timeout: 60_000 }).toMatch(/^calibration\/[A-Za-z0-9-]+\/darks\/dark_g\d+_o\d+_.*_\d{8}_\d{6}_master\.png$/)
  await expect.poll(async () => (await st()).capture.state, { timeout: 60_000 }).toBe('idle')
  const r = await (await post(page, '/catalog/refresh', { path: folder })).json()
  expect(r.folders).toBeGreaterThan(0)
  cat = await (await page.request.get(`/files/${folder}/catalog.json`)).json()
  const mine = cat.recordings.find((x: { file: string }) => x.file === file.slice(file.lastIndexOf('/') + 1))
  expect(mine.dark.match).toBe('exact')
  expect(mine.dark.file).toMatch(/^\.\.\/\.\.\/calibration\/.*_master\.fits$/) // the library keeps the master, not the frames (ADR 0033)
  // exporting copies the dark into the folder and points the catalog at the copy
  const ex = await (await post(page, '/catalog/export', { path: folder })).json()
  expect(ex.copied).toBeGreaterThanOrEqual(0)
  cat = await (await page.request.get(`/files/${folder}/catalog.json`)).json()
  expect(cat.exported).toBe(true)
  const dark = cat.recordings.find((x: { file: string }) => x.file === file.slice(file.lastIndexOf('/') + 1)).dark.file as string
  expect(dark).toMatch(/^calibration\/dark_.*_master\.fits$/)
  expect((await page.request.get(`/files/${folder}/${dark}`)).ok()).toBe(true)
  await put(page, '/darks/applied', { enabled: false })
})

test('a day with several targets gets filter chips that narrow its folders', async ({ page }) => {
  const idle = () => expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 20_000 }).toBe('idle')
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'chipa', frames: 4, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
  await idle()
  await put(page, '/profile', { id: 'moon' })
  try {
    await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'chipb', frames: 4, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
    await idle()
  } finally { await put(page, '/profile', { id: 'sun_ha' }) }
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await fm.locator('.fm-row[data-type="day"]').first().locator('.fm-open').click()
  const group = fm.getByRole('group', { name: 'Filter by target' })
  await expect(group).toBeVisible()
  await group.getByRole('button', { name: 'moon', exact: true }).click()
  await expect(fm.locator('.fm-row[data-type="folder"]', { hasText: 'moon_' }).first()).toBeVisible()
  await expect(fm.locator('.fm-row[data-type="folder"]', { hasText: 'sun_ha_' })).toHaveCount(0)
  await group.getByRole('button', { name: 'moon', exact: true }).click() // again: back to all
  await expect(fm.locator('.fm-row[data-type="folder"]', { hasText: 'sun_ha_' }).first()).toBeVisible()
})

test('the tags in folder names are listed, can be renamed, and a bad one is refused', async ({ page }) => {
  const tags = async () => (await (await page.request.get('/api/tags')).json()) as { camera: { full: string; tag: string }[]; setup: { full: string; tag: string }[] }
  // the OPEN camera's entry: the book also holds every camera an earlier spec opened (the colour one sorts first)
  const open = ((await (await page.request.get('/api/status')).json()).camera?.name ?? '') as string
  const cam = (await tags()).camera.find(c => c.full === open) ?? (await tags()).camera[0]
  expect(cam.tag).toMatch(/^[A-Za-z0-9-]+$/)
  expect((await put(page, '/tags', { scope: 'camera', full: cam.full, tag: 'has space' })).status()).toBe(400)
  expect((await put(page, '/tags', { scope: 'camera', full: cam.full, tag: '' })).status()).toBe(400)
  expect((await put(page, '/tags', { scope: 'camera', full: 'no such camera', tag: 'x' })).status()).toBe(400)
  try {
    expect((await put(page, '/tags', { scope: 'camera', full: cam.full, tag: 'camx' })).ok()).toBe(true)
    await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'tagtest', frames: 4, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.last_file as string | null ?? '', { timeout: 20_000 }).toMatch(/sun_ha_camx(_[^/]+)?\/seq_\d{6}_tagtest\.ser$/)
    // the editor in Settings, Help and records shows it
    await page.goto('/')
    await openSettings(page, 'help')
    await expect(page.getByLabel(cam.full)).toHaveValue('camx')
  } finally {
    await put(page, '/tags', { scope: 'camera', full: cam.full, tag: cam.tag })
  }
})

test('Where it points (Aim) says where the mount points and how long until the meridian; the Mount position widget is gone', async ({ page }) => {
  await put(page, '/site', { latitude: 29.4, longitude: -96.5 })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  const row = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Where it points' }) })
  await expect(row.locator('.disc-sum')).toContainText(/RA \d+h \d\dm · Dec [+−]\d+° \d\d′/, { timeout: 15_000 })
  await row.locator('summary').click()
  await expect(row).toContainText(/RA\s*\d\dh \d\dm \d\ds/)
  await expect(row).toContainText(/Dec\s*[+−]\d+° \d\d′/)
  await expect(row).toContainText(/Alt \/ Az\s*-?\d+°\s*\/\s*\d+°/)
  await expect(row).toContainText(/Meridian in|Past the meridian/)
  await expect(page.getByRole('button', { name: /^Mount position overlay/ })).toHaveCount(0)
})

test('quick Rec and Snap are on the Camera tab and use the saved recipe', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('radio', { name: 'Sequence' }).count()
  const quick = page.getByRole('group', { name: 'Quick capture' })
  await expect(quick).toBeVisible()
  await quick.getByRole('button', { name: 'Snap' }).click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.last_file, { timeout: 10_000 }).toBeTruthy()
  await page.request.post('/api/capture/stop')
})

/** A longitude in [-180, 180): the meridian arithmetic below runs past the date line at some times of day. */
const wrapLon = (l: number) => ((((l + 180) % 360) + 360) % 360) - 180

test('automatic meridian flip: needs a site, switches on with its timing, and off again', async ({ page }) => {
  // a site where the Sun crosses the meridian in about three hours, whatever the time of day: the automatic flip acts from 35 minutes before
  // the meridian to 90 minutes after it, and this test only switches it on and off again
  await put(page, '/site', { latitude: 40, longitude: 0 })
  const m0 = ((await (await page.request.get('/api/status')).json()) as { sky_sun: { minutes_to_meridian: number } }).sky_sun.minutes_to_meridian
  await put(page, '/site', { latitude: 40, longitude: wrapLon((m0 - 180) / 4) })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByText(/Meridian flip/i).first().click()
  await page.getByText('Automatic flip and turning').click()
  const sw = page.getByRole('switch', { name: 'Flip automatically' })
  await expect(sw).toBeVisible()
  await sw.click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).auto_flip?.enabled).toBe(true)
  await expect(page.getByLabel('Record before the meridian')).toBeVisible()
  await sw.click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).auto_flip?.enabled).toBe(false)
})

test('a message in the status bar does not move the controls', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click() // the Record tab adds drive notes of its own
  await expect.poll(async () => !!(await (await page.request.get('/api/status')).json()).sun, { timeout: 10_000 }).toBe(true).catch(() => {})
  await post(page, '/mount/tracking', { enabled: true })
  await post(page, '/tracking/start', { mode: 'limb' })
  await page.waitForTimeout(1000)
  const box = async () => JSON.stringify(await page.locator('.panel').boundingBox()) + JSON.stringify(await page.locator('.live').boundingBox())
  const bar = page.locator('.sbar')
  await expect(bar).toContainText('Ready')
  const before = await box()
  const h0 = (await bar.boundingBox())!.height
  await put(page, '/camera/control', { id: 'sim_zoom', value: 8 }) // the limb leaves the frame: the target is lost
  await expect(bar).toContainText(/lost/i, { timeout: 10_000 })
  expect(await box()).toBe(before)
  expect((await bar.boundingBox())!.height).toBe(h0)
  await put(page, '/camera/control', { id: 'sim_zoom', value: 0.9 })
  await post(page, '/tracking/stop')
})

test('mask size and focus score are overlay widgets that start apart', async ({ page }) => {
  await expect.poll(async () => !!(await (await page.request.get('/api/status')).json()).sun, { timeout: 10_000 }).toBe(true).catch(() => {})
  const hasSun = !!(await (await page.request.get('/api/status')).json()).sun
  test.skip(!hasSun, 'the simulator scene has no Sun in view')
  await expect.poll(async () => (await put(page, '/coronagraph', { enabled: true, scale: 1.03 })).ok(), { timeout: 10_000 }).toBe(true)
  await expect.poll(async () => (await put(page, '/focus', { enabled: true })).ok(), { timeout: 10_000 }).toBe(true)
  await page.goto('/')
  const mask = page.getByRole('button', { name: /Prominence mask size overlay/ })
  await expect(mask).toBeVisible()
  await expect(page.getByRole('button', { name: /Focus score overlay/ })).toBeVisible()
  const boxes = await page.locator('.hud-w').evaluateAll((els) => els.map((e) => { const r = e.getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom, e.getAttribute('aria-label') ?? ''] as [number, number, number, number, string] }))
  for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) {
    const [a, b] = [boxes[i], boxes[j]]
    expect(a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3], `widgets overlap: ${JSON.stringify(a)} and ${JSON.stringify(b)}`).toBe(false)
  }
  // the slider inside changes the mask without moving the widget
  const before = await mask.boundingBox()
  await mask.getByRole('slider').fill('1.1')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).coronagraph.scale).toBeCloseTo(1.1, 2)
  expect(await mask.boundingBox()).toEqual(before)
  await put(page, '/coronagraph', { enabled: false, scale: 1.03 })
  await put(page, '/focus', { enabled: false })
})

test('a recording can be paused and resumed, and ended', async ({ page }) => {
  await page.goto('/')
  const status = async () => (await (await page.request.get('/api/status')).json()).capture
  await expect.poll(async () => (await post(page, '/capture/lanes', { name: 'pz', cycles: 50, cycle_interval_s: 2, format: 'ser', lanes: [{ name: 'a', exposure_us: 1000, frames: 3 }, { name: 'b', exposure_us: 3000, frames: 3 }] })).ok(), { timeout: 10_000 }).toBe(true)
  await expect.poll(async () => (await status()).state).toBe('bursts')
  await page.getByRole('button', { name: 'Pause', exact: true }).click()
  await expect.poll(async () => { const c = await status(); return c.state === 'idle' && c.paused }, { timeout: 15_000 }).toBe(true)
  await expect(page.locator('.recbar').getByText(/^Paused/)).toBeVisible()
  await page.getByRole('button', { name: 'Resume' }).click()
  await expect.poll(async () => (await status()).state, { timeout: 15_000 }).toBe('bursts')
  expect((await status()).paused).toBe(false)
  await page.getByRole('button', { name: 'Pause', exact: true }).click()
  await expect.poll(async () => (await status()).paused, { timeout: 15_000 }).toBe(true)
  await page.getByRole('button', { name: 'End recording' }).click() // one click: ending a paused recording loses nothing, so there is no second prompt
  await expect(page.getByRole('alertdialog')).toHaveCount(0)
  await expect.poll(async () => (await status()).paused, { timeout: 10_000 }).toBe(false)
})

test('the Record tab is setup only: Pause, Resume and Stop are on the bar, which is there on every tab, and the form is locked while recording', async ({ page }) => {
  await page.goto('/')
  const status = async () => (await (await page.request.get('/api/status')).json()).capture
  await expect.poll(async () => (await post(page, '/capture/lanes', { name: 'pz2', cycles: 50, cycle_interval_s: 2, format: 'ser', lanes: [{ name: 'a', exposure_us: 1000, frames: 3 }, { name: 'b', exposure_us: 3000, frames: 3 }] })).ok(), { timeout: 10_000 }).toBe(true)
  await page.getByRole('tab', { name: /^Record/ }).click()
  const bar = page.locator('.recbar')
  await expect(bar).toBeVisible()
  const panel = page.getByRole('tabpanel')
  await expect(panel.getByRole('button', { name: /^(Pause|Resume|Stop)/ })).toHaveCount(0)
  await expect(panel.locator('.progress, .saved-line, .lastfile')).toHaveCount(0)
  await expect(panel.getByText('Locked while recording')).toBeVisible()
  await expect(panel.locator('fieldset.locked[disabled]')).toHaveCount(1)
  await expect(panel.getByTestId('this-recording')).toContainText('This recording')
  await expect(panel.getByTestId('this-recording').locator('[data-cell]')).toHaveCount(6)
  await expect(panel.getByText('Plan for the next recording')).toBeVisible()
  await bar.getByRole('button', { name: 'Pause', exact: true }).click()
  await expect(bar.getByRole('button', { name: 'Resume' })).toBeVisible({ timeout: 15_000 })
  await expect(page.locator('.recbar').getByText(/^Paused/)).toBeVisible()
  await bar.getByRole('button', { name: 'Resume' }).click()
  await expect.poll(async () => (await status()).state, { timeout: 15_000 }).toBe('bursts')
  // Stop asks first, on the bar; Keep recording is the default and nothing stops
  await page.getByRole('button', { name: 'Stop', exact: true }).click()
  const ask = page.getByRole('alertdialog', { name: 'Stop recording?' })
  await expect(ask).toBeVisible()
  await expect(ask.getByRole('button', { name: 'Keep recording' })).toBeFocused()
  await ask.getByRole('button', { name: 'Keep recording' }).click()
  await expect(ask).toHaveCount(0)
  expect((await status()).state).not.toBe('idle')
  // it also goes back to running by itself after 8 s, never as a Stop
  await page.getByRole('button', { name: 'Stop', exact: true }).click()
  await expect(ask).toBeVisible()
  await expect(ask).toHaveCount(0, { timeout: 12_000 })
  expect((await status()).state).not.toBe('idle')
  await page.getByRole('button', { name: 'Stop', exact: true }).click()
  await ask.getByRole('button', { name: 'Stop', exact: true }).click()
  await expect.poll(async () => (await status()).state, { timeout: 15_000 }).toBe('idle')
  await expect(panel.getByText('Locked while recording')).toHaveCount(0)
})

test('while a stop is carried out the bar says what it waits for, and goes back to Start when it is done', async ({ page }) => {
  const stopping: { v: null | { writing_frames: number | null; stacks_pending: number; since_s: number } } = { v: { writing_frames: 38, stacks_pending: 0, since_s: 1 } }
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.capture.stopping = stopping.v; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  const bar = page.locator('.recbar')
  await expect(bar).toContainText('Stopping: writing 38 frames')
  await expect(page.locator('.quick-rec')).toHaveCount(0)
  stopping.v = { writing_frames: null, stacks_pending: 2, since_s: 5 }
  await expect(bar).toContainText('Stopping: stacking 2 bursts')
  stopping.v = null
  await expect(bar).toHaveCount(0)
  await expect(page.locator('.quick-rec')).toBeVisible()
})

test('the Record tab estimates when a repeating recording ends', async ({ page }) => {
  await page.goto('/')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).camera?.fps ?? 0, { timeout: 10_000 }).toBeGreaterThan(1)
  await page.getByRole('tab', { name: /^Record/ }).click()
  await openRow(page, 'What to record')
  await page.getByRole('radio', { name: 'Sequence' }).check()
  await doneSheet(page)
  await openRow(page, 'How much and how often')
  await page.getByLabel('Frames', { exact: true }).fill('20')
  await page.getByLabel(/Repeat every/).fill('30')
  await page.getByLabel(/Number of repeats/).fill('') // an earlier test may have left a number in the saved settings
  await expect(page.getByText(/until you stop it/)).toBeVisible() // no number of repeats: runs until stopped
  await page.getByLabel(/Number of repeats/).fill('4')
  await expect(page.getByText(/Ends about \d\d?:\d\d/).first()).toBeVisible()
  await doneSheet(page)
  await expect(page.locator('.rec-summary')).toContainText('Start will record: 20 frames, every 30 s, 4 times')
  await openRow(page, 'How much and how often')
  await page.getByLabel(/Number of repeats/).fill('')
  await page.getByLabel(/Repeat every/).fill('')
  await doneSheet(page)
})

test('the mount goes home when a recording finishes, only if asked', async ({ page }) => {
  await page.goto('/')
  await post(page, '/mount/tracking', { enabled: true })
  await page.getByRole('tab', { name: /^Record/ }).click()
  await openRow(page, 'What to record')
  await page.getByRole('radio', { name: 'Sequence' }).check()
  await doneSheet(page)
  await openRow(page, 'How much and how often')
  await page.getByLabel('Frames', { exact: true }).fill('3')
  await page.getByLabel(/Repeat every/).fill('')
  await doneSheet(page)
  // the switch sits with the other things that happen when a recording finishes, on the tab itself (not inside Advanced)
  const sw = page.getByRole('switch', { name: 'Send the mount home' })
  await expect(sw).toBeEnabled()
  const mount = async () => (await (await page.request.get('/api/status')).json()).mount
  // off: nothing moves
  await page.locator('.quick-rec').click()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 15_000 }).toBe('idle')
  await page.waitForTimeout(1500)
  expect((await mount()).at_home).toBe(false)
  // on: the mount is sent home after the recording ends by itself
  await sw.check()
  await page.locator('.quick-rec').click()
  await expect.poll(async () => (await mount()).at_home, { timeout: 20_000 }).toBe(true)
  await sw.uncheck()
  await post(page, '/mount/tracking', { enabled: true })
})

test('Stacking: the stacker, its settings, and the stacks it made are looked at in Files', async ({ page }) => {
  // record a short burst on the simulator and stack it the way the stacker service would (the recorder's folder, a stacks/ subfolder)
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'stackme', frames: 12, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 20_000 }).toBe('idle')
  await page.waitForTimeout(1500)
  execFileSync(path.resolve('../target/release/skyctl-stack'), ['session', path.resolve('.e2e-data/data'), '--threads', '2'])

  await page.goto('/')
  await page.getByRole('tab', { name: /^More/ }).click()
  const section = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Stacking' }) })
  await section.locator('summary').click()
  // not running here (no service): says it restarts by itself, no shell command
  await expect(section.getByText(/starts it again by itself/)).toBeVisible()
  // calibration is read-only here: the library decides, the old pickers are a collapsed fallback
  await expect(section.getByText('off · the library decides')).toBeVisible()
  await expect(section.getByRole('combobox', { name: 'Flat' })).toBeHidden()
  // the panel does not list the stacks: it counts them and opens Files in the stacks folder, where they are shown and downloaded
  await expect(section.locator('.stack-card')).toHaveCount(0)
  await expect(section.getByText(/\d+ stacks so far/)).toBeVisible({ timeout: 10_000 })
  await section.getByRole('button', { name: 'Open the stacks in Files' }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await expect(fm.locator('.fm-crumbs')).toContainText('stacks')
  await fm.locator('.fm-row[data-type="folder"] .fm-open, .fm-row[data-type="day"] .fm-open').first().click()
  await fm.locator('.fm-row[data-type="folder"]', { hasText: 'sun_ha' }).first().locator('.fm-open').click() // the stacker mirrors the recording's folder
  const cell = fm.getByRole('list', { name: 'Stacks' }).locator('li').first()
  await expect(cell).toBeVisible({ timeout: 10_000 })
  await expect.poll(async () => cell.locator('img').evaluate((i: HTMLImageElement) => i.complete && i.naturalWidth > 0)).toBe(true)
  await page.keyboard.press('Escape')
  // settings are saved by the server and survive a reload
  await section.getByText('Stacker settings', { exact: true }).click()
  await section.getByRole('radio', { name: 'Always' }).click()
  await expect.poll(async () => (await (await page.request.get('/api/stack')).json()).config.policy).toBe('always')
  await section.getByRole('radio', { name: 'When idle' }).click()
  await expect.poll(async () => (await (await page.request.get('/api/stack')).json()).config.policy).toBe('when_idle')
  expect((await put(page, '/stack/config', { policy: 'sometimes' })).status()).toBe(400)
  expect((await put(page, '/stack/config', { flat: '../etc/passwd' })).status()).toBe(400)
  const kept = await put(page, '/stack/config', { keep_percent: 500, threads: 64, policy: 'between_bursts' })
  expect((await kept.json()).keep_percent).toBe(100) // clamped
  await put(page, '/stack/config', { keep_percent: 25, threads: 2 })
})

test('tracking rate: a Go to leaves the rate of its target on, and switching tracking off and on keeps it; the rate can be chosen', async ({ page }) => {
  await put(page, '/site', { latitude: 40, longitude: -105 })
  const status = async () => (await page.request.get('/api/status')).json()
  expect((await post(page, '/mount/goto', { target: 'saturn', confirm: true, allow_below_horizon: true })).ok()).toBe(true)
  await expect.poll(async () => (await status()).mount.tracking, { timeout: 20_000 }).toBe(true)
  expect((await status()).mount.rate).toBe('sidereal')
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await expect(page.getByText('Star tracking')).toBeVisible()
  await page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Tracking rate' }) }).locator('summary').click() // the rate is a row of the Setup group
  await page.getByRole('group', { name: 'Tracking rate' }).getByRole('button', { name: 'Lunar' }).click()
  await expect.poll(async () => (await status()).mount.rate).toBe('lunar')
  await post(page, '/mount/tracking', { enabled: false })
  // a rate chosen while tracking is off changes the rate and does not switch tracking on
  await page.getByRole('group', { name: 'Tracking rate' }).getByRole('button', { name: 'Star' }).click()
  await expect.poll(async () => (await status()).mount.rate).toBe('sidereal')
  expect((await status()).mount.tracking).toBe(false)
  await post(page, '/mount/tracking', { enabled: true, rate: 'lunar' })
  await post(page, '/mount/tracking', { enabled: false })
  await post(page, '/mount/tracking', { enabled: true }) // no rate given: the last one stays
  expect((await status()).mount.rate).toBe('lunar')
  await page.getByRole('group', { name: 'Tracking rate' }).getByRole('button', { name: 'Solar' }).click()
  await expect.poll(async () => (await status()).mount.rate).toBe('solar')
})

test('After each burst: modes, a stacker that is not there is never quiet, notices stay until dismissed', async ({ page }) => {
  const status = async () => (await page.request.get('/api/status')).json()
  await put(page, '/capture/after-burst', { mode: 'video' })
  // the API: stack-only needs the stacker, values are checked
  const r = await put(page, '/capture/after-burst', { mode: 'stack_only' })
  expect(r.status()).toBe(400)
  expect(await r.text()).toContain('stacker is not running')
  expect((await put(page, '/capture/after-burst', { margin: 9 })).status()).toBe(400)
  expect((await put(page, '/capture/after-burst', { raw_keep_percent: 0 })).status()).toBe(400)
  expect((await put(page, '/capture/after-burst', { mode: 'nonsense' })).status()).toBe(400)
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await openRow(page, 'After each burst')
  await expect(page.getByRole('button', { name: /^Keep video/ })).toHaveAttribute('aria-pressed', 'true')
  await page.getByRole('button', { name: /Stack only/ }).click()
  await expect(page.getByText(/stacker is not running/).first()).toBeVisible()
  await expect(page.getByRole('button', { name: /^Keep video/ })).toHaveAttribute('aria-pressed', 'true') // refused: nothing changed
  // video + stack without a stacker: allowed, but every recording says it is video only, in the status bar, until dismissed
  await page.getByRole('button', { name: /^Video \+ stack/ }).click()
  await expect(page.getByRole('button', { name: /^Video \+ stack/ })).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator('.sbar')).toContainText('Stacker off: bursts saved as video') // a short message, not a paragraph on the tab
  expect((await post(page, '/capture/sequence', { name: 'noticetest', frames: 8, format: 'ser' })).ok()).toBe(true)
  const bar = page.locator('.sbar')
  await expect(bar).toContainText('recorded as video', { timeout: 15_000 })
  await expect(bar.getByRole('button', { name: 'Dismiss' })).toBeVisible()
  await expect.poll(async () => (await status()).capture.state, { timeout: 20_000 }).toBe('idle')
  await expect(bar).toContainText('recorded as video') // still there after the recording
  await bar.getByRole('button', { name: 'Dismiss' }).click()
  await expect(bar).not.toContainText('recorded as video')
  expect(((await status()).notices as { acked: boolean }[]).every((n) => n.acked)).toBe(true)
  await put(page, '/capture/after-burst', { mode: 'video' })
  const files = (await (await page.request.get('/api/files')).json()) as { files?: { path: string }[] }
  for (const f of files.files ?? []) if (f.path.includes('noticetest')) await page.request.delete(`/api/files/${f.path}`)
})

test('the file manager browses folders: stacks and a folder download are reachable', async ({ page }) => {
  // what this test records is removed whatever happens: the UI clean-up at the end is part of what it checks, and a failure halfway must not leave a
  // folder that the retry (or the next test) then finds
  try { await fileManagerBrowsing(page) } finally {
    const files = (await (await page.request.get('/api/files')).json()) as { files?: { path: string }[] }
    for (const f of files.files ?? []) if (f.path.includes('fmnav')) await page.request.delete(`/api/files/${f.path}`)
  }
})

async function fileManagerBrowsing(page: Page) {
  await page.goto('/')
  await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'fmnav', frames: 5, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 15_000 }).toBe('idle')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await openDay(fm)
  await expect(fm.locator('.fm-row', { hasText: 'fmnav' })).toHaveCount(1)
  // the breadcrumb goes back to the top, and the filter narrows a folder
  await fm.locator('.fm-crumbs').getByRole('button', { name: 'Captures', exact: true }).click()
  await expect(fm.locator('.fm-row[data-type="day"]').first()).toBeVisible()
  await openDay(fm)
  await fm.getByLabel('Filter this folder by name').fill('no-such-name')
  await expect(fm).toContainText('Nothing in this folder matches')
  await fm.getByLabel('Filter this folder by name').fill('')
  // the whole day as one tar: the server answers with a tar of the right size
  const href = await fm.getByRole('link', { name: /Download this folder/ }).getAttribute('href')
  const r = await page.request.get(href!)
  expect(r.status()).toBe(200)
  expect(r.headers()['content-type']).toBe('application/x-tar')
  const body = await r.body()
  expect(body.length).toBe(Number(r.headers()['content-length']))
  expect(body.length % 512).toBe(0)
  // the stacker's record of what it has done cannot be deleted
  const del = await post(page, '/files/delete', { path: 'stacks/manifest.json', confirm: true })
  expect(del.status()).toBe(400)
  // clean up
  await fm.locator('.fm-row', { hasText: 'fmnav' }).getByRole('checkbox').check()
  await fm.getByRole('button', { name: /Delete 1 item/ }).click()
  await fm.getByRole('alertdialog').getByRole('button', { name: 'Delete' }).click()
  await expect(fm.locator('.fm-row', { hasText: 'fmnav' })).toHaveCount(0)
}

test('the folder tree divider can be dragged and moved with the keyboard', async ({ page }, info) => {
  test.skip(info.project.name === 'phone', 'the tree only shows on wide screens')
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  const tree = fm.getByRole('navigation', { name: 'Folders' })
  const w0 = (await tree.boundingBox())!.width
  const bar = fm.getByRole('separator', { name: 'Resize the folder tree' })
  const b = (await bar.boundingBox())!
  await page.mouse.move(b.x + b.width / 2, b.y + 200)
  await page.mouse.down(); await page.mouse.move(b.x + 120, b.y + 200, { steps: 5 }); await page.mouse.up()
  await expect.poll(async () => (await tree.boundingBox())!.width).toBeGreaterThan(w0 + 80)
  const w1 = (await tree.boundingBox())!.width
  await bar.focus(); await page.keyboard.press('ArrowLeft')
  await expect.poll(async () => (await tree.boundingBox())!.width).toBeLessThan(w1)
  await bar.dblclick()
  await expect.poll(async () => Math.round((await tree.boundingBox())!.width)).toBe(240)
})

test('a failed action is shown in the status bar until dismissed, never swallowed', async ({ page }) => {
  await page.route('**/api/storage', (r) => r.fulfill({ status: 500, contentType: 'application/json', body: JSON.stringify({ error: 'the drive is on fire' }) }))
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click() // reads the storage state
  const bar = page.locator('.sbar')
  await expect(bar).toContainText('Reading the storage state failed: the drive is on fire')
  // the page's own message carries the time it appeared, like the server's notices
  await page.keyboard.press('Escape') // the Files sheet covers the bar
  await bar.locator('.sbar-btn').click()
  await expect(bar.locator('.sbar-pop p.error b')).toHaveText(/^\d{1,2}:\d{2}/)
  await bar.locator('.sbar-pop').getByRole('button', { name: 'Dismiss' }).click()
  await expect(bar).not.toContainText('the drive is on fire')
})

test('stacks show as thumbnails with a preview, and a selection downloads as one tar', async ({ page }) => {
  const fs = await import('node:fs')
  const dir = path.join(process.cwd(), '.e2e-data/data/stacks/2099-01-01')
  fs.mkdirSync(dir, { recursive: true })
  const fits = (w: number, h: number) => {
    const card = (s: string) => s.padEnd(80)
    const head = Buffer.from([card('SIMPLE  =                    T'), card('BITPIX  =                  -32'), card('NAXIS   =                    2'), card(`NAXIS1  = ${String(w).padStart(20)}`), card(`NAXIS2  = ${String(h).padStart(20)}`), card('END')].join('').padEnd(2880))
    const body = Buffer.alloc(Math.ceil((w * h * 4) / 2880) * 2880)
    for (let i = 0; i < w * h; i++) body.writeFloatBE(((i % w) / w) * 40000 + 100, i * 4)
    return Buffer.concat([head, body])
  }
  for (const n of ['stack_a_001.fits', 'stack_a_002.fits', 'stack_a_003.fits']) fs.writeFileSync(path.join(dir, n), fits(64, 48))
  try {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await page.getByRole('button', { name: /^Files ·/ }).click()
    const fm = page.getByRole('dialog', { name: 'Files' })
    await fm.locator('.fm-row[data-type="stacks"] .fm-open').click()
    await fm.locator('.fm-row', { hasText: '2099-01-01' }).locator('.fm-open').click()
    const cells = fm.getByRole('list', { name: 'Stacks' }).locator('li')
    await expect(cells).toHaveCount(3)
    await cells.first().getByRole('button', { name: /Preview/ }).click()
    const peek = page.getByRole('dialog', { name: /^Preview of stack_a_001/ })
    await expect(peek).toContainText('1 of 3')
    await peek.getByRole('button', { name: /Next/ }).click()
    await expect(page.getByRole('dialog', { name: /^Preview of stack_a_002/ })).toContainText('2 of 3')
    await page.keyboard.press('Escape')
    await expect(page.locator('.fm-peek')).toHaveCount(0)
    await expect(fm).toBeVisible() // Escape closed only the preview
    await cells.nth(0).getByRole('checkbox').check()
    await cells.nth(2).getByRole('checkbox').check()
    const posted = page.waitForRequest((q) => q.method() === 'POST' && q.url().endsWith('/api/files/archive'))
    const dl = page.waitForEvent('download')
    await fm.getByRole('button', { name: /Download 2 selected items/ }).click()
    expect(JSON.parse((await posted).postData()!).names).toHaveLength(2)
    const href = (await dl).url()
    expect(href).toContain('/api/files/archive?token=')
    const r = await page.request.get(href)
    expect(r.status()).toBe(200)
    const body = await r.body()
    expect(body.length).toBe(Number(r.headers()['content-length']))
    const names = body.toString('latin1').match(/stack_a_00\d\.fits/g) ?? []
    expect(new Set(names)).toEqual(new Set(['stack_a_001.fits', 'stack_a_003.fits']))
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

test('Files: a selection of 499 items downloads through a token (the URL would be too long), a refused one shows its reason, and everything selected downloads the folder', async ({ page }) => {
  const folder = 'stacks/2099-02-02'
  const entries = Array.from({ length: 500 }, (_, i) => ({ name: `stack_long_name_for_a_url_${String(i).padStart(4, '0')}.fits`, path: `${folder}/stack_long_name_for_a_url_${String(i).padStart(4, '0')}.fits`, dir: false, type: 'fits', size: 1000, files: 1, capped: false, modified: 1700000000 + i }))
  await page.addInitScript(`sessionStorage.setItem('rf-fm-cwd', '${folder}')`)
  await page.route('**/api/files/list**', (r) => r.fulfill({ json: { path: folder, entries } }))
  let refuse = false
  let posted: { path: string; names: string[] } | null = null
  await page.route('**/api/files/archive**', (r) => {
    const q = r.request()
    if (q.method() === 'POST') {
      posted = q.postDataJSON()
      return refuse ? r.fulfill({ status: 409, json: { error: 'a capture is running or still writing: wait until it finishes' } }) : r.fulfill({ json: { token: 'tok123', size: 999, files: 499 } })
    }
    return r.fulfill({ status: 200, headers: { 'content-type': 'application/x-tar', 'content-disposition': 'attachment; filename="selection.tar"' }, body: Buffer.alloc(1024) })
  })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /^Files ·/ }).click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await fm.getByRole('button', { name: 'Select all' }).click()
  await fm.locator('.fm-row').first().getByRole('checkbox').uncheck()
  const btn = fm.getByRole('button', { name: /Download 499 selected items/ })
  const dl = page.waitForEvent('download')
  await btn.click()
  expect((await dl).url()).toContain('/api/files/archive?token=tok123')
  expect(posted!.names).toHaveLength(499)
  expect(posted!.path).toBe(folder)
  refuse = true
  await btn.click()
  await expect(fm).toContainText('a capture is running or still writing')
  // everything selected: the plain folder URL, nothing posted
  await fm.locator('.fm-row').first().getByRole('checkbox').check()
  posted = null
  const dl2 = page.waitForEvent('download')
  await fm.getByRole('button', { name: /Download 500 selected items/ }).click()
  expect((await dl2).url()).toContain(`/api/files/archive?path=${encodeURIComponent(folder)}`)
  expect(posted).toBeNull()
})

test('Files: a day with many items has hour chips, an old UTC name shows the local time, old and new names sort by file time, and a search looks in every folder', async ({ page }) => {
  const fs = await import('node:fs')
  const base = path.join(process.cwd(), '.e2e-data/data/2099-02-02')
  const jup = path.join(base, 'jupiter_camx_setupx')
  const sat = path.join(base, 'saturn_camx_setupx')
  fs.mkdirSync(jup, { recursive: true })
  fs.mkdirSync(sat, { recursive: true })
  const t0 = new Date(2099, 1, 2, 9, 5).getTime() / 1000
  for (let i = 0; i < 36; i++) {
    const f = path.join(jup, `burst_${String(100000 + i)}Z_jup_b${String(i).padStart(3, '0')}.ser`)
    fs.writeFileSync(f, 'x')
    fs.utimesSync(f, t0 + (i % 3) * 3600, t0 + (i % 3) * 3600) // three different hours, twelve files each
  }
  fs.writeFileSync(path.join(sat, 'burst_101010Z_saturn_b001.ser'), 'x')
  fs.writeFileSync(path.join(sat, 'burst_110000_saturn_b000.ser'), 'x') // a new name (local time, no Z) that sorts after the old one by name but is older
  fs.utimesSync(path.join(sat, 'burst_110000_saturn_b000.ser'), t0, t0)
  fs.utimesSync(path.join(sat, 'burst_101010Z_saturn_b001.ser'), t0 + 600, t0 + 600)
  try {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await page.getByRole('button', { name: /^Files ·/ }).click()
    const fm = page.getByRole('dialog', { name: 'Files' })
    await fm.locator('.fm-row', { hasText: '2099-02-02' }).locator('.fm-open').click()
    await fm.locator('.fm-row', { hasText: 'jupiter_camx_setupx' }).locator('.fm-open').click()
    // hour chips: three hours of twelve files; one hour shows only its files
    const hours = fm.getByRole('group', { name: 'Jump to an hour' })
    await expect(hours.getByRole('button')).toHaveCount(3)
    await expect(hours.getByRole('button').first()).toHaveText(/^\d\d:00(\s[AP]M)? · 12$/)
    await hours.getByRole('button').first().click()
    await expect(fm.locator('.fm-row')).toHaveCount(12)
    await hours.getByRole('button').first().click() // pressed again: all of them
    await expect(fm.locator('.fm-row')).toHaveCount(36)
    // the name is in UTC, and the line says what time that was here
    await expect(fm.locator('.fm-sub', { hasText: /named in UTC: 10:00:00(\sAM)? UTC/ })).toContainText(/\d\d:00:00.* your time/)
    // a search across every folder, from the one we are in
    await fm.getByRole('searchbox', { name: 'Filter this folder by name' }).fill('saturn')
    await fm.getByRole('button', { name: 'Search all folders' }).click()
    const results = fm.getByRole('list', { name: 'Search results' })
    await expect(results.locator('.fm-row')).toHaveCount(3) // the folder and the two recordings in it
    await expect(results).toContainText('burst_101010Z_saturn_b001.ser')
    await expect(results).toContainText('in 2099-02-02/saturn_camx_setupx')
    await expect(results).not.toContainText('jup_b')
    await expect(results.getByRole('checkbox')).toHaveCount(0) // read-only: open it, then select there
    await results.getByRole('button', { name: 'saturn_camx_setupx' }).click()
    await expect(fm.getByRole('list', { name: 'Search results' })).toHaveCount(0)
    // old (UTC, Z) and new (local) names in one folder are ordered by the file time, not by the digits in the names
    await expect(fm.locator('.fm-row')).toContainText(['burst_110000_saturn_b000.ser', 'burst_101010Z_saturn_b001.ser'])
    await expect(fm.locator('.fm-sub', { hasText: 'burst_110000' })).toHaveCount(0)
    await expect(fm.locator('.fm-sub', { hasText: 'named in UTC' })).toHaveCount(1) // only the old name is explained
  } finally {
    fs.rmSync(base, { recursive: true, force: true })
  }
})

test('Files: the parts of the screen never overlap, with the hour chips and a long folder (an iPad showed the toolbar over the list)', async ({ page }) => {
  const fs = await import('node:fs')
  const base = path.join(process.cwd(), '.e2e-data/data/2099-03-03')
  const dir = path.join(base, 'saturn_camx_setupx')
  fs.mkdirSync(dir, { recursive: true })
  const t0 = new Date(2099, 2, 3, 20, 5).getTime() / 1000
  for (let i = 0; i < 40; i++) {
    const f = path.join(dir, `burst_${String(200000 + i)}Z_sat_b${String(i).padStart(3, '0')}.ser`)
    fs.writeFileSync(f, 'x')
    fs.utimesSync(f, t0 + (i % 2) * 3600, t0 + (i % 2) * 3600) // two hours: the Hour chips appear
  }
  try {
    await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } }) // the Files button is under the picture of an open camera
    await page.addInitScript("sessionStorage.removeItem('rf-fm-cwd')") // every round opens at the top
    for (const size of [{ width: 1000, height: 695 }, { width: 1280, height: 800 }, { width: 390, height: 844 }]) {
      await page.setViewportSize(size)
      await page.goto('/')
      await page.getByRole('tab', { name: /^Record/ }).click()
      await page.getByRole('button', { name: /^Files ·/ }).click()
      const fm = page.getByRole('dialog', { name: 'Files' })
      await fm.locator('.fm-row', { hasText: '2099-03-03' }).locator('.fm-open').click()
      await fm.locator('.fm-row', { hasText: 'saturn_camx_setupx' }).locator('.fm-open').click()
      await expect(fm.getByRole('group', { name: 'Jump to an hour' })).toBeVisible()
      // every part of the screen sits below the one before it, and the list has room
      const parts = await fm.evaluate((el) => [...el.children].filter((c) => (c as HTMLElement).getClientRects().length > 0).map((c) => { const r = c.getBoundingClientRect(); return { cls: (c as HTMLElement).className || c.tagName, top: r.top, bottom: r.bottom } }))
      for (let i = 1; i < parts.length; i++) expect(parts[i].top, `${parts[i].cls} starts below ${parts[i - 1].cls} at ${size.width}x${size.height}`).toBeGreaterThanOrEqual(parts[i - 1].bottom - 1)
      const body = parts.find((p) => String(p.cls).includes('fm-body'))!
      expect(body.bottom - body.top, `the list has room at ${size.width}x${size.height}`).toBeGreaterThan(100)
      await fm.getByRole('button', { name: 'Close Files' }).click()
    }
  } finally {
    fs.rmSync(base, { recursive: true, force: true })
  }
})

test('direct writes can be switched on, are used for a recording, and the file is a valid SER', async ({ page }) => {
  const sw = await put(page, '/capture/direct-io', { enabled: true })
  test.skip(sw.status() === 400, 'this filesystem does not allow O_DIRECT')
  expect(sw.status()).toBe(200)
  try {
    await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'directio', frames: 12, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 15_000 }).toBe('idle')
    const st = (await (await page.request.get('/api/status')).json()).capture.direct_io
    expect(st.wanted && st.active).toBe(true)
    // the recording is in a folder of its own inside the day (ADR 0024); last_file names it once the drive has finished it
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()).capture.last_file as string | null) ?? '', { timeout: 20_000 }).toContain('directio')
    const ser = { path: (await (await page.request.get('/api/status')).json()).capture.last_file as string }
    const stats = await (await page.request.get(`/api/files/stats?path=${encodeURIComponent(ser.path)}`)).json()
    expect(stats.frames_present).toBe(12)
    expect(stats.complete).toBe(true)
    await post(page, '/files/delete', { path: ser.path, confirm: true })
  } finally {
    await put(page, '/capture/direct-io', { enabled: false })
  }
})

test('auto-stretch is a button on the live view and stays in step with the Display card', async ({ page }) => {
  const stretch = async () => ((await (await page.request.get('/api/preview')).json()) as { stretch: boolean }).stretch
  await page.request.put('/api/preview', { data: { stretch: false } })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const btn = page.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Stretch' })
  await expect(btn).toHaveAttribute('aria-pressed', 'false')
  await btn.click()
  await expect(btn).toHaveAttribute('aria-pressed', 'true')
  await expect.poll(stretch).toBe(true)
  await (await tool(page, page.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Display' }))).click() // the Display card holds the switch
  await expect(page.getByRole('switch', { name: 'Auto-stretch' })).toBeChecked()
  await page.getByRole('switch', { name: 'Auto-stretch' }).uncheck()
  await expect(btn).toHaveAttribute('aria-pressed', 'false')
  await expect.poll(stretch).toBe(false)
})

test('the Pi\'s own disk can be recorded to, and always keeps a reserve free', async ({ page }) => {
  const get = async () => (await (await page.request.get('/api/storage')).json()) as { current: { internal?: boolean; reserve_bytes?: number; label: string }; candidates: { internal?: boolean }[] }
  const s = await get()
  expect(s.current.internal).toBe(true) // the test server records to its own data folder
  expect(s.candidates.some((c) => c.internal)).toBe(true)
  expect((await put(page, '/storage/reserve', { gb: 1 })).status()).toBe(400)
  expect((await put(page, '/storage/reserve', { gb: 5 })).status()).toBe(200)
  expect((await get()).current.reserve_bytes).toBe(5_000_000_000)
  await page.goto('/')
  await openSettings(page, 'storage')
  // the test machine may or may not boot from an SD card: the note says what the server says
  const note = (await get()).current as { sd_card?: boolean }
  await expect(page.locator('summary', { hasText: note.sd_card ? 'SD card: short bursts only' : 'Internal storage: a reserve stays free' })).toBeVisible()
  await expect(page.getByLabel('Keep this much free (GB)')).toHaveValue('5')
  await put(page, '/storage/reserve', { gb: 2 })
})

for (const sd of [true, false]) {
  test(`internal storage ${sd ? 'on an SD card says short bursts only' : 'that is not an SD card (an SSD) only says a reserve stays free'}`, async ({ page }) => {
    const cur = { path: '/data/skyctl', label: sd ? 'Internal storage (SD card)' : 'Internal storage', mount_point: null, fstype: 'ext4', total: 128e9, free: 100e9, max_file_bytes: null, available: true, problem: null, internal: true, sd_card: sd, reserve_bytes: 8e9, link_mbps: null }
    await page.route('**/api/storage', async (route) => {
      if (route.request().method() !== 'GET') return route.continue()
      await route.fulfill({ json: { current: cur, candidates: [cur] } })
    })
    await page.goto('/')
    // the status bar's note on the Record tab: the same distinction, and no SD card where there is none
    await page.getByRole('tab', { name: /^Record/ }).click()
    const bar = page.locator('.sbar-btn')
    await expect(bar).toBeVisible()
    await bar.click()
    const pop = page.locator('.sbar-pop')
    await expect(pop).toContainText(sd ? 'Saving to a slow card: short bursts only' : 'Saving to the internal storage: a reserve stays free')
    if (!sd) await expect(pop).not.toContainText('SD card')
    await bar.click()
    await openSettings(page, 'storage')
    await expect(page.locator('summary', { hasText: 'SD card: short bursts only' })).toHaveCount(sd ? 1 : 0)
    await expect(page.locator('summary', { hasText: 'Internal storage: a reserve stays free' })).toHaveCount(sd ? 0 : 1)
  })
}

test('the automatic flip switched on after the meridian does nothing: a mount already flipped is never turned back', async ({ page }) => {
  // a site where the Sun crossed the meridian an hour ago, whatever the time of day
  await put(page, '/site', { latitude: 40, longitude: 0 })
  const m0 = ((await (await page.request.get('/api/status')).json()) as { sky_sun: { minutes_to_meridian: number } }).sky_sun.minutes_to_meridian
  await put(page, '/site', { latitude: 40, longitude: wrapLon((m0 + 60) / 4) })
  const status = async () => (await (await page.request.get('/api/status')).json()) as { auto_flip: { stage: string; message: string }; flip: unknown; last_flip: unknown; goto: unknown }
  // the MOUNT's hour angle decides, not the Sun's: send it to the Sun, or it points where the connect left it and that is past the meridian only at some hours
  expect((await post(page, '/mount/goto', { target: 'sun', confirm: true })).ok()).toBe(true)
  await expect.poll(async () => (await status()).goto, { timeout: 20_000 }).toBeNull()
  const before = (await status()).last_flip
  await put(page, '/mount/autoflip', { enabled: true, record_min: 5, flip_min: 1 })
  await expect.poll(async () => (await status()).auto_flip.stage, { timeout: 10_000 }).toBe('late')
  expect((await status()).auto_flip.message).toContain('no flip this time')
  await page.waitForTimeout(3000) // it has had time to flip, if it were going to
  const s = await status()
  expect(s.flip).toBeFalsy()
  expect(JSON.stringify(s.last_flip)).toBe(JSON.stringify(before))
  await put(page, '/mount/autoflip', { enabled: false, record_min: 5, flip_min: 1 })
})

/** Puts `patch` on every status the page receives over its WebSocket, to show a state the simulators do not reach by themselves. Call before page.goto. */
async function patchStatusLive(page: import('@playwright/test').Page, patch: (s: any) => void) { // eslint-disable-line @typescript-eslint/no-explicit-any
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

test('a drive on a USB 3 link says nothing in advance: only a tag with its speed, no message and no amber line on Start', async ({ page }) => {
  await page.route('**/api/storage', async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    const r = await route.fetch()
    const j = await r.json()
    j.current.link_mbps = 5000
    await route.fulfill({ response: r, json: j })
  })
  await page.goto('/')
  await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
  await page.reload()
  await page.getByRole('tab', { name: /^Record/ }).click()
  await expect(page.getByRole('tabpanel').locator('.tag', { hasText: 'USB 3' })).toBeVisible()
  await expect(page.locator('.quick-rec')).not.toContainText('USB 3 drive')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(page.locator('.sbar')).not.toContainText('USB')
})

test('USB trouble that was seen is a short message in the status bar with what was seen, dismissable, and gone when the hour is over', async ({ page }) => {
  const now = Math.floor(Date.now() / 1000)
  const trouble = { camera_drops: 2, camera_drops_hour: 2, drive_losses: 0, drive_losses_hour: 0, last_at: now - 60, last_what: 'camera stopped answering: timeout waiting for frame', drive_link_mbps: 5000, camera_link_mbps: 5000 }
  await patchStatusLive(page, (s) => { s.usb_trouble = trouble })
  await page.goto('/')
  await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
  await page.reload()
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const bar = page.locator('.sbar')
  await expect(bar).toContainText('USB trouble: the camera dropped 2 times in the last hour')
  await bar.locator('.sbar-btn').click()
  await expect(page.locator('.sbar-pop')).toContainText('timeout waiting for frame')
  await expect(page.locator('.sbar-pop')).toContainText('try another USB 3 port')
  await bar.locator('.sbar-btn').click()
  await bar.getByRole('button', { name: 'Dismiss' }).click()
  await expect(bar).not.toContainText('USB trouble')
})

test('a stalled engine is said in the status bar with its seconds, cannot be dismissed and is gone when the engine turns again', async ({ page }) => {
  const stall = { secs: 12 as number | null }
  await patchStatusLive(page, (s) => { s.engine_stalled_s = stall.secs })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const bar = page.locator('.sbar')
  await expect(bar).toContainText('The engine has not answered for 12 s: the last values below are old')
  await expect(bar.getByRole('button', { name: 'Dismiss' })).toHaveCount(0)
  await bar.locator('.sbar-btn').click()
  await expect(page.locator('.sbar-pop')).toContainText('A device call is not returning')
  await expect(page.locator('.sbar-pop').getByRole('button', { name: 'Dismiss' })).toHaveCount(0)
  // the bar is one reserved line: the controls do not move
  const tab = page.getByRole('tab', { name: /^Camera/ })
  const y = (await tab.boundingBox())!.y
  stall.secs = null
  await expect(bar).not.toContainText('The engine has not answered', { timeout: 10_000 })
  expect((await tab.boundingBox())!.y).toBe(y)
})

test('USB trouble older than an hour is not shown', async ({ page }) => {
  const old = Math.floor(Date.now() / 1000) - 7200
  await patchStatusLive(page, (s) => { s.usb_trouble = { camera_drops: 1, camera_drops_hour: 1, drive_losses: 0, drive_losses_hour: 0, last_at: old, last_what: 'x', drive_link_mbps: null, camera_link_mbps: null } })
  await page.goto('/')
  await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
  await page.reload()
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(page.locator('.sbar')).not.toContainText('USB trouble')
})


test('Settings, Storage: Eject drive sits beside the drive name, says what it does, and "Safe to unplug" stays after it worked', async ({ page }) => {
  const st = { ejected: false }
  const drive = { path: '/media/x/DRIVE/skyctl', label: 'DRIVE', mount_point: '/media/x/DRIVE', fstype: 'exfat', total: 1e12, free: 5e11, max_file_bytes: null, available: true, problem: null as string | null, internal: false, reserve_bytes: 0, link_mbps: 5000 }
  await page.route('**/api/storage', async (route) => {
    if (route.request().method() !== 'GET') return route.continue()
    const gone = { ...drive, available: false, problem: 'not mounted', mount_point: null }
    await route.fulfill({ json: { current: st.ejected ? gone : drive, candidates: st.ejected ? [] : [drive] } })
  })
  await page.route('**/api/storage/eject', async (route) => { st.ejected = true; await route.fulfill({ json: { message: 'Safe to remove the drive.' } }) })
  await page.goto('/')
  await openSettings(page, 'storage')
  const eject = page.getByRole('button', { name: 'Eject drive', exact: true })
  await expect(eject).toBeVisible()
  await expect(page.getByText('flushes and unmounts the drive so you can unplug it')).toBeVisible()
  await eject.click()
  await expect(page.getByRole('status').filter({ hasText: 'Safe to unplug' })).toBeVisible()
  await expect(eject).toHaveCount(0)
  await page.waitForTimeout(4500) // the next refresh: the message stays while the drive is away
  await expect(page.getByRole('status').filter({ hasText: 'Safe to unplug' })).toBeVisible()
})

test('the stacker settings are on the Record tab too, and change the same settings', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await openRow(page, 'After each burst')
  await page.getByText('Stacker settings', { exact: false }).first().click()
  const cfg = async () => ((await (await page.request.get('/api/stack')).json()) as { config: { multipoint: boolean; disc_mask: boolean; disc_scale: number } }).config
  const before = await cfg()
  const sw = page.getByRole('switch', { name: 'Multi-point alignment' })
  await expect(sw).toBeChecked({ checked: before.multipoint })
  await sw.click()
  await expect.poll(async () => (await cfg()).multipoint).toBe(!before.multipoint)
  await sw.click()
  await expect.poll(async () => (await cfg()).multipoint).toBe(before.multipoint)
  await expect(page.getByRole('switch', { name: 'Black disc on prominence stacks' })).toBeVisible()
})

test('the software version is in the corner of the status bar', async ({ page }) => {
  await page.goto('/')
  const v = ((await (await page.request.get('/api/status')).json()) as { version: string }).version
  expect(v).toMatch(/^\d+\.\d+\.\d+/)
  await expect(page.locator('.sbar .sbar-ver')).toHaveText(`v${v}`)
})

test.describe('cooled camera', () => {
  const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { camera?: { temperature_c: number | null; cooler: { available: boolean; on: boolean; target_c: number | null; power_pct: number | null; fan: boolean | null; heater: boolean | null } } }
  const openCooled = async (page: Page) => {
    await post(page, '/camera/close')
    await post(page, '/camera/open', { driver: 'simulator', id: 'sim_cooled' })
    await expect.poll(async () => (await status(page)).camera?.cooler.available).toBe(true)
  }
  test.afterEach(async ({ page }) => { await put(page, '/camera/cooler', { on: false }) })

  test('an uncooled camera has no cooler section and the API refuses', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await expect(page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Cooler$/ }) })).toHaveCount(0)
    expect((await status(page)).camera?.cooler.available).toBe(false)
    expect((await put(page, '/camera/cooler', { on: true })).ok()).toBe(false)
  })

  test('the cooler section switches the cooler, sets the target and shows power and temperature', async ({ page }) => {
    await openCooled(page)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    // the cooler settings are a collapsible section: closed, its summary says the state; open, the controls show
    const cooler = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Cooler$/ }) })
    await expect(cooler).toBeVisible()
    await expect(page.getByRole('switch', { name: 'Fan' })).toBeHidden()
    await cooler.locator('summary').click()
    await expect(page.getByRole('switch', { name: 'Fan' })).toBeVisible()
    await expect(page.getByRole('switch', { name: 'Anti-dew heater' })).toBeVisible()
    const sw = page.getByRole('switch', { name: /^Cooler/ })
    await expect(sw).not.toBeChecked()
    expect((await put(page, '/camera/cooler', { target_c: -20 })).ok()).toBe(true)
    await expect.poll(async () => (await status(page)).camera?.cooler.target_c).toBe(-20)
    await sw.click()
    await expect.poll(async () => (await status(page)).camera?.cooler.on).toBe(true)
    // the simulated sensor cools about a degree a second and the cooler works for it
    await expect.poll(async () => (await status(page)).camera?.temperature_c ?? 99, { timeout: 15_000 }).toBeLessThan(20)
    await expect(page.getByTestId('cooler-power')).not.toHaveText('0 %', { timeout: 15_000 })
    await page.getByRole('switch', { name: 'Anti-dew heater' }).click()
    await expect.poll(async () => (await status(page)).camera?.cooler.heater).toBe(true)
  })

  test('switching off a cold sensor is immediate, and a retired immediate field is ignored', async ({ page }) => {
    await openCooled(page)
    await put(page, '/camera/cooler', { target_c: -20, on: true })
    await expect.poll(async () => (await status(page)).camera?.temperature_c ?? 99, { timeout: 15_000 }).toBeLessThan(10)
    const r = await put(page, '/camera/cooler', { on: false, immediate: true })
    expect(r.ok()).toBe(true)
    await expect.poll(async () => (await status(page)).camera?.cooler.on).toBe(false)
    await put(page, '/camera/cooler', { on: true })
    await expect.poll(async () => (await status(page)).camera?.cooler.on).toBe(true)
    await put(page, '/camera/cooler', { on: false })
    await expect.poll(async () => (await status(page)).camera?.cooler.on).toBe(false)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await page.locator('details.disc', { has: page.locator('.disc-title', { hasText: /^Cooler$/ }) }).locator('summary').click()
    await expect(page.getByText('Switching the cooler off is immediate')).toBeVisible()
  })
})

test.describe('use profiles: the words and the enabled tools follow what is imaged, nothing is hidden', () => {
  const setProfile = (page: Page, id: string) => put(page, '/profile', { id })
  const profile = async (page: Page) => ((await (await page.request.get('/api/status')).json()) as { profile: string }).profile
  test.afterEach(async ({ page }) => { await setProfile(page, 'sun_ha') })

  test('the profile is set through the API, validated, remembered by the status, and names the FITS target', async ({ page }) => {
    expect(await profile(page)).toBe('sun_ha')
    expect((await setProfile(page, 'comet')).status()).toBe(400)
    expect((await setProfile(page, 'moon')).ok()).toBe(true)
    expect(await profile(page)).toBe('moon')
  })

  test('the picker on the Camera tab changes the profile and the chip says so', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await page.locator('.profile-pick > summary').click()
    const pick = page.getByRole('combobox', { name: 'What are you imaging?' })
    await expect(pick).toBeVisible()
    await pick.selectOption('moon')
    await expect.poll(() => profile(page)).toBe('moon')
    // the picker shows the profile; notes such as 'No Moon found yet' depend on the picture, so they are not asserted here
    await expect(pick).toHaveValue('moon')
    await pick.selectOption('sun_ha')
    await expect.poll(() => profile(page)).toBe('sun_ha')
    await expect(pick).toHaveValue('sun_ha')
  })

  test('what does not apply is greyed with its reason, and is still on the page', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await openRow(page, 'What to record')
    const prom = page.getByRole('radio', { name: '+ Prominence' })
    const hdr = page.getByRole('radio', { name: 'HDR lanes' })
    await expect(prom).toBeEnabled(); await expect(hdr).toBeEnabled()
    await setProfile(page, 'moon')
    await expect(prom).toBeDisabled(); await expect(hdr).toBeEnabled()
    await expect(page.getByText(/it pairs a disc exposure/).first()).toBeVisible()
    await setProfile(page, 'planet')
    await expect(prom).toBeDisabled(); await expect(hdr).toBeDisabled() // greyed, not removed
    await expect(page.getByText(/lanes bracket a bright and a dark scene/)).toBeVisible()
    await doneSheet(page)
    await page.getByRole('tab', { name: /^Track/ }).click()
    await expect(page.getByRole('radio', { name: 'Disc edge' })).toBeDisabled()
    await expect(page.getByRole('radio', { name: 'Feature' })).toBeEnabled()
    await expect(page.getByText(/no edge to fit/).first()).toBeVisible()
    await (await tool(page, page.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Display' }))).click()
    await expect(page.getByRole('switch', { name: 'Prominence view (software coronagraph)' })).toBeDisabled()
    await expect(page.getByRole('switch', { name: 'Planet edge circle' })).toBeDisabled()
  })

  test('the Sun profile still has everything enabled (what the app did before profiles)', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click()
    await openRow(page, 'What to record')
    await expect(page.getByRole('radio', { name: '+ Prominence' })).toBeEnabled()
    await expect(page.getByRole('radio', { name: 'HDR lanes' })).toBeEnabled()
    await doneSheet(page)
    await page.getByRole('tab', { name: /^Track/ }).click()
    await expect(page.getByRole('radio', { name: 'Disc edge' })).toBeEnabled()
  })

  test('the Go to target starts where the profile points, and the advice to switch profile follows only a choice', async ({ page }) => {
    try {
      await put(page, '/site', { latitude: 29.5, longitude: -96 })
      await page.goto('/')
      await page.getByRole('tab', { name: /^Aim/ }).click()
      await page.getByTestId('goto-launch-btn').click()
      const sel = page.getByLabel('Go to target')
      // the Sun profile: the Sun, no advice
      await expect(sel).toHaveValue('sun')
      await expect(page.getByRole('button', { name: /^Go to Sun$/ })).toBeVisible()
      await expect(page.getByText(/chose/)).toHaveCount(0)
      // the Planets profile: no target is assumed, nothing nags, and a planet has to be chosen
      await put(page, '/profile', { id: 'planet' })
      await expect(sel).toHaveValue('')
      await expect(page.getByRole('button', { name: /^Go to …$/ })).toBeDisabled()
      await expect(page.getByText(/Choose the Moon or a planet in the list/)).toBeVisible()
      await expect(page.getByText(/chose/)).toHaveCount(0)
      await expect(page.getByRole('button', { name: /^Switch to (Sun|Moon|Planets?)/ })).toHaveCount(0) // (the theme button and the tracking rate have their own Switch to)
      // the Moon profile: the Moon
      await put(page, '/profile', { id: 'moon' })
      await expect(sel).toHaveValue('moon')
      await expect(page.getByText(/chose/)).toHaveCount(0)
      // choosing the Sun on the Moon profile is a choice, and the advice follows it
      await sel.selectOption('sun')
      await expect(page.getByText(/chose the Sun/)).toBeVisible()
    } finally {
      await put(page, '/profile', { id: 'sun_ha' }) // whatever happens, the next test starts on the Sun profile
    }
  })

  test('Go to the Moon offers the Moon profile, and never switches by itself', async ({ page }) => {
    await put(page, '/site', { latitude: 29.5, longitude: -96 })
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await page.getByTestId('goto-launch-btn').click()
    const sel = page.getByLabel('Go to target')
    await expect(sel).toBeVisible()
    await sel.selectOption('moon')
    await expect(page.getByText(/Switch to the Moon profile|Switch to Moon/)).toBeVisible()
    expect(await profile(page)).toBe('sun_ha')
    await page.getByRole('button', { name: 'Switch to Moon' }).click()
    await expect.poll(() => profile(page)).toBe('moon')
  })
})

test.describe('colour histogram', () => {
  const status = async (page: Page) => (await (await page.request.get('/api/status')).json()).camera
  test('the planet profile leaves the black sky out of the histogram, zooms to the planet and says so', async ({ page }) => {
    try {
      await put(page, '/profile', { id: 'planet' })
      await put(page, '/camera/control', { id: 'sim_scene', value: 3 })
      await page.goto('/')
      await page.getByRole('tab', { name: /^Camera/ }).click()
      await expect(page.getByText(/The planet's pixels only: brightness from 0 to \d+% of full scale, counts on a log scale/)).toBeVisible({ timeout: 15_000 })
      // on the Sun profile it is the ordinary histogram, with no such caption
      await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
      await put(page, '/profile', { id: 'sun_ha' })
      await expect(page.getByText(/The planet's pixels only/)).toHaveCount(0)
    } finally {
      await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
      await put(page, '/profile', { id: 'sun_ha' })
    }
  })

  test('a colour camera shows R, G and B curves, with a clipping marker per channel; mono is unchanged', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    // mono (the default camera in these tests): one series, no per-channel fields
    await expect.poll(async () => (await status(page)).histogram.length).toBe(256)
    expect((await status(page)).histogram_rgb).toBeUndefined()
    await expect(page.locator('.hist svg')).toBeVisible()
    await expect(page.getByTestId('hist-rgb')).toHaveCount(0)

    await post(page, '/camera/close')
    await post(page, '/camera/open', { driver: 'simulator', id: 'sim_osc' })
    await expect.poll(async () => (await status(page))?.histogram_rgb?.length, { timeout: 10_000 }).toBe(3)
    const c = await status(page)
    expect(c.bayer).toBe('RGGB')
    for (const h of c.histogram_rgb) { expect(h.length).toBe(256); expect(h.reduce((a: number, b: number) => a + b, 0)).toBeCloseTo(1, 3) }
    await expect(page.getByTestId('hist-rgb')).toBeVisible()
    await expect(page.getByTestId('hist-rgb').locator('path')).toHaveCount(3)

    // over-expose: every channel clips and each gets its marker and a word
    await put(page, '/camera/control', { id: 'exposure_us', value: 1_000_000 })
    await put(page, '/camera/control', { id: 'gain', value: 400 })
    await expect.poll(async () => ((await status(page)).saturated_rgb ?? [0, 0, 0]).some((v: number) => v > 0.001), { timeout: 15_000 }).toBe(true)
    await expect(page.locator('.hist-clip [data-clip]').first()).toBeVisible()
    await expect(page.getByRole('alert').filter({ hasText: /Clipping: .*%/ })).toBeVisible()
  })
})

test.describe('use profiles, stage 2: the engine knows the target', () => {
  const setProfile = (page: Page, id: string) => put(page, '/profile', { id })
  const status = async (page: Page) => (await (await page.request.get('/api/status')).json())
  test.afterEach(async ({ page }) => { await setProfile(page, 'sun_ha') })

  test('the flip follows the target: the Sun profile keeps the Sun numbers, the Moon its own meridian and lunar rate', async ({ page }) => {
    await put(page, '/site', { latitude: 29.5, longitude: -96 })
    await expect.poll(async () => (await status(page)).flip_target?.id).toBe('sun')
    let s = await status(page)
    expect(Math.abs(s.flip_target.minutes_to_meridian - s.sky_sun.minutes_to_meridian)).toBeLessThan(0.5) // the Sun's own numbers (two reads a moment apart may straddle a tick)
    expect(s.flip_target.rate).toBe('solar')
    await setProfile(page, 'moon')
    await expect.poll(async () => (await status(page)).flip_target?.id).toBe('moon')
    s = await status(page)
    expect(s.target.name).toBe('Moon')
    expect(s.flip_target.rate).toBe('lunar')
    const moon = s.sky_targets.find((t: { id: string }) => t.id === 'moon')
    expect(s.flip_target.ra_hours).toBeCloseTo(moon.ra_hours, 3)
    // the Moon's hour angle grows at 0.966 of the clock's: minutes = hour angle / 0.966 (a star: / 1.0027)
    expect(Math.abs(s.flip_target.minutes_to_meridian + s.flip_target.hour_angle_h * 60 / 0.966)).toBeLessThan(0.04 * Math.abs(s.flip_target.minutes_to_meridian) + 0.5) // the topocentric Moon's rate changes through the day: a few per cent over hours
    // Other: nothing is followed
    await setProfile(page, 'other')
    await expect.poll(async () => (await status(page)).flip_target).toBeNull()
    expect((await status(page)).target).toBeNull()
  })

  test('the Planet profile follows the planet last gone to; the words and the radius are the Moon\'s and the planet\'s own', async ({ page }) => {
    await put(page, '/site', { latitude: 29.5, longitude: -96 })
    await setProfile(page, 'planet')
    await expect.poll(async () => (await status(page)).sky_targets?.length).toBeGreaterThan(0)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await page.getByText(/Meridian flip/i).first().click()
    expect((await post(page, '/mount/goto', { target: 'jupiter', confirm: true, allow_below_horizon: true })).ok()).toBe(true)
    await expect.poll(async () => (await status(page)).flip_target?.id, { timeout: 10_000 }).toBe('jupiter')
    await expect(page.getByText('Go to a planet once (Aim tab)')).toHaveCount(0) // the planet is known: the flip is not greyed
    expect((await status(page)).flip_target.rate).toBe('sidereal')
    await expect(page.getByText(/The Jupiter (crosses|crossed) the meridian/)).toBeVisible()
    // expected size: set the optics and compare the arcseconds
    await put(page, '/optics', { focal_length_mm: 1000, focal_multiplier: 1, pixel_size_um: 3.76, binning: 1 })
    await expect.poll(async () => (await status(page)).optics.target_radius_arcsec).toBeLessThan(30)
    await setProfile(page, 'moon')
    await expect.poll(async () => (await status(page)).optics.target_radius_arcsec).toBeGreaterThan(880)
    const o = (await status(page)).optics
    expect(o.expected_radius_px).toBeCloseTo(o.target_radius_arcsec / o.scale_arcsec_per_px, 3)
    await setProfile(page, 'sun_ha')
    await expect.poll(async () => (await status(page)).optics.target_radius_arcsec).toBeCloseTo((await status(page)).optics.solar_radius_arcsec, 3)
  })

  test('the Sun detector does not run for Other, and the engine says Moon where it speaks', async ({ page }) => {
    await expect.poll(async () => (await status(page)).sun, { timeout: 10_000 }).not.toBeNull()
    await setProfile(page, 'other')
    await expect.poll(async () => (await status(page)).sun, { timeout: 10_000 }).toBeNull()
    await setProfile(page, 'sun_ha')
    await expect.poll(async () => (await status(page)).sun, { timeout: 10_000 }).not.toBeNull()
  })

  test('a recording with no name is named after the Moon or the planet; the Sun profile adds nothing', async ({ page }) => {
    const fs = await import('node:fs')
    const names = () => {
      const out: string[] = []
      const walk = (d: string) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { out.push(e.name); if (e.isDirectory()) walk(path.join(d, e.name)) } }
      walk(path.resolve('.e2e-data/data'))
      return out
    }
    await setProfile(page, 'moon')
    await expect.poll(async () => (await post(page, '/capture/sequence', { frames: 6, format: 'ser' })).text(), { timeout: 10_000 }).toContain('buffer_frames')
    await expect.poll(async () => (await status(page)).capture.state, { timeout: 20_000 }).toBe('idle')
    await expect.poll(() => names().some((n) => /^Moon/.test(n) || /Moon/.test(n))).toBe(true)
  })
})

test.describe('use profiles, stage 3: a planet and a phased Moon on the simulated camera', () => {
  const setProfile = (page: Page, id: string) => put(page, '/profile', { id })
  const status = async (page: Page) => (await (await page.request.get('/api/status')).json())
  const control = (page: Page, id: string, value: number) => put(page, '/camera/control', { id, value })
  test.afterEach(async ({ page }) => {
    await post(page, '/tracking/stop')
    await control(page, 'sim_scene', 0); await control(page, 'sim_seeing', 0); await control(page, 'sim_zoom', 1); await control(page, 'exposure_us', 2000)
    await setProfile(page, 'sun_ha')
  })

  test('Planet centroid: off with its reason on the Sun profile, the default on the Planet profile, and it finds and follows the planet', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Track/ }).click()
    // not a planet profile: greyed, on the page, with the reason
    await expect(page.getByRole('radio', { name: 'Planet centroid' })).toBeDisabled()
    await expect(page.getByText(/it needs the Planet profile/)).toBeVisible()
    await post(page, '/mount/tracking', { enabled: true }) // the simulated sky drifts 15 px/s untracked
    await control(page, 'sim_scene', 3) // a new scene starts at the frame centre
    await control(page, 'sim_seeing', 2)
    await setProfile(page, 'planet')
    await expect(page.getByRole('radio', { name: 'Planet centroid' })).toBeEnabled()
    await expect(page.getByRole('radio', { name: 'Planet centroid' })).toBeChecked()
    await expect(page.getByRole('radio', { name: 'Disc edge' })).toBeDisabled() // there is no edge to fit
    // the engine finds the planet by itself (no Sun detector phantom), within a few pixels of the sim's planet at the frame centre
    await expect.poll(async () => { const s = (await status(page)).sun; return s ? Math.hypot(s.pos.x - 640, s.pos.y - 480) : 999 }, { timeout: 10_000 }).toBeLessThan(10)
    const sun = (await status(page)).sun
    expect(sun.radius).toBeLessThan(40)
    await page.waitForTimeout(800) // the engine keeps a frame for starting a tracker every half second: make sure it is one of the planet
    // the click is repeated while nothing is tracked: the engine starts a tracker from the frame it kept, and right after another test's cleanup it may not have one yet
    await expect.poll(async () => {
      const mode = (await status(page)).tracking?.mode
      if (!mode) await page.getByRole('button', { name: 'Start tracking' }).click({ timeout: 2000 }).catch(() => {})
      return mode
    }, { timeout: 15_000 }).toBe('planet')
    await page.waitForTimeout(2500) // under 2 px of seeing it is followed, not lost
    const t = (await status(page)).tracking
    expect(t.lost).toBe(false)
    expect(Math.hypot(t.x - 640, t.y - 480)).toBeLessThan(10)
  })

  test('the Moon scene has a phase, and the planet profile judges clipping by the brightest part', async ({ page }) => {
    await post(page, '/mount/tracking', { enabled: true })
    await control(page, 'sim_scene', 2)
    await control(page, 'sim_phase', 0.5)
    await setProfile(page, 'moon')
    await expect.poll(async () => (await status(page)).sun?.radius ?? 0, { timeout: 10_000 }).toBeGreaterThan(250)
    await control(page, 'sim_phase', 0.25)
    await expect.poll(async () => (await status(page)).sun?.radius ?? 999, { timeout: 10_000 }).toBeLessThan(250) // the lit part: the terminator is not the limb
    // the planet: the mean and the saturated fraction cannot see it; the peak can
    await control(page, 'sim_scene', 3)
    await setProfile(page, 'planet')
    await expect.poll(async () => (await status(page)).camera.peak, { timeout: 10_000 }).toBeGreaterThan(0.2)
    expect((await status(page)).camera.mean).toBeLessThan(0.05)
    await page.goto('/')
    await expect(page.locator('.chip', { hasText: 'planet at full scale' })).toHaveCount(0)
    await control(page, 'exposure_us', 20000)
    await expect.poll(async () => (await status(page)).camera.peak, { timeout: 10_000 }).toBeGreaterThanOrEqual(0.98)
    await expect(page.locator('.chip', { hasText: 'planet at full scale' })).toBeVisible()
    await page.getByRole('tab', { name: /^Camera/ }).click()
    await expect(page.getByRole('alert').filter({ hasText: /the planet\) is at/ })).toBeVisible()
  })
})

test.describe('optical setups: one dropdown, one Manage button, one dialog', () => {
  const setupsOf = async (page: Page) => (await (await page.request.get('/api/optics/setups')).json()) as { active: string | null; modified: boolean; setups: { name: string; profile: string | null; focal_length_mm: number | null; focal_multiplier: number; flat: string | null }[] }
  const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { profile: string; optics: { focal_length_mm: number | null; focal_multiplier: number; setup: { active: string | null; modified: boolean } } }
  const del = (page: Page, name: string) => page.request.delete(`/api/optics/setups/${encodeURIComponent(name)}`)
  const names = async (page: Page) => (await setupsOf(page)).setups.map((s) => s.name)
  test.beforeEach(async ({ page }) => { for (const s of (await setupsOf(page)).setups) await del(page, s.name) })
  test.afterEach(async ({ page }) => {
    for (const s of (await setupsOf(page)).setups) await del(page, s.name)
    await put(page, '/optics', { focal_length_mm: null, focal_multiplier: 1, pixel_size_um: null, binning: 1 })
    await put(page, '/profile', { id: 'sun_ha' })
  })
  const openOptics = async (page: Page) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^More/ }).click()
    await openMoreItem(page, 'Optical setup')
    return page.getByRole('combobox', { name: 'Optical setup', exact: true })
  }
  const manage = async (page: Page) => {
    await page.getByRole('button', { name: 'Manage…' }).click()
    const dlg = page.getByRole('dialog', { name: 'Optical setups' })
    await expect(dlg).toBeVisible()
    return dlg
  }
  const seed = async (page: Page) => {
    await put(page, '/optics', { focal_length_mm: 400, focal_multiplier: 2, pixel_size_um: null, binning: 1 })
    await put(page, '/profile', { id: 'sun_ha' })
    await put(page, '/optics/setups/Lunt', { aperture_mm: 50 })
    await put(page, '/optics/setups/C11', { profile: 'moon', focal_length_mm: 2800, focal_multiplier: 0.63, activate: false })
  }

  test('applying a setup is refused while recording; the dropdown is greyed with the reason, and works afterwards', async ({ page }) => {
    expect((await put(page, '/optics/setups/Train', {})).ok()).toBe(true)
    await expect.poll(async () => (await post(page, '/capture/sequence', { name: 'setupguard', frames: 60, format: 'ser' })).ok(), { timeout: 10_000 }).toBe(true)
    const r = await post(page, '/optics/setups/Train/apply', {})
    expect(r.status()).toBe(400)
    expect(await r.text()).toContain('stop the recording first')
    const sel = await openOptics(page)
    await expect(sel).toBeDisabled()
    const why = await sel.getAttribute('aria-describedby')
    expect(why).toBeTruthy()
    await expect(page.locator(`[id="${why}"]`)).toContainText('Off while a recording runs')
    await post(page, '/capture/stop')
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { capture: { state: string } }).capture.state, { timeout: 20_000 }).toBe('idle')
    await expect(sel).toBeEnabled()
    expect((await post(page, '/optics/setups/Train/apply', {})).ok()).toBe(true)
  })

  test('the API: nothing exists at first; save from the current optics; validate; unique names; rename in place; 404 for an unknown name', async ({ page }) => {
    expect((await setupsOf(page)).setups).toEqual([])
    await put(page, '/optics', { focal_length_mm: 400, focal_multiplier: 2, pixel_size_um: null, binning: 1 })
    expect((await put(page, '/optics/setups/Lunt%20%2B%20Barlow', {})).ok()).toBe(true)
    let l = await setupsOf(page)
    expect(l.active).toBe('Lunt + Barlow'); expect(l.modified).toBe(false)
    expect(l.setups[0]).toMatchObject({ name: 'Lunt + Barlow', profile: 'sun_ha', focal_length_mm: 400, focal_multiplier: 2 })
    expect((await put(page, '/optics/setups/bad', { profile: 'comet' })).status()).toBe(400)
    expect((await put(page, '/optics/setups/bad', { focal_length_mm: 5 })).status()).toBe(400)
    expect((await put(page, `/optics/setups/${'x'.repeat(41)}`, {})).status()).toBe(400)
    expect((await put(page, '/optics/setups/Lunt%20%2B%20Barlow', { notes: 'again' })).ok()).toBe(true)
    expect((await setupsOf(page)).setups).toHaveLength(1)
    // rename keeps the place and the active name
    await put(page, '/optics/setups/Second', { activate: false })
    expect((await put(page, '/optics/setups/Lunt%20%2B%20Barlow', { rename_to: 'Lunt' })).ok()).toBe(true)
    l = await setupsOf(page)
    expect(l.setups.map((s) => s.name)).toEqual(['Lunt', 'Second']); expect(l.active).toBe('Lunt')
    expect((await put(page, '/optics/setups/Second', { rename_to: 'Lunt' })).status()).toBe(400)
    expect((await put(page, '/optics/setups/ghost', { rename_to: 'Z' })).status()).toBe(404)
    expect((await post(page, '/optics/setups/nope/apply')).status()).toBe(404)
    expect((await del(page, 'nope')).status()).toBe(404)
    expect((await status(page)).optics.setup).toEqual({ active: 'Lunt', modified: false })
  })

  test('applying a setup sets the optics and switches to its profile; a missing flat is reported, not fatal; modified shows', async ({ page }) => {
    await put(page, '/optics', { focal_length_mm: 400, focal_multiplier: 2, pixel_size_um: null, binning: 1 })
    await put(page, '/profile', { id: 'sun_ha' })
    await put(page, '/optics/setups/Lunt', { flat: 'flats/not-there.png', aperture_mm: 50 })
    await put(page, '/optics/setups/C11', { profile: 'moon', focal_length_mm: 2800, focal_multiplier: 0.63, activate: false })
    const r = await (await post(page, '/optics/setups/C11/apply')).json()
    expect(r.after.profile).toBe('moon'); expect(r.before.profile).toBe('sun_ha')
    expect(r.after.focal_length_mm).toBe(2800)
    let s = await status(page)
    expect(s.profile).toBe('moon'); expect(s.optics.focal_multiplier).toBe(0.63); expect(s.optics.setup).toEqual({ active: 'C11', modified: false })
    const back = await (await post(page, '/optics/setups/Lunt/apply')).json()
    expect(back.not_restored[0]).toMatchObject({ what: 'flat', name: 'flats/not-there.png' })
    s = await status(page)
    expect(s.profile).toBe('sun_ha'); expect(s.optics.setup.modified).toBe(false)
    await put(page, '/profile', { id: 'planet' })
    await expect.poll(async () => (await status(page)).optics.setup.modified).toBe(true)
    await post(page, '/optics/setups/Lunt/apply')
    await put(page, '/optics', { focal_length_mm: 500, focal_multiplier: 2, pixel_size_um: null, binning: 1 })
    await expect.poll(async () => (await status(page)).optics.setup.modified).toBe(true)
  })

  test('choosing a setup applies it at once, says what changed in one line, and the profile follows', async ({ page }) => {
    await seed(page)
    const sel = await openOptics(page)
    await expect(sel).toHaveValue('Lunt')
    await sel.selectOption('C11')
    const line = page.getByRole('status').filter({ hasText: /“C11” applied/ })
    await expect(line).toContainText('1764 mm')
    await expect(line).toContainText('″/px')
    await expect(line).toContainText('Moon')
    expect((await status(page)).profile).toBe('moon')
    expect((await status(page)).optics.setup).toEqual({ active: 'C11', modified: false })
    await expect(page.getByLabel('In use', { exact: true })).toContainText('1764 mm (2800 × 0.63)')
    await expect(page.getByLabel('In use', { exact: true })).toContainText('Moon')
    // the page has one dropdown and one button for this, nothing else
    await expect(page.getByRole('button', { name: 'Manage…' })).toHaveCount(1)
  })

  test('optics that match no saved setup show as Custom (not saved), first in the list', async ({ page }) => {
    await seed(page)
    await put(page, '/optics', { focal_length_mm: 1000, focal_multiplier: 1, pixel_size_um: null, binning: 1 })
    await expect.poll(async () => (await status(page)).optics.setup.active).toBe('Lunt') // still the named one, now modified
    await del(page, 'Lunt')
    await expect.poll(async () => (await status(page)).optics.setup.active).toBe(null)
    const sel = await openOptics(page)
    await expect(sel).toHaveValue('')
    expect(await sel.locator('option').first().innerText()).toBe('Custom (not saved)')
    await expect(sel.locator('option')).toHaveCount(2)
  })

  test('a changed setup shows (modified) and one Revert', async ({ page }) => {
    await seed(page)
    const sel = await openOptics(page)
    await put(page, '/profile', { id: 'planet' })
    await expect(sel.locator('option:checked')).toHaveText('Lunt (modified)')
    const revert = page.getByRole('button', { name: 'Revert' })
    await expect(revert).toHaveCount(1)
    expect((await revert.boundingBox())!.height).toBeGreaterThanOrEqual(43.5)
    await revert.click()
    await expect.poll(async () => (await status(page)).profile).toBe('sun_ha')
    await expect(revert).toHaveCount(0)
    await expect(sel.locator('option:checked')).toHaveText('Lunt')
  })

  test('the page has no form: no Apply, Update, Save, Duplicate or Delete, no focal length fields', async ({ page }) => {
    await seed(page)
    await openOptics(page)
    for (const n of [/^Apply/, /^Update/, /^Save/, /Duplicate/, /Delete/, 'Use these values', 'Revert']) await expect(page.getByRole('button', { name: n })).toHaveCount(0)
    await expect(page.getByLabel('Focal length (mm)')).toHaveCount(0)
    await expect(page.getByLabel('Name for a new optical setup')).toHaveCount(0)
    await expect(page.locator('.panel h2.subhead').filter({ hasText: /Saved optical setups|Values in use/ })).toHaveCount(0)
  })

  test('Manage opens a real modal: labelled, focus trapped, background inert, Escape closes, focus returns', async ({ page }) => {
    await seed(page)
    await openOptics(page)
    const opener = page.getByRole('button', { name: 'Manage…' })
    await opener.focus()
    await opener.click()
    const dlg = page.getByRole('dialog', { name: 'Optical setups' })
    await expect(dlg).toBeVisible()
    await expect(dlg).toHaveAttribute('aria-modal', 'true')
    await expect(page.locator('main.panel')).toHaveAttribute('inert', '')
    const close = dlg.getByRole('button', { name: /^Close/ })
    await expect(close).toBeFocused()
    const box = (await close.boundingBox())!
    expect(box.width).toBeGreaterThanOrEqual(43.5); expect(box.height).toBeGreaterThanOrEqual(43.5)
    for (let i = 0; i < 25; i++) {
      await page.keyboard.press('Tab')
      expect(await page.evaluate(() => !!document.activeElement?.closest('.modal-panel')), `Tab ${i} stayed in the dialog`).toBe(true)
    }
    for (let i = 0; i < 25; i++) {
      await page.keyboard.press('Shift+Tab')
      expect(await page.evaluate(() => !!document.activeElement?.closest('.modal-panel')), `Shift+Tab ${i} stayed in the dialog`).toBe(true)
    }
    await page.keyboard.press('Escape')
    await expect(dlg).toHaveCount(0)
    await expect(page.locator('main.panel')).not.toHaveAttribute('inert', '')
    await expect(opener).toBeFocused()
    // the close button closes too
    await opener.click()
    await page.getByRole('dialog', { name: 'Optical setups' }).getByRole('button', { name: /^Close/ }).click()
    await expect(dlg).toHaveCount(0)
    await expect(opener).toBeFocused()
  })

  test('the list shows name, values, profile and the one in use; the Camera tab line opens the same dialog', async ({ page }) => {
    await seed(page)
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    const line = page.getByRole('button', { name: /Optical setup, in use: Lunt/ })
    await expect(line).toContainText('In use: Lunt')
    await expect(line).toContainText('″/px')
    expect((await line.boundingBox())!.height).toBeGreaterThanOrEqual(43.5)
    await line.click()
    const dlg = page.getByRole('dialog', { name: 'Optical setups' })
    await expect(dlg).toBeVisible()
    const rows = dlg.locator('.setup-row')
    await expect(rows).toHaveCount(2)
    await expect(rows.nth(0)).toContainText('Lunt')
    await expect(rows.nth(0)).toContainText('In use')
    await expect(rows.nth(0)).toContainText('800 mm (400 × 2) · f/16 · Sun, H-alpha')
    await expect(rows.nth(1)).toContainText('1764 mm (2800 × 0.63) · Moon')
    await expect(rows.nth(1)).not.toContainText('In use')
    await page.keyboard.press('Escape')
    await expect(line).toBeFocused()
  })

  test('New setup starts from the optics in use, refuses bad input inline, and Save and use applies it', async ({ page }) => {
    await put(page, '/optics', { focal_length_mm: 400, focal_multiplier: 2, pixel_size_um: null, binning: 1 })
    await put(page, '/optics/setups/Taken', { activate: false })
    await openOptics(page)
    const dlg = await manage(page)
    await dlg.getByRole('button', { name: 'New setup…' }).click()
    await expect(dlg.getByLabel('Focal length (mm)')).toHaveValue('400')
    await expect(dlg.getByLabel('Barlow or reducer (×)')).toHaveValue('2')
    await expect(dlg.getByLabel('Profile for this setup')).toHaveValue('sun_ha')
    await expect(dlg.getByLabel('Include the current flat and dark')).toBeChecked()
    await expect(dlg.locator('.setup-calc')).toContainText('800 mm effective')
    await dlg.getByLabel('Aperture (mm)').fill('50')
    await expect(dlg.locator('.fratio')).toHaveText('f/16')
    // errors are on the screen, in words, next to the field
    await dlg.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(dlg.getByText('Give the setup a name.')).toBeVisible()
    await dlg.getByLabel('Name', { exact: true }).fill('x'.repeat(41))
    await expect(dlg.getByText('at most 40 characters')).toBeVisible()
    await dlg.getByLabel('Name', { exact: true }).fill('a/b')
    await expect(dlg.getByText('cannot contain a slash')).toBeVisible()
    await dlg.getByLabel('Name', { exact: true }).fill('Taken')
    await expect(dlg.getByText('There is already an optical setup called “Taken”.')).toBeVisible()
    await dlg.getByLabel('Name', { exact: true }).fill('Custom')
    await dlg.getByLabel('Focal length (mm)').fill('5')
    await expect(dlg.getByText('10 to 20000 mm')).toBeVisible()
    await dlg.getByLabel('Focal length (mm)').fill('400')
    await dlg.getByLabel('Barlow or reducer (×)').fill('11')
    await expect(dlg.getByText('0.2 to 10')).toBeVisible()
    await dlg.getByLabel('Barlow or reducer (×)').fill('2')
    await dlg.getByRole('button', { name: 'Save', exact: true }).click() // errors gone: saved
    await expect(dlg.getByRole('status')).toContainText('Saved “Custom”')
    expect(await names(page)).toContain('Custom')
    // Save and use for another one with other optics
    await dlg.getByRole('button', { name: 'New setup…' }).click()
    await dlg.getByLabel('Name', { exact: true }).fill('C11')
    await dlg.getByLabel('Focal length (mm)').fill('2800')
    await dlg.getByLabel('Barlow or reducer (×)').fill('0.63')
    await dlg.getByLabel('Profile for this setup').selectOption('moon')
    await dlg.getByRole('button', { name: 'Save and use' }).click()
    await expect(dlg.getByRole('status')).toContainText('Saved “C11” and in use')
    await expect.poll(async () => (await status(page)).optics.setup.active).toBe('C11')
    expect((await status(page)).profile).toBe('moon')
    expect((await status(page)).optics.focal_length_mm).toBe(2800)
  })

  test('Edit changes a setup, renames it in place, and applies the new values when it is the one in use', async ({ page }) => {
    await seed(page)
    await openOptics(page)
    const dlg = await manage(page)
    await dlg.getByRole('button', { name: 'Edit “Lunt”' }).click()
    await expect(dlg.getByLabel('Name', { exact: true })).toHaveValue('Lunt')
    await expect(dlg.getByLabel('Aperture (mm)')).toHaveValue('50')
    await dlg.getByLabel('Name', { exact: true }).fill('Lunt 2')
    await dlg.getByLabel('Focal length (mm)').fill('500')
    await dlg.getByRole('button', { name: 'Save', exact: true }).click()
    await expect(dlg.getByRole('status')).toContainText('Saved “Lunt 2”')
    await expect.poll(async () => (await setupsOf(page)).setups.map((s) => s.name)).toEqual(['Lunt 2', 'C11'])
    const l = await setupsOf(page)
    expect(l.active).toBe('Lunt 2'); expect(l.modified).toBe(false)
    expect(l.setups[0].focal_length_mm).toBe(500)
    expect((await status(page)).optics.focal_length_mm).toBe(500) // the one in use is applied
    // another one: saved, not applied, active unchanged; a taken name is refused inline
    await dlg.getByRole('button', { name: 'Edit “C11”' }).click()
    await dlg.getByLabel('Name', { exact: true }).fill('Lunt 2')
    await expect(dlg.getByText('There is already')).toBeVisible()
    await dlg.getByLabel('Name', { exact: true }).fill('Moon train')
    await dlg.getByRole('button', { name: 'Save', exact: true }).click()
    await expect.poll(async () => await names(page)).toEqual(['Lunt 2', 'Moon train'])
    expect((await setupsOf(page)).active).toBe('Lunt 2')
    expect((await status(page)).profile).toBe('sun_ha')
    // Cancel goes back without saving
    await dlg.getByRole('button', { name: 'Edit “Moon train”' }).click()
    await dlg.getByLabel('Name', { exact: true }).fill('nope')
    await dlg.getByRole('button', { name: 'Cancel' }).click()
    await expect(dlg.locator('.setup-row')).toHaveCount(2)
    expect(await names(page)).toEqual(['Lunt 2', 'Moon train'])
  })

  test('Duplicate adds a copy; Delete asks inside the row, Cancel first, and forgets the setup', async ({ page }) => {
    await seed(page)
    await openOptics(page)
    const dlg = await manage(page)
    await dlg.getByRole('button', { name: 'Duplicate “C11”' }).click()
    await expect.poll(async () => await names(page)).toEqual(['Lunt', 'C11', 'C11 copy'])
    expect((await setupsOf(page)).active).toBe('Lunt')
    await expect(dlg.locator('.setup-row')).toHaveCount(3)
    const row = dlg.locator('.setup-row', { hasText: 'C11 copy' })
    await row.getByRole('button', { name: 'Delete “C11 copy”' }).click()
    const ask = row.getByRole('group', { name: 'Delete “C11 copy”?' })
    await expect(ask).toContainText('Delete “C11 copy”? Its values, profile, flat and dark names are forgotten.')
    expect(await ask.getByRole('button').allInnerTexts()).toEqual(['Cancel', 'Delete'])
    await expect(ask.getByRole('button', { name: 'Cancel' })).toBeFocused()
    await ask.getByRole('button', { name: 'Cancel' }).click()
    await expect(ask).toHaveCount(0)
    expect(await names(page)).toHaveLength(3)
    await row.getByRole('button', { name: 'Delete “C11 copy”' }).click()
    await ask.getByRole('button', { name: 'Delete', exact: true }).click()
    await expect.poll(async () => await names(page)).toEqual(['Lunt', 'C11'])
    await expect(dlg.locator('.setup-row')).toHaveCount(2)
  })

  for (const [w, h] of [[390, 844], [375, 667], [667, 375]] as const) {
    for (const theme of ['night', 'day']) {
      test(`the dialog fits ${w}x${h} in the ${theme} theme with a wide fallback font; header and buttons stay reachable`, async ({ page }) => {
        await seed(page)
        await put(page, '/ui', { key: 'ui.theme', value: theme })
        await page.setViewportSize({ width: w, height: h })
        await openOptics(page)
        await page.addStyleTag({ content: '* { font-family: Verdana, DejaVu Sans !important }' })
        expect(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1), 'page overflows').toBe(false)
        const dlg = await manage(page)
        const fits = async (what: string) => {
          const m = await page.evaluate(() => {
            const p = document.querySelector('.modal-panel')!.getBoundingClientRect()
            const over = [...document.querySelectorAll('.modal-panel *')].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > p.right + 1 || r.left < p.left - 1) }).length
            return { top: p.top, bottom: p.bottom, h: innerHeight, over, sw: document.querySelector('.modal-panel')!.scrollWidth - document.querySelector('.modal-panel')!.clientWidth }
          })
          expect(m.over, `${what}: elements outside the panel`).toBe(0)
          expect(m.sw, `${what}: horizontal scroll`).toBeLessThanOrEqual(1)
          expect(m.bottom, `${what}: panel inside the screen`).toBeLessThanOrEqual(m.h + 1)
          await expect(dlg.getByRole('button', { name: /^Close/ })).toBeInViewport()
        }
        await fits('list')
        await expect(dlg.getByRole('button', { name: 'New setup…' })).toBeInViewport()
        for (const b of await dlg.getByRole('button').all()) {
          const box = await b.boundingBox()
          if (box) expect(box.height, await b.innerText()).toBeGreaterThanOrEqual(43.5)
        }
        await dlg.getByRole('button', { name: 'New setup…' }).click()
        await fits('form')
        await dlg.getByRole('button', { name: 'Save', exact: true }).click() // the name error shows
        await fits('form with an error')
        for (const n of ['Cancel', 'Save']) await expect(dlg.getByRole('button', { name: n, exact: true })).toBeInViewport()
        await dlg.getByLabel('Notes').scrollIntoViewIfNeeded()
        await expect(dlg.getByLabel('Notes')).toBeInViewport()
        await expect(dlg.getByRole('button', { name: 'Save', exact: true })).toBeInViewport() // still in reach after scrolling
        await put(page, '/ui', { key: 'ui.theme', value: 'night' })
      })
    }
  }
})


test.describe('mount time and place (issue #104)', () => {
  test('differs -> note -> send -> matches -> note gone', async ({ page }) => {
    // the Pi's site, and a simulated mount that holds a clock 3 min 12 s ahead and a site 10 degrees away
    expect((await put(page, '/site', { latitude: 40, longitude: -105 })).ok()).toBe(true)
    expect((await post(page, '/debug/sim-mount-clock', { time_offset_s: 192, latitude_deg: 30, longitude_east_deg: -105 })).ok()).toBe(true)
    await put(page, '/mount/auto-site-time', { enabled: false })
    await page.goto('/')
    await page.getByRole('tab', { name: /^Camera/ }).click()
    // a difference that can be compared leads the notes chip with what it is and is drawn as a warning; Show on Aim opens the section
    const chip = page.locator('.chip.notes')
    await expect(chip).toBeVisible()
    await expect(chip).toContainText('Clock and place off')
    await expect(chip).toHaveClass(/warn/)
    expect((await chip.boundingBox())!.height).toBeGreaterThanOrEqual(43.5)
    await chip.click()
    const sheet = page.getByRole('region', { name: 'Notes' })
    await expect(sheet).toContainText('time and place differ')
    await sheet.getByRole('button', { name: 'Show on Aim' }).click()
    await expect(page.getByRole('tab', { name: /^Aim/ })).toHaveAttribute('aria-selected', 'true')
    const disc = page.locator('details.disc', { has: page.locator('.disc-title', { hasText: 'Mount time and place' }) })
    await expect(disc).toHaveAttribute('open', '')
    await expect(disc.locator('.disc-sum')).toContainText(/time differs by 3 min (11|12|13) s · place differs by 1110 km/) // the mount's clock is whole seconds
    await expect(disc).toContainText("Go to sends the computer's site and time")
    await expect(disc.locator('.clocktable')).toContainText('30.000° N')
    await expect(disc.locator('.clocktable')).toContainText('40.000° N')
    expect(await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)).toBe(false)
    const send = disc.getByRole('button', { name: 'Send site and time to the mount' })
    await expect(send).toBeEnabled()
    expect((await send.boundingBox())!.height).toBeGreaterThanOrEqual(43.5)
    await send.click()
    await expect(disc.locator('.disc-sum')).toContainText('time matches · place matches')
    await expect(page.locator('.chip.notes')).toHaveCount(0)
    const st = (await (await page.request.get('/api/status')).json()).mount.site_time
    expect(st.ok).toBe(true)
    expect(Math.abs(st.time_diff_s)).toBeLessThan(5)
    expect(st.place_diff_deg).toBeLessThan(0.05)
    await put(page, '/mount/auto-site-time', { enabled: true })
  })

  test('the API: sync needs no confirmation, and is refused without a mount', async ({ page }) => {
    await put(page, '/site', { latitude: 40, longitude: -105 })
    expect((await post(page, '/mount/sync-site-time')).ok()).toBe(true)
    const st = (await (await page.request.get('/api/status')).json()).mount.site_time
    expect(st.ok).toBe(true)
    expect(st.read_at_unix).toBeGreaterThan(1_700_000_000)
    await post(page, '/mount/disconnect')
    expect((await post(page, '/mount/sync-site-time')).status()).toBe(400)
  })
})

test('the automatic site and time sync on connecting is a saved setting, on by default', async ({ page }) => {
  const flag = async () => ((await (await page.request.get('/api/status')).json()) as { mount: { auto_sync_site_time: boolean } }).mount.auto_sync_site_time
  expect(await flag()).toBe(true)
  expect((await put(page, '/mount/auto-site-time', { enabled: false })).ok()).toBe(true)
  await expect.poll(flag).toBe(false)
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByText('Mount time and place', { exact: false }).first().click()
  await expect(page.getByRole('switch', { name: 'Send them by themselves when connecting' })).not.toBeChecked()
  await page.getByRole('switch', { name: 'Send them by themselves when connecting' }).click()
  await expect.poll(flag).toBe(true)
})

test('More is rows only: no What is set card, this session first, then Setup, and a line that points at Settings', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^More/ }).click()
  await expect(page.getByRole('region', { name: 'What is set' })).toHaveCount(0)
  await expect(page.getByTestId('more-box-hint')).toContainText('in Settings')
  const heads = page.locator('h2.more-group')
  await expect(heads).toHaveText(['This session', 'Setup'])
  const sum = page.locator('details.disc > summary', { has: page.locator('.disc-title', { hasText: /^Optical setup$/ }) })
  await sum.click()
  await expect(sum.locator('xpath=..')).toHaveJSProperty('open', true)
})

test('the Set up N of 5 strip and pill are gone on every tab, on a phone and at 320 px, and nothing is stored for them', async ({ page }) => {
  for (const [w, h] of [[320, 640], [1280, 800]] as const) {
    await page.setViewportSize({ width: w, height: h })
    await page.goto('/')
    for (const t of [/^Camera/, /^Focus/, /^Aim/, /^Track/, /^Record/, /^More/]) {
      await page.getByRole('tab', { name: t }).click()
      await expect(page.locator('.setup-strip, .setup-pill')).toHaveCount(0)
      await expect(page.getByRole('navigation', { name: 'First session set up' })).toHaveCount(0)
      await expect(page.getByRole('button', { name: /^Set up \d of 5/ })).toHaveCount(0)
      await expect(page.getByText(/Set up \d of 5/)).toHaveCount(0)
    }
  }
})

test('the Record tab opens with what Start will record and one row per decision, each opening a sheet with only its fields; idle, it fits a tablet without scrolling', async ({ page }) => {
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await expect(page.locator('.rec-summary')).toContainText('Start will record:')
  for (const t of ['What to record', 'How much and how often', 'After each burst', 'Saving to', 'Advanced', 'Single frame, prominence pair']) await expect(page.locator('.rec-row', { hasText: t })).toBeVisible()
  // no field of the form is on the tab itself
  await expect(page.getByRole('tabpanel').getByLabel('Frames', { exact: true })).toHaveCount(0)
  // the rows settle after the fonts and the first status arrive: poll, and say how much it overflowed by
  await expect.poll(() => page.getByRole('tabpanel').evaluate((e) => e.scrollHeight - e.clientHeight - 1 <= 0 ? 'fits' : `overflows by ${e.scrollHeight - e.clientHeight} px`), { timeout: 5000 }).toBe('fits')
  await openRow(page, 'How much and how often')
  const dlg = page.getByRole('dialog', { name: 'How much and how often' })
  await expect(dlg.getByLabel(/Repeat every/)).toBeVisible()
  await expect(dlg.getByRole('radio', { name: 'Sequence' })).toHaveCount(0) // only this decision's fields
  await page.keyboard.press('Escape')
  await expect(dlg).toHaveCount(0)
  await openRow(page, 'Single frame, prominence pair')
  await expect(page.getByRole('button', { name: /Snap a single frame/ })).toBeVisible()
  await doneSheet(page)
})

test('More has two groups (This session, Setup) and no row for what moved to Settings; Advanced is a Settings page; Display is a card on the picture', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^More/ }).click()
  for (const g of ['Setup', 'This session']) await expect(page.getByRole('heading', { name: g })).toBeVisible()
  for (const g of ['Computer', 'Help and records']) await expect(page.getByRole('heading', { name: g })).toHaveCount(0)
  const titles = page.locator('details.disc > summary .disc-title')
  await expect(titles.filter({ hasText: /^Display$/ })).toHaveCount(0)
  for (const t of ['Advanced', 'Logs and folder names', 'Site and clock', 'Storage', 'Power and computer', 'Send diagnostics', 'Guides and glossary', 'Language', 'About']) await expect(titles.filter({ hasText: new RegExp(`^${t}$`) }), t).toHaveCount(0)
  for (const t of ['Optical setup', 'Stacking', 'Plate solving', 'Eclipse', 'Sequences']) await expect(titles.filter({ hasText: new RegExp(`^${t}$`) }), t).toHaveCount(1)
  await openSettings(page, 'advanced')
  for (const t of ['RAM buffer', 'Startup']) await expect(page.getByRole('heading', { name: t })).toBeVisible()
  await expect(page.getByLabel('RAM buffer in MB')).toBeVisible()
  await page.keyboard.press('Escape')
  // the picture's Display button opens a card with the settings
  await (await tool(page, page.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Display' }))).click()
  await expect(page.getByTestId('display-card').getByRole('switch', { name: 'Auto-stretch' })).toBeVisible()
})

test('a drive too slow for the plan is a message in the status bar (not a sentence in the plan), dismissed until it changes, only on the Record tab', async ({ page }) => {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); s.capture.drive_mb_s = 1; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  await page.goto('/')
  await page.evaluate(() => localStorage.removeItem('rf.msgGone'))
  await page.reload()
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).camera?.fps ?? 0, { timeout: 10_000 }).toBeGreaterThan(1)
  await page.getByRole('tab', { name: /^Record/ }).click()
  await openRow(page, 'What to record')
  await page.getByRole('radio', { name: 'Sequence' }).check()
  await doneSheet(page)
  await openRow(page, 'How much and how often')
  await page.getByLabel('Frames', { exact: true }).fill('200000')
  await doneSheet(page)
  const bar = page.locator('.sbar')
  await expect(bar).toContainText(/Drive too slow: buffer full after/)
  expect((await bar.locator('.sbar-btn span').first().innerText()).length).toBeLessThan(46)
  await expect(page.locator('.rec-summary')).not.toContainText('buffer full after') // the plan line keeps only a short clause
  await bar.locator('.sbar-btn').click()
  await expect(page.locator('.sbar-pop')).toContainText('Never lose frames')
  await bar.locator('.sbar-btn').click()
  // it is about planning: gone on the other tabs
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(bar).not.toContainText('Drive too slow')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await expect(bar).toContainText('Drive too slow')
  await bar.getByRole('button', { name: 'Dismiss' }).click()
  await expect(bar).not.toContainText('Drive too slow')
  // a fitting plan: the message ends
  await openRow(page, 'How much and how often')
  await page.getByLabel('Frames', { exact: true }).fill('10')
  await doneSheet(page)
  await expect(bar).not.toContainText('Drive too slow')
})
