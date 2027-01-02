// rustflare-legacy:file (the drive folder from before the rename stays in use, so the page names it)
import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'
import { DEVS, GB, job, mockPlaces, newMock, openFiles, statusOf, type Mock } from './fm-mocks'

// Places, copy and move between drives, the job page, the capture-drive sheet and Eject (ADR 0096, design 2026-12-28). The test server has one storage
// device, so every screen that needs a second drive is driven against answers made in fm-mocks.ts (nothing there is a real drive); the last tests
// run against the real server with its one device and a real recording.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

const select = async (fm: ReturnType<Page['getByRole']>, names: string[]) => { for (const n of names) await fm.getByRole('checkbox', { name: `Select ${n}` }).check() }

async function setup(page: Page, over: Partial<Mock> = {}, cwd = '2026-12-27', device = '') {
  const m = newMock(over)
  await mockPlaces(page, m)
  const fm = await openFiles(page, { cwd, device })
  return { m, fm }
}
const toPlaces = async (fm: ReturnType<Page['getByRole']>) => { await fm.getByRole('button', { name: 'Places', exact: true }).click(); await expect(fm.getByTestId('fm-places')).toBeVisible() }

test('Places lists every device with its badges and buttons; Open browses that device and every call carries it', async ({ page }) => {
  const seen: string[] = []
  page.on('request', (r) => { if (r.url().includes('/api/files/list')) seen.push(r.url()) })
  const { fm } = await setup(page)
  await toPlaces(fm)
  const cards = fm.getByTestId('fm-device')
  await expect(cards).toHaveCount(5)
  const internal = cards.filter({ hasText: 'Internal data' })
  await expect(internal).toContainText('Built in · ext4 · 22.4 GB')
  await expect(internal).toContainText('Capture')
  await expect(internal).toContainText('Built in: nothing to eject')
  await expect(internal.getByRole('button', { name: 'Use for captures…' })).toHaveCount(0)
  await expect(cards.filter({ hasText: 'STICK 64' })).toContainText('4 GB file limit')
  await expect(cards.filter({ hasText: 'STICK 64' })).toContainText('No SkyCtl folder yet')
  const archive = cards.filter({ hasText: 'OLD ARCHIVE' })
  await expect(archive).toContainText('from before the rename, kept as it is')
  const laptop = cards.filter({ hasText: 'LAPTOP DISK' })
  await expect(laptop).toContainText('Read-only')
  await expect(laptop.getByRole('button', { name: 'Use for captures…' })).toHaveCount(0)
  await expect(laptop.getByRole('button', { name: 'Open' })).toBeVisible()
  await cards.filter({ hasText: 'FIELD SSD' }).getByRole('button', { name: 'Open' }).click()
  await expect(fm.locator('.fm-crumbs').getByRole('button', { name: 'FIELD SSD' })).toBeVisible()
  await expect.poll(() => seen.some((u) => u.includes(`device=${encodeURIComponent(DEVS.field.id)}`))).toBe(true)
})

test('the screen never scrolls and the job line is 46 px in every state', async ({ page }) => {
  const { m, fm } = await setup(page)
  const line = fm.getByTestId('fm-jobline')
  await expect(line).toContainText('Capture drive: Internal data')
  expect((await line.boundingBox())!.height).toBe(46)
  m.job = job(); m.transfer = statusOf(m.job)
  await expect(line).toContainText('Copying to FIELD SSD · 42 %')
  expect((await line.boundingBox())!.height).toBe(46)
  expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1)).toBe(true)
})

test('a selection is copied through the dialog: destinations, checks from the server, one button that says what it does', async ({ page }) => {
  const { m, fm } = await setup(page)
  await select(fm, ['jupiter_ASI462MC_c8-barlow2x', 'moon_ASI462MC_c8'])
  await expect(fm.getByTestId('fm-selection')).toContainText('2 selected')
  await fm.getByTestId('fm-copy-to').click()
  const dlg = fm.getByRole('dialog', { name: /Copy 2 folders/ })
  const dests = dlg.getByTestId('fm-dest')
  await expect(dests.filter({ hasText: 'FIELD SSD' })).toHaveAttribute('aria-checked', 'true')
  await expect(dests.filter({ hasText: 'FIELD SSD' })).toContainText('599 GB after')
  await expect(dests.filter({ hasText: 'OLD ARCHIVE' })).toContainText('lands in rustflare/')
  await expect(dests.filter({ hasText: 'STICK 64' })).toBeDisabled()
  await expect(dests.filter({ hasText: 'STICK 64' })).toContainText('FAT32 holds no file over 4 GB: seq_221030.ser is 4.6 GB')
  await expect(dests.filter({ hasText: 'LAPTOP DISK' })).toBeDisabled()
  await expect(dests.filter({ hasText: 'LAPTOP DISK' })).toContainText('Read-only: nothing can be written to it')
  const checks = dlg.getByTestId('fm-checks')
  await expect(checks).toContainText('Lands in skyctl on FIELD SSD')
  await expect(checks).toContainText('Each file is read back from FIELD SSD and compared')
  await expect(dlg).toContainText('Their stacks')
  const go = dlg.getByTestId('fm-go')
  await expect(go).toHaveText('Copy 2 folders · 12.6 GB')
  // the options are asked of the server again
  await dlg.getByRole('checkbox', { name: /Their stacks/ }).uncheck()
  await expect.poll(() => m.posts.filter((p) => p.path === '/transfer/plan').some((p) => (p.body as { with_stacks: boolean }).with_stacks === false)).toBe(true)
  await dlg.getByRole('checkbox', { name: /Their stacks/ }).check()
  await expect(go).toHaveText('Copy 2 folders · 12.6 GB')
  m.job = job(); m.transfer = statusOf(m.job) // what the server answers once the copy is started
  await go.click()
  const start = m.posts.filter((p) => p.path === '/transfer/copy')
  expect(start).toHaveLength(1)
  expect((start[0].body as { token: string }).token).toBe(`tok-${DEVS.field.id}`)
  await expect(fm.getByTestId('fm-jobpage')).toBeVisible()
})

test('a move asks first, then sends confirm', async ({ page }) => {
  const { m, fm } = await setup(page)
  await select(fm, ['jupiter_ASI462MC_c8-barlow2x'])
  await fm.getByTestId('fm-move-to').click()
  const dlg = fm.getByRole('dialog', { name: /Move 1 folder from Internal data/ })
  await expect(dlg.getByRole('radio', { name: 'Move' })).toHaveAttribute('aria-checked', 'true')
  await expect(dlg.getByTestId('fm-checks')).toContainText('The originals are deleted one recording at a time')
  await dlg.getByTestId('fm-go').click()
  expect(m.posts.filter((p) => p.path === '/transfer/move')).toHaveLength(0) // the first press only asks
  await expect(dlg.getByRole('alertdialog')).toContainText('Move deletes the originals')
  await dlg.getByRole('button', { name: 'Move now' }).click()
  expect(m.posts.filter((p) => p.path === '/transfer/move')[0].body).toEqual({ token: `tok-${DEVS.field.id}`, confirm: true })
})

test('a day folder at the top can be ticked for a copy, and a selection that holds one is never deleted from here', async ({ page }) => {
  const { fm } = await setup(page, {}, '')
  await select(fm, ['2026-12-27'])
  const sel = fm.getByTestId('fm-selection')
  await expect(sel.getByTestId('fm-copy-to')).toBeEnabled()
  const del = sel.getByRole('button', { name: /^Delete 1 item/ })
  await expect(del).toBeDisabled()
  await expect(sel).toContainText('a day has its own Delete button')
  await expect(fm.getByRole('button', { name: 'Delete the whole folder 2026-12-27' })).toBeVisible() // its own two-step button stays
})

test('the Show chips pick one kind of item', async ({ page }) => {
  const { fm } = await setup(page, {}, '')
  await expect(fm.locator('.fm-row[data-type="day"]')).toHaveCount(2)
  await fm.getByRole('button', { name: 'Stacks', exact: true }).click()
  await expect(fm.locator('.fm-row[data-type="day"]')).toHaveCount(0)
  await expect(fm.locator('.fm-row[data-type="stacks"]')).toHaveCount(1)
  await fm.getByRole('button', { name: 'Darks and flats' }).click()
  await expect(fm.locator('.fm-row')).toHaveCount(1)
  await fm.getByRole('button', { name: 'All', exact: true }).click()
  await expect(fm.locator('.fm-row[data-type="day"]')).toHaveCount(2)
})

test('during a recording Copy to and Move to are greyed with their reason, Download stays on', async ({ page }) => {
  const { fm } = await setup(page, { recording: true })
  await expect(fm.getByTestId('fm-recbar')).toBeVisible()
  await select(fm, ['jupiter_ASI462MC_c8-barlow2x'])
  const copy = fm.getByTestId('fm-copy-to')
  await expect(copy).toBeDisabled()
  await expect(fm.getByTestId('fm-move-to')).toBeDisabled()
  await expect(fm.locator('#fm-why-copy')).toContainText('Not while recording: a copy competes with the recorder')
  await expect(fm.getByRole('button', { name: /^Download 1 selected item/ })).toBeEnabled()
  await expect(fm.getByRole('button', { name: /^Delete 1 item/ })).toBeDisabled()
  await toPlaces(fm)
  const card = fm.getByTestId('fm-device').filter({ hasText: 'FIELD SSD' })
  await expect(card.getByRole('button', { name: 'Use for captures…' })).toBeDisabled()
  await expect(card.getByRole('button', { name: 'Eject…' })).toBeDisabled()
  await expect(card).toContainText('Not while recording')
})

test('the job page: progress, the items, Stop asked in place with what stays where', async ({ page }) => {
  const j = job()
  const { m, fm } = await setup(page, { job: j, transfer: statusOf(j) })
  await fm.getByTestId('fm-jobline').click()
  const jp = fm.getByTestId('fm-jobpage')
  await expect(jp).toContainText('42 %')
  await expect(jp).toContainText('5.3 GB of 12.6 GB · 4 of 27 files checked · 41 MB/s · about 4 min left')
  const units = jp.getByTestId('fm-units')
  await expect(units).toContainText('checked ✓')
  await expect(units).toContainText('checking 70 %')
  await expect(units).toContainText('copying 35 %')
  await expect(units).toContainText('waiting')
  await jp.getByRole('button', { name: 'Stop copying…' }).click()
  const ask = jp.getByTestId('fm-stop-ask')
  await expect(ask).toContainText('The 4 files already checked stay on FIELD SSD')
  await expect(ask).toContainText('Nothing is deleted from Internal data')
  expect(m.posts.filter((p) => p.path === '/transfer/cancel')).toHaveLength(0)
  await ask.getByRole('button', { name: 'Keep copying' }).click()
  await expect(ask).toHaveCount(0)
  await jp.getByRole('button', { name: 'Stop copying…' }).click()
  await ask.getByRole('button', { name: 'Stop copying', exact: true }).click()
  await expect.poll(() => m.posts.filter((p) => p.path === '/transfer/cancel').length).toBe(1)
})

test('a copy that finished says what was checked and offers Eject, Show and Close', async ({ page }) => {
  const j = job({ state: 'done', bytes_done: 12.6 * GB, files_checked: 27, eta_s: null, ended_unix: 1_798_000_492, record: 'skyctl/logs/transfers/2026-12-28_101503.json', skipped: [{ path: 'a', reason_key: 'transfer.skip.identical' }], units: [{ name: 'jupiter_ASI462MC_c8-barlow2x', kind: 'folder', state: 'checked', files: 19, bytes: 6.2 * GB, file_state: null, file_percent: null, keep_source: false }] })
  const { m, fm } = await setup(page, { job: j, transfer: statusOf(j) })
  await expect(fm.getByTestId('fm-jobline')).toContainText('Copied and checked: 1 item, 12.6 GB')
  await fm.getByTestId('fm-jobline').click()
  const jp = fm.getByTestId('fm-jobpage')
  await expect(jp).toContainText('Every file was read back from FIELD SSD and matched')
  await expect(jp).toContainText('Internal data is unchanged: nothing was deleted')
  await expect(jp).toContainText('skyctl/logs/transfers/2026-12-28_101503.json')
  await expect(jp.getByRole('button', { name: 'Eject FIELD SSD' })).toBeVisible()
  await expect(jp.getByRole('button', { name: 'Show on FIELD SSD' })).toBeVisible()
  await jp.getByRole('button', { name: 'Close' }).click()
  await expect(fm.getByTestId('fm-jobline')).toContainText('Capture drive: Internal data') // a finished job leaves the line once it was seen
  void m
})

test('FIELD SSD unplugged: the pause says what is where, and Resume is greyed with its reason until it is back', async ({ page }) => {
  const j = job({ state: 'paused', reason_key: 'device_gone', reason_label: 'FIELD SSD is not plugged in.' })
  const { m, fm } = await setup(page, { job: j, transfer: statusOf(j), devices: [DEVS.internal, DEVS.stick, DEVS.archive].map((d) => ({ ...d })) })
  await expect(fm.getByTestId('fm-jobline')).toContainText('Paused: FIELD SSD was unplugged')
  await fm.getByTestId('fm-jobline').click()
  const jp = fm.getByTestId('fm-jobpage')
  await expect(jp).toContainText('FIELD SSD was unplugged')
  await expect(jp).toContainText('Nothing was deleted from Internal data')
  await expect(jp.getByRole('button', { name: 'Resume' })).toBeDisabled()
  await expect(jp).toContainText('Resume needs FIELD SSD plugged in.')
  await expect(jp.getByRole('button', { name: 'Stop and keep what was checked…' })).toBeEnabled()
  void m
})

test('after a restart the job waits for Resume or Stop', async ({ page }) => {
  const j = job({ state: 'interrupted', reason_key: 'restart', files_checked: 11 })
  const { m, fm } = await setup(page, { job: j, transfer: statusOf(j) })
  await fm.getByTestId('fm-jobline').click()
  const jp = fm.getByTestId('fm-jobpage')
  await expect(jp).toContainText('A copy was interrupted by a restart')
  await expect(jp).toContainText('11 files were checked before')
  await jp.getByRole('button', { name: 'Resume' }).click()
  await expect.poll(() => m.posts.filter((p) => p.path === '/transfer/resume').length).toBe(1)
})

test('the status bar says one sentence while it runs, with Open in Files and no percentage', async ({ page }) => {
  const j = job()
  const { fm } = await setup(page, { job: j, transfer: statusOf(j) })
  const bar = page.locator('.sbar')
  await fm.getByRole('button', { name: 'Close files' }).click()
  await expect(bar).toContainText('Copying to FIELD SSD')
  await expect(bar).not.toContainText('%')
  await bar.getByRole('button', { name: 'Open in Files' }).click()
  await expect(page.getByTestId('fm-jobpage')).toBeVisible()
})

test('Use for captures opens the sheet with the folder rule and the darks and flats library, and sends with_calibration', async ({ page }) => {
  const { m, fm } = await setup(page)
  await toPlaces(fm)
  await fm.getByTestId('fm-device').filter({ hasText: 'OLD ARCHIVE' }).getByRole('button', { name: 'Use for captures…' }).click()
  const sheet = page.getByTestId('fm-capture-sheet')
  await expect(sheet).toContainText('from before the rename, so it keeps using it')
  await expect(sheet).toContainText('Nothing is renamed or moved, and no second folder is made')
  await expect(sheet).toContainText('ext4 is not read by Windows or a Mac')
  const lib = sheet.getByRole('checkbox', { name: /Copy the darks and flats library to OLD ARCHIVE/ })
  await expect(lib).toBeChecked()
  await sheet.getByTestId('fm-capture-go').click()
  expect(m.posts.find((p) => p.path === '/storage')!.body).toEqual({ device: DEVS.archive.id, with_calibration: true })
})

test('Eject asks once, then the card says it is safe to unplug', async ({ page }) => {
  const { m, fm } = await setup(page)
  await toPlaces(fm)
  await fm.getByTestId('fm-device').filter({ hasText: 'FIELD SSD' }).getByRole('button', { name: 'Eject…' }).click()
  const dlg = page.getByTestId('fm-eject')
  await expect(dlg).toContainText('Nothing is using it')
  await dlg.getByTestId('fm-eject-go').click()
  expect(m.posts.find((p) => p.path === '/storage/eject')!.body).toEqual({ device: DEVS.field.id })
  await expect(fm.getByTestId('fm-jobline')).toContainText('FIELD SSD: safe to unplug')
  await expect(fm.getByTestId('fm-device').filter({ hasText: 'FIELD SSD' })).toContainText('Safe to unplug')
})

test('Settings, Storage: the capture drive summary and the same sheet for another drive; Eject lives on the cards', async ({ page }) => {
  const m = newMock()
  await mockPlaces(page, m)
  await page.goto('/#settings/storage')
  const pg = page.getByRole('dialog', { name: /Settings/ })
  await expect(pg.getByRole('button', { name: 'Eject drive' })).toHaveCount(0)
  await expect(pg).toContainText('To eject a drive, use its card in Files')
  await pg.getByTestId('storage-drive').filter({ hasText: 'FIELD SSD' }).getByRole('button', { name: 'Use for captures…' }).click()
  await expect(page.getByTestId('fm-capture-sheet')).toContainText('Record to FIELD SSD')
  await page.getByTestId('fm-capture-sheet').locator('.fmx-x').click()
  await pg.getByTestId('storage-open-places').click()
  await expect(page.getByTestId('fm-places')).toBeVisible()
})

// the real server: one device, and a real recording
test('the real server lists its one device, the capture drive, and a recording greys Copy to with the reason', async ({ page }) => {
  await page.goto('/')
  const dev = (await (await page.request.get('/api/storage/devices')).json()) as { devices: { capture: boolean; label: string }[] }
  expect(dev.devices.filter((d) => d.capture)).toHaveLength(1)
  const fm = await openFiles(page, { cwd: '' })
  await toPlaces(fm)
  const cap = fm.getByTestId('fm-device').filter({ hasText: 'Capture' })
  await expect(cap).toHaveCount(1)
  await expect(cap.getByRole('button', { name: 'Use for captures…' })).toHaveCount(0)
  await fm.getByRole('button', { name: 'Open' }).first().click()
  expect((await page.request.post('/api/capture/sequence', { data: { name: 'fmplaces', frames: 100000, format: 'ser', on_full: 'drop' } })).ok()).toBe(true)
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state).not.toBe('idle')
  await expect(fm.getByTestId('fm-recbar')).toBeVisible()
  await expect(fm.getByTestId('fm-jobline')).toContainText('Capture drive:')
})
