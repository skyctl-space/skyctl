import { expect, test } from '@playwright/test'

// ADR 0050: Files ranks the bursts (recordings) of a folder by how good their seeing was and stacks the best N together. The simulators record
// nothing the stacker has looked at, so the folder listing and the stacker's routes are answered by the test.

const DAY = '2026-12-08/sun_ha_cam'
const burst = (n: number, top: number, rel: number | undefined, extra: Record<string, unknown> = {}, seeing: Record<string, unknown> = {}) => ({
  name: `seq_${String(n).padStart(6, '0')}.ser`, path: `${DAY}/seq_${String(n).padStart(6, '0')}.ser`, dir: false, type: 'recording', size: 500_000_000, files: 1, capped: false, modified: 1_796_000_000 + n * 60,
  seeing: { version: 1, frames: 400, top_percent: 25, top_mean: top, median: top / 2, good_frames: 120 + n, jitter_px: 1.5 + n / 10, exposure_us: 9000, gain: 120, ...(rel != null ? { rel } : {}), ...seeing },
  ...extra,
})
// six bursts of one setting, scored (burst 4 is the best), one of another exposure, one not looked at yet, a dark and a continuation part (not bursts)
const listing = [
  burst(1, 0.010, 0.8), burst(2, 0.0125, 1.0), burst(3, 0.0150, 1.2), burst(4, 0.0250, 2.0), burst(5, 0.0113, 0.9), burst(6, 0.0138, 1.1),
  burst(7, 0.9, undefined, {}, { exposure_us: 2000 }),
  { name: 'seq_000008.ser', path: `${DAY}/seq_000008.ser`, dir: false, type: 'recording', size: 400_000_000, files: 1, capped: false, modified: 1_796_000_500 },
  { name: 'dark_000009.ser', path: `${DAY}/dark_000009.ser`, dir: false, type: 'recording', size: 40_000_000, files: 1, capped: false, modified: 1_796_000_600 },
  { name: 'seq_000010_part2.ser', path: `${DAY}/seq_000010_part2.ser`, dir: false, type: 'recording', size: 40_000_000, files: 1, capped: false, modified: 1_796_000_700 },
]

async function open(page: import('@playwright/test').Page, entries: unknown[], posts: { best: string[]; seeing: string[] }) {
  await page.addInitScript((d) => { sessionStorage.setItem('rf-fm-cwd', d) }, DAY)
  await page.route('**/api/files/list?**', (route) => {
    const u = new URL(route.request().url())
    if (u.searchParams.get('path') === DAY) return route.fulfill({ json: { path: DAY, entries } })
    return route.continue()
  })
  let seeingDone = 0
  await page.route('**/api/stack/best', (route) => { posts.best.push(route.request().postData() ?? ''); return route.fulfill({ json: { queued: true, output: 'stacks/2026-12-08/sun_ha_cam/stack_best5_seq_000001.fits' } }) })
  await page.route('**/api/stack/seeing', (route) => {
    if (route.request().method() === 'POST') { posts.seeing.push(route.request().postData() ?? ''); seeingDone = 1; return route.fulfill({ json: { queued: 1, already_measured: 8 } }) }
    const idle = { queued: 0, done: seeingDone, failed: 0, current: null, last_error: null }
    return route.fulfill({ json: { seeing: idle, combine: { ...idle, done: 0 }, updated: 1 } })
  })
  await page.goto('/')
  await page.getByRole('tab', { name: /^Record/ }).click()
  await page.getByRole('button', { name: /Files/ }).first().click()
  const fm = page.getByRole('dialog', { name: 'Files' })
  await expect(fm.locator('.fm-row[data-type="recording"]')).not.toHaveCount(0)
  return fm
}

test('a recording says how good its seeing was, in words, and Best bursts ranks them', async ({ page }) => {
  const fm = await open(page, listing, { best: [], seeing: [] })
  const row = fm.locator('.fm-row', { hasText: 'seq_000004.ser' })
  await expect(row).toContainText("seeing 200 % of this folder's typical burst")
  await expect(row).toContainText('wobble 1.9 px')
  await expect(row).toContainText('124 of 400 frames good')
  await expect(fm.locator('.fm-row', { hasText: 'seq_000007.ser' })).toContainText('not compared yet')
  await expect(fm.locator('.fm-row', { hasText: 'seq_000008.ser' }).locator('.fm-seeing')).toHaveCount(0)

  await expect(fm.getByRole('region', { name: 'Best bursts' })).toHaveCount(0)
  await fm.getByRole('button', { name: 'Best bursts' }).click()
  const sheet = fm.getByRole('region', { name: 'Best bursts' })
  await expect(sheet).toBeVisible()
  const names = await sheet.locator('.fm-bname').allTextContents()
  // by the folder's typical burst, then the burst of the other exposure, which has nothing to be compared with
  expect(names).toEqual(['seq_000004.ser', 'seq_000003.ser', 'seq_000006.ser', 'seq_000002.ser', 'seq_000005.ser', 'seq_000001.ser', 'seq_000007.ser'])
  await expect(sheet.locator('.fm-bscore').first()).toHaveText('200 %')
  // a dark and a continuation part are not bursts: one burst is waiting to be looked at
  await expect(sheet.getByText('1 burst not looked at yet')).toBeVisible()
  // nothing in the sheet runs off the side of the screen
  const fits = await sheet.evaluate((el) => el.scrollWidth <= el.clientWidth + 1)
  expect(fits).toBe(true)
})

test('Stack the best N starts with 5 of 6 bursts, takes the number from the control, and sends the best ones in order', async ({ page }) => {
  const posts = { best: [] as string[], seeing: [] as string[] }
  const fm = await open(page, listing, posts)
  await fm.getByRole('button', { name: 'Best bursts' }).click()
  const sheet = fm.getByRole('region', { name: 'Best bursts' })
  // 10 percent of six is one: the default is five, the larger
  await expect(sheet.getByLabel('How many of the best bursts to stack')).toHaveValue('5')
  await expect(sheet.locator('li.pick')).toHaveCount(5)
  await expect(sheet.locator('li.pick').last()).toContainText('seq_000005.ser')
  await expect(sheet.getByText(/Only bursts taken with the same exposure and gain stack together: these are the 6 taken at 9 ms, gain 120/)).toBeVisible()
  await sheet.getByLabel('How many of the best bursts to stack').fill('3')
  await expect(sheet.locator('li.pick')).toHaveCount(3)
  await sheet.getByRole('button', { name: 'Stack the best 3' }).click()
  await expect(fm.getByText(/The stacker will stack the best 3 bursts together into stack_best5_seq_000001.fits/)).toBeVisible()
  expect(JSON.parse(posts.best[0]).paths).toEqual([`${DAY}/seq_000004.ser`, `${DAY}/seq_000003.ser`, `${DAY}/seq_000006.ser`])
  // the button waits while the stacker is at it
  await expect(sheet.getByRole('button', { name: 'Stacking…' })).toBeDisabled()
})

test('the burst that was not looked at is looked at on request, and the list is read again when the stacker is done', async ({ page }) => {
  const posts = { best: [] as string[], seeing: [] as string[] }
  const fm = await open(page, listing, posts)
  await fm.getByRole('button', { name: 'Best bursts' }).click()
  const sheet = fm.getByRole('region', { name: 'Best bursts' })
  await sheet.getByRole('button', { name: 'Look at it' }).click()
  await expect.poll(() => posts.seeing.length).toBe(1)
  expect(JSON.parse(posts.seeing[0]).path).toBe(DAY)
  await expect(fm.getByText('The bursts have been looked at.')).toBeVisible({ timeout: 8000 })
})

test('a folder of recordings the stacker has not looked at offers to look at them, and has no ranking to stack from', async ({ page }) => {
  const plain = listing.filter((e) => e.name === 'seq_000008.ser' || e.name === 'dark_000009.ser')
  const fm = await open(page, plain, { best: [], seeing: [] })
  await fm.getByRole('button', { name: 'Best bursts' }).click()
  const sheet = fm.getByRole('region', { name: 'Best bursts' })
  await expect(sheet.getByText('1 burst not looked at yet')).toBeVisible()
  await expect(sheet.getByRole('button', { name: /^Stack the best/ })).toHaveCount(0)
})

test('at 320 px wide the ranking and the control still fit the screen', async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 })
  const fm = await open(page, listing, { best: [], seeing: [] })
  await fm.getByRole('button', { name: 'Best bursts' }).click()
  const sheet = fm.getByRole('region', { name: 'Best bursts' })
  await expect(sheet.getByRole('button', { name: 'Stack the best 5' })).toBeVisible()
  expect(await sheet.evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBe(true)
  const box = await sheet.getByRole('button', { name: 'Stack the best 5' }).boundingBox()
  expect(box!.x + box!.width).toBeLessThanOrEqual(320)
})
