import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Issue #513: delete a whole day folder (after a summary and a second button), refused while anything uses it; empty dated folders are not listed
// and one action removes them. The listing is answered by the test; the refusal comes from the real server (a recording on the simulator).

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

const entry = (name: string, type: string, files: number, size: number) => ({ name, path: name, dir: true, type, size, files, capped: false, modified: 1_796_000_000 })
const top = (days: string[], empty = 0) => ({
  path: '',
  empty_days: empty,
  entries: [entry('stacks', 'stacks', 3, 30_000_000), ...days.map((d) => entry(d, 'day', 12, 3_400_000_000)), entry('calibration', 'folder', 4, 4_000_000), entry('logs', 'logs', 9, 9_000_000)],
})

async function open(page: Page, listing: () => unknown) {
  await page.addInitScript(() => { sessionStorage.setItem('rf-fm-cwd', '') })
  await page.route('**/api/files/list?**', (route) => {
    const u = new URL(route.request().url())
    if (u.searchParams.get('path') === '') return route.fulfill({ json: listing() })
    return route.continue()
  })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /Files/ }).first().click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await expect(fm.locator('.fm-row[data-type="day"]').first()).toBeVisible()
  return fm
}

test('the confirmation names the folder, the files, the size and the recordings not stacked yet, and a second button deletes', async ({ page }) => {
  let days = ['2026-12-10', '2026-12-11']
  const posts: string[] = []
  await page.route('**/api/files/day-summary?**', (route) => route.fulfill({ json: { name: '2026-12-10', files: 12, size: 3_400_000_000, recordings: 5, unstacked: 2, masters: 1 } }))
  await page.route('**/api/files/delete-day', (route) => { posts.push(route.request().postData() ?? ''); days = ['2026-12-11']; return route.fulfill({ json: { deleted: '2026-12-10', files: 12, freed: 3_400_000_000 } }) })
  const fm = await open(page, () => top(days))
  await fm.getByRole('button', { name: 'Delete the whole folder 2026-12-10' }).click()
  const ask = fm.getByRole('alertdialog', { name: 'Confirm deleting the folder 2026-12-10' })
  await expect(ask).toContainText('2026-12-10 holds 12 files, 3.40 GB')
  await expect(ask).toContainText('permanent')
  await expect(ask.getByTestId('day-unstacked')).toHaveText(/2 recordings have not been stacked yet/)
  await expect(ask).toContainText('1 calibration master')
  expect(posts).toEqual([]) // nothing is deleted by the first click
  await ask.getByRole('button', { name: 'Keep' }).click()
  await expect(ask).toHaveCount(0)
  expect(posts).toEqual([])
  await fm.getByRole('button', { name: 'Delete the whole folder 2026-12-10' }).click()
  await ask.getByRole('button', { name: 'Delete 12 files (3.40 GB)' }).click()
  await expect(fm.getByRole('status').filter({ hasText: 'Deleted the folder 2026-12-10' })).toBeVisible()
  expect(JSON.parse(posts[0])).toEqual({ path: '2026-12-10', confirm: true })
  await expect(fm.locator('.fm-row[data-type="day"]')).toHaveCount(1)
})

test('a day folder with every recording stacked has no unstacked warning', async ({ page }) => {
  await page.route('**/api/files/day-summary?**', (route) => route.fulfill({ json: { name: '2026-12-10', files: 1, size: 1_000_000, recordings: 1, unstacked: 0, masters: 0 } }))
  const fm = await open(page, () => top(['2026-12-10']))
  await fm.getByRole('button', { name: 'Delete the whole folder 2026-12-10' }).click()
  const ask = fm.getByRole('alertdialog')
  await expect(ask).toContainText('2026-12-10 holds 1 file, 1000 kB')
  await expect(ask.getByTestId('day-unstacked')).toHaveCount(0)
})

test('while a recording runs the server refuses and the confirmation never opens', async ({ page }) => {
  const fm = await open(page, () => top(['2026-12-10']))
  expect((await page.request.post('/api/capture/sequence', { data: { name: 'day513', frames: 100000, format: 'ser', on_full: 'drop' } })).ok()).toBe(true)
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state).not.toBe('idle')
  await fm.getByRole('button', { name: 'Delete the whole folder 2026-12-10' }).click()
  await expect(fm.getByText(/The day folder 2026-12-10 cannot be deleted now: a recording/)).toBeVisible()
  await expect(fm.getByRole('alertdialog')).toHaveCount(0)
  // the route itself says no too, and keeps its key
  const r = await page.request.post('/api/files/delete-day', { data: { path: '2026-12-10', confirm: true } })
  expect(r.status()).toBe(409)
  expect((await r.json()).error_key).toBe('files.day_busy_recording')
})

test('anything that is not a dated folder is refused by the route', async ({ page }) => {
  for (const path of ['stacks', 'logs', 'calibration', '..', '../2026-12-10', '2026-12-10/x.ser']) {
    const r = await page.request.post('/api/files/delete-day', { data: { path, confirm: true } })
    expect(r.status(), path).toBe(400)
    expect((await r.json()).error_key, path).toBe('files.day_not_a_day')
  }
  const no = await page.request.post('/api/files/delete-day', { data: { path: '2026-12-10' } })
  expect(no.status()).toBe(400)
})

test('stacks, logs and the calibration folder have no delete control; empty folders are removed by one action', async ({ page }) => {
  let empty = 2
  const posts: string[] = []
  await page.route('**/api/files/remove-empty', (route) => { posts.push(route.request().postData() ?? ''); empty = 0; return route.fulfill({ json: { removed: 2, names: ['2026-12-01', '2026-12-02'] } }) })
  const fm = await open(page, () => top(['2026-12-10'], empty))
  for (const type of ['stacks', 'logs']) await expect(fm.locator(`.fm-row[data-type="${type}"]`).getByRole('button', { name: /Delete/ })).toHaveCount(0)
  await expect(fm.locator('.fm-row', { hasText: 'calibration' }).getByRole('button', { name: /Delete/ })).toHaveCount(0)
  await expect(fm.locator('.fm-row[data-type="day"]').getByRole('button', { name: /Delete the whole folder/ })).toHaveCount(1)
  // the two empty ones are not in the list; the button says how many there are
  await expect(fm.locator('.fm-row[data-type="day"]')).toHaveCount(1)
  await fm.getByRole('button', { name: 'Remove 2 empty folders' }).click()
  await expect(fm.getByRole('status').filter({ hasText: 'Removed 2 empty folders.' })).toBeVisible()
  expect(JSON.parse(posts[0])).toEqual({ confirm: true })
  await expect(fm.getByRole('button', { name: /empty folder/ })).toHaveCount(0)
})

test("today's folder gets an extra warning and a button that names it, and goes like any other", async ({ page }) => {
  const posts: string[] = []
  await page.route('**/api/files/day-summary?**', (route) => route.fulfill({ json: { name: '2026-12-10', files: 3, size: 1_200_000_000, recordings: 2, unstacked: 1, masters: 0, is_today: true } }))
  await page.route('**/api/files/delete-day', (route) => { posts.push(route.request().postData() ?? ''); return route.fulfill({ json: { deleted: '2026-12-10', files: 3, freed: 1_000_000_000 } }) })
  const fm = await open(page, () => top(['2026-12-10']))
  await fm.getByRole('button', { name: 'Delete the whole folder 2026-12-10' }).click()
  const ask = fm.getByRole('alertdialog')
  await expect(ask.getByTestId('day-today')).toContainText("This is today's folder")
  await expect(ask.getByTestId('day-unstacked')).toBeVisible()
  await ask.getByRole('button', { name: "Delete today's folder: 3 files (1.20 GB)" }).click()
  await expect.poll(() => posts.length).toBe(1)
})
