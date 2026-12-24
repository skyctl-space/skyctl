import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// A recording saturates the drive: the Files screen keeps the last list with its age, never shows a red notice for a late answer, shows a gap
// (not a 0) for a folder that is not counted yet, and says when a search stopped early. The answers are the test's.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

const day = (name: string, extra: Record<string, unknown> = {}) => ({ name, path: name, dir: true, type: 'day', size: 3_400_000_000, files: 12, capped: false, counted: true, size_age_s: 5, modified: 1_796_000_000, ...extra })

async function openFiles(page: import('@playwright/test').Page) {
  await page.addInitScript(() => { sessionStorage.setItem('rf-fm-cwd', '') })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /Files/ }).first().click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await expect(fm.locator('.fm-row[data-type="day"]').first()).toBeVisible()
  return fm
}

test('a late list keeps the last one with its age, an uncounted folder shows a gap, and a silent drive is no red notice', async ({ page }) => {
  let mode: 'stale' | 'down' = 'stale'
  let failed = 0
  await page.route('**/api/files/list?**', (route) => {
    if (new URL(route.request().url()).searchParams.get('path') !== '') return route.continue()
    if (mode === 'down') { failed += 1; return route.abort('failed') }
    return route.fulfill({ json: { path: '', empty_days: 0, stale: true, age_s: 42, totals_pending: true, totals_paused: true, entries: [day('2026-12-10'), day('2026-12-11', { counted: false, size: 0, files: 0, size_age_s: undefined })] } })
  })
  const fm = await openFiles(page)
  await expect(fm.getByTestId('files-age')).toContainText('Updated 42 s ago')
  await expect(fm.getByTestId('files-sizes')).toContainText('Folder sizes are counted when the recording ends')
  const row = fm.locator('.fm-row[data-type="day"]', { hasText: '2026-12-11' })
  await expect(row).toContainText('…')
  await expect(row).not.toContainText('Empty')
  await expect(fm.locator('.fm-row[data-type="day"]', { hasText: '2026-12-10' })).toContainText('3.40 GB')
  mode = 'down'
  await expect.poll(() => failed, { timeout: 20_000 }).toBeGreaterThanOrEqual(2) // the list is asked again and does not answer
  await expect(fm.locator('.fm-row[data-type="day"]', { hasText: '2026-12-10' })).toBeVisible()
  await expect(fm.getByTestId('files-age')).toBeVisible()
  await expect(page.getByText('did not answer')).toHaveCount(0)
})

test('a search that stopped early says so', async ({ page }) => {
  await page.route('**/api/files/list?**', (route) => (new URL(route.request().url()).searchParams.get('path') === '' ? route.fulfill({ json: { path: '', empty_days: 0, entries: [day('2026-12-10')] } }) : route.continue()))
  await page.route('**/api/files/search?**', (route) => route.fulfill({ json: { query: 'moon', entries: [{ name: 'moon_1.ser', path: '2026-12-10/moon_1.ser', dir: false, type: 'recording', size: 1000, files: 1, capped: false, modified: 1_796_000_000 }], capped: false, partial: true, stale: false, age_s: 0 } }))
  const fm = await openFiles(page)
  await fm.locator('input.fm-find').fill('moon')
  await fm.getByRole('button', { name: 'Search all folders' }).click()
  await expect(fm.getByTestId('files-search-partial')).toContainText('stopped early')
})

test('a drive too busy to answer keeps the folder and says so; only a folder that is not there is left', async ({ page }) => {
  let mode: 'busy' | 'ok' | 'gone' = 'busy'
  const folder = 'stacks/2026-12-10'
  await page.route('**/api/files/list?**', (route) => {
    if (new URL(route.request().url()).searchParams.get('path') !== folder) return route.fulfill({ json: { path: '', empty_days: 0, entries: [day('2026-12-10')] } })
    if (mode === 'busy') return route.fulfill({ status: 503, json: { error: 'the drive did not answer yet' } })
    if (mode === 'gone') return route.fulfill({ status: 404, json: { error: `no such folder: ${folder}` } })
    return route.fulfill({ json: { path: folder, empty_days: 0, entries: [{ name: 'a.fits', path: `${folder}/a.fits`, dir: false, type: 'stack', size: 1000, files: 1, capped: false, modified: 1_796_000_000 }] } })
  })
  await page.addInitScript((f) => { sessionStorage.setItem('rf-fm-cwd', f) }, folder)
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /Files/ }).first().click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await expect(fm.getByTestId('files-busy')).toBeVisible()
  await expect(fm.getByText('not on the drive any more')).toHaveCount(0)
  mode = 'ok'
  await expect(fm.getByRole('button', { name: 'Preview a.fits' })).toBeVisible({ timeout: 20_000 }) // asked again by itself
  mode = 'gone'
  await fm.getByRole('button', { name: /close files/i }).click()
  await page.getByRole('button', { name: /Files/ }).first().click()
  await expect(fm.getByText(`${folder} is not on the drive any more`)).toBeVisible()
})
