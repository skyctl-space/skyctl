import { expect, Page, test } from '@playwright/test'
import { mkdirSync } from 'fs'
import { resetSimulators, stopCapture } from './reset'
import { DEVS, GB, job, mockPlaces, newMock, openFiles, statusOf, type Mock } from './fm-mocks'

// The built screens at the mockups' sizes, for the pull request's side-by-side check (docs/project/mockups-fm-storage-2026-12-28/). Not a test of
// behaviour (files-places.spec.ts is): run it with  FM_SHOTS=1 npx playwright test e2e/fm-storage-shots.spec.ts --project=desktop
const OUT = process.env.FM_SHOTS_OUT ?? '../docs/project/mockups-fm-storage-2026-12-28/built'
test.skip(!process.env.FM_SHOTS, 'screenshots only on request')
test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== 'desktop'); mkdirSync(OUT, { recursive: true }); await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

const SIZES = { phone: { width: 390, height: 844 }, desktop: { width: 1180, height: 820 } }
async function scene(page: Page, size: 'phone' | 'desktop', over: Partial<Mock> = {}, cwd = '', device = '') {
  await page.setViewportSize(SIZES[size])
  const m = newMock(over)
  await mockPlaces(page, m)
  const fm = await openFiles(page, { cwd, device })
  await expect(fm.getByTestId('fm-jobline')).toBeVisible()
  return { m, fm }
}
const shot = async (page: Page, name: string) => { await page.waitForTimeout(400); await page.screenshot({ path: `${OUT}/${name}.png` }) }
const places = async (fm: ReturnType<Page['getByRole']>) => { await fm.getByRole('button', { name: 'Places', exact: true }).click(); await expect(fm.getByTestId('fm-places')).toBeVisible() }
const tick = async (fm: ReturnType<Page['getByRole']>, names: string[]) => { for (const n of names) await fm.getByRole('checkbox', { name: `Select ${n}` }).check() }

for (const size of ['phone', 'desktop'] as const) {
  test(`01 places ${size}`, async ({ page }) => { const { fm } = await scene(page, size); await places(fm); await shot(page, `01-places-${size}`) })
  test(`02 browse ${size}`, async ({ page }) => {
    const { fm } = await scene(page, size, {}, size === 'phone' ? '2026-12-27' : '2026-12-27/jupiter_ASI462MC_c8-barlow2x')
    await tick(fm, size === 'phone' ? ['jupiter_ASI462MC_c8-barlow2x', 'moon_ASI462MC_c8'] : ['burst_213405_001.ser', 'burst_213912_002.ser', 'burst_214420_003.ser'])
    await shot(page, `02-browse-${size}`)
  })
  test(`03 transfer dialog ${size}`, async ({ page }) => {
    const { fm } = await scene(page, size, {}, '2026-12-27')
    await tick(fm, ['jupiter_ASI462MC_c8-barlow2x', 'moon_ASI462MC_c8'])
    await fm.getByTestId(size === 'phone' ? 'fm-copy-to' : 'fm-move-to').click()
    await expect(page.getByTestId('fm-go')).toContainText('·')
    await shot(page, size === 'phone' ? '03-copy-phone' : '03-move-desktop')
  })
  test(`04 progress ${size}`, async ({ page }) => {
    const j = job()
    const { fm } = await scene(page, size, { job: j, transfer: statusOf(j) })
    await fm.getByTestId('fm-jobline').click()
    await expect(fm.getByTestId('fm-jobpage')).toContainText('42 %')
    if (size === 'desktop') await fm.getByRole('button', { name: 'Stop copying…' }).click()
    await shot(page, `04-progress-${size}`)
  })
  test(`05 done ${size}`, async ({ page }) => {
    const move = size === 'desktop'
    const j = job({ op: move ? 'move' : 'copy', state: 'done', bytes_done: 12.6 * GB, files_checked: 27, eta_s: null, ended_unix: 1_798_000_492, record: 'skyctl/logs/transfers/2026-12-28_101503.json', skipped: [{ path: 'a', reason_key: 'transfer.skip.identical' }], units: [
      { name: 'jupiter_ASI462MC_c8-barlow2x', kind: 'folder', state: move ? 'moved' : 'checked', files: 19, bytes: 6.2 * GB, file_state: null, file_percent: null, keep_source: false },
      { name: 'moon_ASI462MC_c8', kind: 'folder', state: move ? 'moved' : 'checked', files: 8, bytes: 6.1 * GB, file_state: null, file_percent: null, keep_source: false }] })
    const { fm } = await scene(page, size, { job: j, transfer: statusOf(j) })
    await fm.getByTestId('fm-jobline').click()
    await expect(fm.getByTestId('fm-jobpage')).toBeVisible()
    await shot(page, `05-done-${size}`)
  })
  test(`07 capture sheet ${size}`, async ({ page }) => {
    const { fm } = await scene(page, size)
    await places(fm)
    await fm.getByTestId('fm-device').filter({ hasText: size === 'phone' ? 'FIELD SSD' : 'OLD ARCHIVE' }).getByRole('button', { name: 'Use for captures…' }).click()
    await expect(page.getByTestId('fm-capture-sheet').getByRole('checkbox')).toBeVisible()
    await shot(page, `07-capture-${size}`)
  })
  test(`08 eject ${size}`, async ({ page }) => {
    const { fm } = await scene(page, size)
    await places(fm)
    await fm.getByTestId('fm-device').filter({ hasText: 'FIELD SSD' }).getByRole('button', { name: 'Eject…' }).click()
    if (size === 'phone') { await expect(page.getByTestId('fm-eject')).toBeVisible(); await shot(page, '08-eject-phone'); return }
    await page.getByTestId('fm-eject-go').click()
    await expect(fm.getByTestId('fm-jobline')).toContainText('safe to unplug')
    await shot(page, '08-eject-desktop')
  })
}

const gone = [DEVS.internal, DEVS.stick, DEVS.archive].map((d) => ({ ...d }))
test('06 unplugged phone', async ({ page }) => {
  const j = job({ state: 'paused', reason_key: 'device_gone', reason_label: 'FIELD SSD is not plugged in.', files_checked: 4, bytes_done: 5.3 * GB })
  const { fm } = await scene(page, 'phone', { job: j, transfer: statusOf(j), devices: gone })
  await fm.getByTestId('fm-jobline').click()
  await expect(fm.getByTestId('fm-jobpage')).toBeVisible()
  await shot(page, '06-unplugged-phone')
})
test('06 recording phone', async ({ page }) => {
  const { fm } = await scene(page, 'phone', { recording: true }, '2026-12-26')
  await tick(fm, ['sun_ha_ASI174MM_lunt60'])
  await shot(page, '06-recording-phone')
})
const states: [string, Record<string, unknown>, Partial<Mock>?][] = [
  ['unplugged', { state: 'paused', reason_key: 'device_gone', reason_label: 'FIELD SSD is not plugged in.' }, { devices: gone }],
  ['read-only', { state: 'paused', reason_key: 'read_only', reason_label: 'FIELD SSD is read-only: its filesystem needs a check.' }],
  ['full', { state: 'paused', reason_key: 'full', reason_label: 'FIELD SSD is full.', files_checked: 19 }],
  ['mismatch', { state: 'done_with_problems', problems: 1, files_checked: 26, bytes_done: 12.6 * GB, ended_unix: 1_798_000_492, files: [{ path: '2026-12-27/jupiter_ASI462MC_c8-barlow2x/burst_214420_003.ser', state: 'failed', note: 'transfer.refuse.mismatch' }] }],
  ['recording', { state: 'paused', reason_key: 'recording', reason_label: 'Paused for the recording.' }],
  ['restart', { state: 'interrupted', reason_key: 'restart', files_checked: 11 }],
  ['cancelled', { state: 'cancelled', files_checked: 4 }],
  ['failed', { state: 'failed', error: 'The box could not read the original.' }],
]
for (const [name, over, mock] of states) {
  test(`06 error state ${name}`, async ({ page }) => {
    const j = job(over)
    const { fm } = await scene(page, 'desktop', { job: j, transfer: statusOf(j), ...mock })
    await fm.getByTestId('fm-jobline').click()
    await expect(fm.getByTestId('fm-jobpage')).toBeVisible()
    await shot(page, `06-errors-desktop-${name}`)
  })
}
test('06 error state fat32 and no room (the dialog)', async ({ page }) => {
  const { fm } = await scene(page, 'desktop', {}, '2026-12-27')
  await tick(fm, ['jupiter_ASI462MC_c8-barlow2x', 'moon_ASI462MC_c8'])
  await fm.getByTestId('fm-copy-to').click()
  await expect(page.getByTestId('fm-go')).toContainText('·')
  await shot(page, '06-errors-desktop-fat32-and-no-room')
})
