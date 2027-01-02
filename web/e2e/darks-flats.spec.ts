import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The sheet "Darks and flats": a line of three boxes (Flat, Flat dark, Dark) with Take new, Choose and Skip (docs/project/darks-flats-guided-proposal-2026-12-15.md).
// On the simulators. Each test uses a gain that nothing in the library was taken at, so what it sees does not depend on the tests before it, and puts everything back.

const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const control = async (page: Page, id: string) => ((await status(page)).camera.controls as { id: string; value: number }[]).find((c) => c.id === id)!.value

const resetPlan = async (page: Page) => { for (const kind of ['dark', 'flat', 'flat_dark']) await put(page, '/calibration/plan', { kind, choice: 'default' }) }

let gain0 = 0
test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  gain0 = await control(page, 'gain')
  // what the line remembers (what fitted before) is kept on the box, and so is the plan (Choose and Skip): start from nothing
  await put(page, '/ui', { key: 'calibration.ready', value: {} })
  await put(page, '/ui', { key: 'capture.dark_frames', value: null })
  // a recording with lanes on the Record tab turns the Dark step into the lane list (lane-darks.spec.ts): these tests are of one exposure
  await put(page, '/ui', { key: 'capture.kind', value: 'plain' })
  await resetPlan(page)
})
test.afterEach(async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: gain0 })
  await put(page, '/ui', { key: 'calibration.ready', value: {} })
  await resetPlan(page)
  await put(page, '/ui', { key: 'capture.dark_frames', value: null })
  await stopCapture(page)
  const files = (await (await page.request.get('/api/files')).json()) as { files?: { path: string }[] }
  for (const f of files.files ?? []) if (f.path.includes('dfrec')) await page.request.delete(`/api/files/${f.path}`)
})

/** A gain that no master of the library was taken at (the library is shared by every test and both projects, and the matcher counts gains within 1 percent as one), so what a test sees never depends on the tests before it. */
async function freeGain(page: Page, avoid: number[] = []): Promise<number> {
  const files = ((await (await page.request.get('/api/calibration')).json()).files ?? []) as { settings: { gain: number | null } }[]
  const taken = [...files.map((f) => f.settings.gain).filter((g): g is number => g != null), ...avoid]
  for (let g = 400; g >= 20; g -= 7) if (!taken.some((x) => Math.abs(x - g) <= 0.03 * Math.max(x, g))) return g
  throw new Error('no free gain')
}
const step = (page: Page, kind: 'flat' | 'flat_dark' | 'dark') => page.locator(`[data-step="${kind}"]`)
async function openFromRecord(page: Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.locator('.rec-row', { hasText: 'Darks and flats' }).click()
  const dlg = page.getByRole('dialog', { name: 'Darks and flats' })
  await expect(dlg).toBeVisible()
  return dlg
}

test('the Record tab has a Darks and flats row that opens the three boxes in the order you do them', async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  const dlg = await openFromRecord(page)
  const names = await dlg.locator('.cb-main').evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')))
  expect(names).toEqual([expect.stringMatching(/^Step 1: Flat, /), expect.stringMatching(/^Step 2: Flat dark, /), expect.stringMatching(/^Step 3: Dark, /)])
  // nothing was taken at this gain: the flat and the dark are to do, the flat dark waits for the flat, and the sentence says what the next recording gets
  await expect(step(page, 'dark')).toHaveAttribute('data-state', 'todo')
  await expect(step(page, 'flat')).toHaveAttribute('data-state', 'todo')
  await expect(step(page, 'flat_dark')).toHaveAttribute('data-state', 'after_flat')
  await expect(dlg.getByTestId('calline-summary')).toHaveText('The next recording gets no dark and no flat.')
  await expect(step(page, 'flat_dark')).toContainText('Take or choose a flat first.')
  await expect(step(page, 'flat_dark').getByRole('button', { name: 'Take new' })).toBeDisabled()
  // the row says the same in a few words
  await dlg.getByRole('button', { name: 'Done' }).click()
  await expect(dlg).toHaveCount(0)
  await expect(page.locator('.rec-row', { hasText: 'Darks and flats' })).toContainText('Dark and flat to take')
})

test('Camera tab > Manage opens the same sheet, whose Library button opens the old library level', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await page.locator('[data-tour="flats-darks"]').getByRole('button', { name: 'Manage' }).click()
  await expect(page.getByRole('dialog', { name: 'Darks and flats' })).toBeVisible()
  await page.getByTestId('calline-library').click()
  const lib = page.getByRole('dialog', { name: 'Flats and darks' })
  await expect(lib.getByText('Automatic: newest flat that fits')).toBeVisible()
  await lib.getByRole('button', { name: 'Back to the steps' }).click()
  await expect(page.getByRole('dialog', { name: 'Darks and flats' })).toBeVisible()
})

test('Skip says what it costs, makes the flat dark not needed, and Change undoes it', async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  const dlg = await openFromRecord(page)
  await step(page, 'flat').getByRole('button', { name: 'Skip' }).click()
  await expect(step(page, 'flat')).toHaveAttribute('data-state', 'skipped')
  // Skip is the plan on the box: the recorder and the stacker obey it
  await expect.poll(async () => (await (await page.request.get('/api/calibration')).json()).plan.flat).toBe('skip')
  await expect(step(page, 'flat')).toContainText('Skipped: stacks keep dust shadows and vignetting.')
  await expect(step(page, 'flat')).toContainText('Recordings stay raw')
  await expect(step(page, 'flat_dark')).toHaveAttribute('data-state', 'not_needed')
  await expect(step(page, 'flat_dark')).toContainText('Not needed: no flat is used.')
  await step(page, 'flat').getByRole('button', { name: 'Change' }).click()
  await expect(step(page, 'flat')).toHaveAttribute('data-state', 'todo')
  await expect.poll(async () => (await (await page.request.get('/api/calibration')).json()).plan.flat).toBe('auto')
  await expect(step(page, 'flat_dark')).toHaveAttribute('data-state', 'after_flat')
  await expect(dlg).toBeVisible()
})

test('Choose explains what fits and what does not, what does not fit cannot be chosen', async ({ page }) => {
  // a dark at another gain is in the library after this: it does not fit these settings and says why (gains within 1 percent count as the same, so they are far apart)
  const g1 = await freeGain(page)
  const g2 = await freeGain(page, [g1])
  await put(page, '/camera/control', { id: 'gain', value: g1 })
  await post(page, '/capture/darks', { frames: 3 })
  await expect.poll(async () => (await (await page.request.get('/api/calibration')).json()).files.some((f: { kind: string; settings: { gain: number } }) => f.kind === 'dark' && f.settings.gain === g1), { timeout: 60_000 }).toBe(true)
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 60_000 }).toBe('idle')
  await put(page, '/camera/control', { id: 'gain', value: g2 })
  const dlg = await openFromRecord(page)
  const dark = step(page, 'dark')
  await expect(dark).toHaveAttribute('data-state', 'todo')
  await dark.getByRole('button', { name: 'Choose' }).click()
  const panel = dlg.getByTestId('choose-dark')
  await expect(panel.getByRole('radio', { name: /Automatic: the best fit/ })).toHaveAttribute('aria-checked', 'true')
  await expect(panel).toContainText('Nothing fits today: the recorder will use none.')
  await expect(panel.getByRole('heading', { name: /^Does not fit \(\d+\)$/ })).toBeVisible()
  const off = panel.locator('.cb-opt.off', { hasText: 'Differs: gain' }).first()
  await expect(off).toHaveAttribute('aria-disabled', 'true')
  await expect(off).toContainText('Differs: gain')
  await expect(off).toContainText('A master that differs is never applied.')
  await off.click({ force: true })
  expect((await (await page.request.get('/api/calibration')).json()).plan.dark, 'a master that does not fit is not selectable').toBe('auto')
  await panel.getByRole('button', { name: 'Back' }).click()
  await expect(panel).toHaveCount(0)
})

test('Choose pins a master that the recorder applies only while it fits; Skip makes it apply none', async ({ page }) => {
  const g1 = await freeGain(page)
  const g2 = await freeGain(page, [g1])
  await put(page, '/camera/control', { id: 'gain', value: g1 })
  await post(page, '/capture/darks', { frames: 3 })
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 60_000 }).toBe('idle')
  const lib = async () => (await page.request.get('/api/calibration')).json()
  await expect.poll(async () => (await lib()).dark.file, { timeout: 30_000 }).not.toBeNull()
  const made = (await lib()).dark.file as string
  const dlg = await openFromRecord(page)
  const dark = step(page, 'dark')
  await expect(dark).toHaveAttribute('data-state', 'ready')
  // Choose the master that fits: the plan names it and the step says it was chosen
  await dark.getByRole('button', { name: 'Choose' }).click()
  await dlg.getByTestId('choose-dark').locator('.cb-opt:not(.auto):not(.off)').first().click()
  await expect(dark).toHaveAttribute('data-state', 'chosen')
  await expect(dark).toContainText('Chosen by you')
  expect((await lib()).plan.dark).toEqual({ file: made })
  // Skip: the recorder applies none, and says why in the library
  await dark.getByRole('button', { name: 'Skip' }).click()
  await expect(dark).toHaveAttribute('data-state', 'skipped')
  await expect.poll(async () => (await lib()).dark.match).toBe('skipped')
  expect((await lib()).dark.file).toBeNull()
  await dark.getByRole('button', { name: 'Change' }).click()
  await expect(dark).toHaveAttribute('data-state', 'ready')
  // chosen again, then the gain moves: the chosen master no longer fits, so NOTHING is applied (never another one) and it can be put back
  await dark.getByRole('button', { name: 'Choose' }).click()
  await dlg.getByTestId('choose-dark').locator('.cb-opt:not(.auto):not(.off)').first().click()
  await expect(dark).toHaveAttribute('data-state', 'chosen')
  await put(page, '/camera/control', { id: 'gain', value: g2 })
  await expect(dark).toHaveAttribute('data-state', 'no_longer_fits', { timeout: 15_000 })
  const l = await lib()
  expect([l.dark.file, l.dark.match, l.dark.chosen, l.dark.differs]).toEqual([null, 'pin_not_fitting', made, ['gain']])
  await dark.getByTestId('putback-dark').click()
  await expect(dark).toHaveAttribute('data-state', 'chosen', { timeout: 15_000 })
})

test('while a dark is being taken the camera controls are greyed with their reason and the server refuses them', async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  await post(page, '/capture/darks', { frames: 400 })
  await expect.poll(async () => (await status(page)).capture.calibration?.kind, { timeout: 30_000 }).toBe('dark')
  const refused = await put(page, '/camera/control', { id: 'gain', value: 342 })
  expect(refused.status()).toBe(409)
  expect((await refused.json()).key).toBe('error.not_while_a_dark_or_flat_is_being_taken')
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await expect(page.getByRole('slider', { name: /^Gain/ })).toBeDisabled()
  await expect(page.locator('.gate-why', { hasText: 'A dark is being taken: wait for it, or Stop it.' }).first()).toBeVisible()
  await stopCapture(page)
  await expect(page.getByRole('slider', { name: /^Gain/ })).toBeEnabled({ timeout: 15_000 })
})

test('Take new brings its panel into view inside the sheet and the page does not scroll', async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  const dlg = await openFromRecord(page)
  await step(page, 'dark').getByRole('button', { name: 'Take new' }).click()
  const take = dlg.getByTestId('take-dark')
  await expect(take).toBeVisible()
  await expect.poll(async () => take.evaluate((el) => {
    const r = el.getBoundingClientRect()
    const box = el.closest('.modal-body')!.getBoundingClientRect()
    return r.top >= box.top - 1 && r.bottom <= box.bottom + 1
  }), { timeout: 5_000 }).toBe(true)
  expect(await page.evaluate(() => document.scrollingElement!.scrollTop)).toBe(0)
})

test('Take new a dark: the hands, the frames, then the master is ready and the line says what it will use; a changed gain says what no longer fits and puts it back', async ({ page }) => {
  const g1 = await freeGain(page)
  const g2 = await freeGain(page, [g1])
  await put(page, '/camera/control', { id: 'gain', value: g1 })
  const dlg = await openFromRecord(page)
  const dark = step(page, 'dark')
  await dark.getByRole('button', { name: 'Take new' }).click()
  const take = dlg.getByTestId('take-dark')
  await expect(take).toContainText('Put the cap on the telescope.')
  await take.getByLabel('Dark frames').fill('3')
  await expect(take).toContainText('3 frames, about')
  await take.getByRole('button', { name: 'Start dark' }).click()
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 60_000 }).toBe('idle')
  await expect(dark).toHaveAttribute('data-state', 'ready', { timeout: 30_000 })
  await expect(dark).toContainText('master of 3 frames')
  await expect(dlg.getByTestId('calline-summary')).toHaveText('The next recording gets a dark, no flat.')
  // the gain changes: the dark no longer fits, the status bar says so, and one tap sets the gain back
  await put(page, '/camera/control', { id: 'gain', value: g2 })
  await expect(dark).toHaveAttribute('data-state', 'no_longer_fits', { timeout: 15_000 })
  await expect(dark).toContainText(`Taken at gain ${g1}; the camera is at ${g2}.`)
  await expect(page.locator('.sbar-btn')).toContainText('The dark no longer fits: gain')
  await dark.getByTestId('putback-dark').click()
  await expect(dark).toHaveAttribute('data-state', 'ready', { timeout: 15_000 })
  await expect(page.locator('.sbar-btn')).not.toContainText('no longer fits')
  expect(await control(page, 'gain')).toBe(g1)
})

test('a recording greys every action with its reason, and the sheet still opens', async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await post(page, '/capture/sequence', { name: 'dfrec', frames: 400, format: 'ser' })
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 15_000 }).toBe('sequence')
  await page.locator('[data-tour="flats-darks"]').getByRole('button', { name: 'Manage' }).click()
  const dlg = page.getByRole('dialog', { name: 'Darks and flats' })
  await expect(dlg.getByTestId('calline-summary')).toHaveText('This recording uses the masters below.')
  const dark = step(page, 'dark')
  for (const name of ['Take new', 'Choose', 'Skip']) await expect(dark.getByRole('button', { name })).toBeDisabled()
  await expect(dark).toContainText('Stop the recording first: a dark or flat needs the cap or the diffuser on the telescope.')
  await expect(dlg).toContainText('Locked while recording. These choices apply to the next recording.')
  await stopCapture(page)
})

test('the page does not scroll with the sheet open, and nothing sticks out of it', async ({ page }) => {
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  const dlg = await openFromRecord(page)
  await step(page, 'dark').getByRole('button', { name: 'Take new' }).click()
  const m = await page.evaluate(() => ({ sh: document.documentElement.scrollHeight, ch: document.documentElement.clientHeight, sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth }))
  expect(m.sh).toBeLessThanOrEqual(m.ch)
  expect(m.sw).toBeLessThanOrEqual(m.cw)
  const over = await dlg.evaluate((el) => {
    const r = el.getBoundingClientRect()
    return Array.from(el.querySelectorAll<HTMLElement>('.cb-main, .cb-detail, .cb-actions button')).filter((c) => c.getClientRects().length && c.getBoundingClientRect().right > r.right + 1).length
  })
  expect(over).toBe(0)
})

test('the number of darks follows the exposure until one is chosen, is in the open, and a chosen number stays', async ({ page }) => {
  const exp0 = await control(page, 'exposure_us')
  await put(page, '/camera/control', { id: 'gain', value: await freeGain(page) })
  await put(page, '/camera/control', { id: 'exposure_us', value: 9_800 })
  const dlg = await openFromRecord(page)
  await step(page, 'dark').getByRole('button', { name: 'Take new' }).click()
  const take = dlg.getByTestId('take-dark')
  const field = take.getByLabel('Dark frames')
  for (const [us, n] of [[9_800, '300'], [500_000, '100'], [2_000_000, '50']] as const) {
    await put(page, '/camera/control', { id: 'exposure_us', value: us })
    await expect(field).toHaveValue(n)
    await expect(take.getByTestId('take-note')).toContainText(`${n} frames, about`)
  }
  await take.getByRole('radio', { name: '100' }).click()
  await expect(field).toHaveValue('100')
  await put(page, '/camera/control', { id: 'exposure_us', value: 9_800 })
  await expect(field, 'a chosen number stays').toHaveValue('100')
  await expect.poll(async () => (await (await page.request.get('/api/ui')).json())['capture.dark_frames']).toBe('100')
  await field.fill('')
  await expect(take.getByTestId('take-note'), 'an emptied box follows the exposure again').toContainText('300 frames, about')
  // a request without a number gets the same rule from the server
  await post(page, '/capture/darks', {})
  await expect.poll(async () => (await status(page)).capture.calibration?.total, { timeout: 30_000 }).toBe(300)
  await stopCapture(page)
  await put(page, '/camera/control', { id: 'exposure_us', value: exp0 })
})
