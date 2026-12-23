import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { overflowing } from './overflow'

// Review (mockup deep-sky/visual/09-review): what the night made. A real hand run on the simulators, and the plan view with the box's answers given by
// the test (a cloud and two nights cannot be had from the simulators in seconds).
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' })
  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
  await page.request.post('/api/camera/close')
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const panel = (page: Page, id: string) => page.locator(`[data-panel="ds.${id}"]`)
const status = async (page: Page) => (await page.request.get('/api/status')).json()

test('a hand run is what the night made: its frames, the picture, the download; files are browsed from Settings > Storage', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone has no docks')
  await page.request.post('/api/camera/open', { data: { driver: 'simulator', id: 'sim0' } })
  await expect.poll(async () => !!(await status(page)).camera).toBe(true)
  const before = (await status(page)).hand_run?.run_id ?? null
  await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { frames: 3, seconds: 0.2, format: 'fits' } })).ok(), { timeout: 30_000 }).toBe(true)
  await expect.poll(async () => { const h = (await status(page)).hand_run; return h && h.run_id !== before ? h.state : 'not started' }, { timeout: 60_000 }).toBe('done')
  await expect.poll(async () => (await status(page)).capture.state, { timeout: 30_000 }).toBe('idle')
  const answer = async () => (await page.request.get('/api/run/active/frames')).json()
  await expect.poll(async () => (await answer()).frames.length, { timeout: 30_000 }).toBe(3)
  const first = (await answer()).frames[0]
  expect(first.size).toBeGreaterThan(1000)
  // the large picture, and the night's folders in one .tar with their paths
  await expect.poll(async () => (await page.request.get(`/api/run/active/frames/1/thumb.jpg?size=large`)).status(), { timeout: 30_000 }).toBe(200)
  const folder = first.file.split('/').slice(0, -1).join('/')
  const made = await (await page.request.post('/api/files/archive', { data: { folders: [folder] } })).json()
  expect(made.files).toBeGreaterThanOrEqual(3)
  expect((await page.request.post('/api/files/archive', { data: { folders: ['../etc'] } })).status()).toBe(400)

  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/review')
  const review = panel(page, 'night_review')
  await expect(review.getByTestId('ds-review-picture').locator('img')).toBeVisible()
  await expect(review.getByTestId('ds-review-strip').getByRole('button').first()).toBeVisible()
  await expect(panel(page, 'review_files').getByTestId('ds-review-files')).toContainText(/frames? · .* free/)
  const download = page.waitForEvent('download')
  await review.getByTestId('ds-review-download').click()
  expect((await download).suggestedFilename()).toMatch(/\.tar$/)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  await panel(page, 'review_files').getByTestId('ds-review-storage').click()
  await expect(page.getByTestId('storage-frames-left')).toContainText(/more frames? of .* of exposure/)
  await page.getByTestId('storage-manage-files').click()
  await expect(page.getByRole('dialog', { name: 'Files' })).toBeVisible()
})

const PLAN = '7d0b4c11-2a1e-4f0a-9c55-0a2b7f1d9e01'
const block = (filter: string, count: number) => ({ id: `b-${filter}`, enabled: true, filter, exposure_s: 120, count })
const targets = [
  { id: 't1', object: { id: 'dso:NGC 1499', name: 'California Nebula' }, blocks: [block('Ha', 120)] },
  { id: 't2', object: { id: 'dso:NGC 2237', name: 'Rosette Nebula' }, blocks: [block('S', 30), block('O', 30)] },
]
const RUN = 'run_review_now', OLD = 'run_review_old'
const CLOUD = [33, 76]
// 85 frames of 120 s; two under cloud
const frames = (kept: Set<string>) => Array.from({ length: 85 }, (_, i) => {
  const n = i + 1, cloud = CLOUD.includes(n), put = kept.has(`f${n}`)
  return { n, file: `2026-12-22/California/f${n}.fits`, node: 't1.b-Ha.expose', filter: 'Ha', t: new Date(Date.now() - (86 - n) * 130_000).toISOString().slice(0, 19), exposure_s: 120, temp_c: 0,
    hfr_px: cloud ? 3.9 : n === 61 ? 2 : 2.2 + (n % 5) / 10, stars: cloud ? 610 : 1500 + ((n * 37) % 300), size: 52_000_000, left_out: cloud && !put ? { reason: 'few_stars' } : null, put_back: put }
})
// a star field in the place of the frame's picture
const picture = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 372 300"><rect width="372" height="300" fill="#0a0a0a"/><ellipse cx="190" cy="150" rx="130" ry="48" fill="#3a3a3a" transform="rotate(-25 190 150)"/>${Array.from({ length: 140 }, (_, i) => `<circle cx="${(i * 97) % 372}" cy="${(i * 53) % 300}" r="${i % 9 === 0 ? 2 : 0.8}" fill="#ddd"/>`).join('')}</svg>`

async function mockNight(page: Page) {
  const kept = new Set<string>()
  const yesterday = new Date(Date.now() - 8 * 86_400_000).toISOString()
  // the run started now: a start some hours back is last night's between local noon and that many hours later, and Review then shows none of it as tonight's
  const now = new Date().toISOString()
  const doc = { id: PLAN, rev: 1, name: 'Winter', form: { targets } }
  await page.route('**/api/plans', (r) => r.fulfill({ json: { plans: [{ id: PLAN, name: 'Winter', rev: 1, targets: 2 }], active: PLAN } }))
  await page.route(`**/api/plans/${PLAN}`, (r) => r.fulfill({ json: doc, headers: { ETag: '"1"' } }))
  await page.route(`**/api/plans/${PLAN}/check**`, (r) => r.fulfill({ json: { plan_id: PLAN, rev: 1, night: null, blocking: [], warnings: [], targets: [], dark: null, sky_checked: false, sky_note: null, totals: { targets: 2, frames: 180, exposure_s: 21600 } } }))
  await page.route(`**/api/plans/${PLAN}/progress`, (r) => r.fulfill({ json: { plan_id: PLAN, targets: [
    { id: 't1', object_id: 'dso:NGC 1499', name: 'California Nebula', goal_h: { Ha: 10 }, nights: [{ run_id: OLD, started: yesterday, kept_s: { Ha: 11400 } }, { run_id: RUN, started: now, kept_s: { Ha: (83 + kept.size) * 120 } }] },
    { id: 't2', object_id: 'dso:NGC 2237', name: 'Rosette Nebula', goal_h: {}, nights: [] },
  ] } }))
  await page.route('**/api/run/*/frames', (r) => {
    // a real run an earlier test left on the box is not part of this night
    const url = r.request().url(), old = url.includes(OLD)
    if (!old && !url.includes(RUN)) return r.fulfill({ status: 404, json: { error: 'no such run' } })
    return r.fulfill({ json: { run_id: old ? OLD : RUN, targets: targets.map((x) => ({ id: x.id, object_id: x.object.id, name: x.object.name })), frames: old ? frames(new Set()).slice(0, 20) : frames(kept), pending: 0 } })
  })
  await page.route('**/api/run/*/frames/keep', (r) => {
    const { file, keep } = r.request().postDataJSON() as { file: string; keep: boolean }
    const name = file.split('/').pop()!.replace('.fits', '')
    if (keep) kept.add(name); else kept.delete(name)
    return r.fulfill({ json: { run_id: RUN, file, put_back: keep } })
  })
  await page.route('**/api/run/*/frames/*/thumb.jpg**', (r) => r.fulfill({ body: picture, contentType: 'image/svg+xml' }))
}

test('a target\'s night: light against the plan and the goal, a cloud in the plot, Put back, and the red theme', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'the phone reads it: the next test')
  await mockNight(page)
  await page.setViewportSize({ width: 1180, height: 820 })
  await page.goto('/#/review')
  const review = panel(page, 'night_review')
  await expect(review.getByRole('heading', { name: 'California Nebula' })).toBeVisible()
  await expect(review.getByTestId('ds-review-kept')).toContainText('2 h 46 min')
  await expect(review.getByTestId('ds-review-bar')).toContainText('2 h 46 min of 4 h 0 min')
  await expect(review.getByTestId('ds-review-all')).toContainText('goal 10 h 0 min of Ha')
  await expect(review.getByTestId('ds-review-goal')).toContainText('5 h 56 min of 10 h 0 min')
  await expect(review.getByTestId('ds-review-counts')).toContainText('Kept 83 · left out 2')
  await expect(review.getByTestId('ds-review-picture')).toContainText('Best: frame 61 · HFR 2.0')
  await expect(review.getByTestId('ds-review-leftout')).toHaveCount(2)
  await expect(review.getByTestId('ds-review-leftout').first()).toContainText('610 stars: cloud?')
  await expect(panel(page, 'review_tonight').getByTestId('ds-review-target')).toHaveCount(2)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
  if (process.env.REVIEW_SHOTS) await page.screenshot({ path: `${process.env.REVIEW_SHOTS}/review-night.png` })

  await review.getByTestId('ds-review-leftout').first().getByRole('button', { name: 'Put back' }).click()
  await expect(review.getByTestId('ds-review-counts')).toContainText('Kept 84 · left out 1')
  await expect(review.getByTestId('ds-review-kept')).toContainText('2 h 48 min')
  await review.getByRole('button', { name: 'Undo' }).click()
  await expect(review.getByTestId('ds-review-counts')).toContainText('Kept 83 · left out 2')

  // the plot steps with the arrows, and the picture follows
  await review.getByTestId('ds-review-plot').press('ArrowRight')
  await expect(review.getByTestId('ds-review-picture')).toContainText('Frame 62')
  // the other target of the night has nothing yet
  await panel(page, 'review_tonight').getByRole('button', { name: /Rosette Nebula/ }).click()
  await expect(review.getByTestId('ds-review-picture')).toContainText('No frames of this target')
  await panel(page, 'review_tonight').getByRole('button', { name: /California/ }).click()

  await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'red' } })
  await page.reload()
  await expect(review.getByTestId('ds-review-counts')).toContainText('left out 2')
  if (process.env.REVIEW_SHOTS) {
    await page.screenshot({ path: `${process.env.REVIEW_SHOTS}/review-red.png` })
    await page.request.put('/api/ui', { data: { key: 'ui.theme', value: 'night' } })
    for (const [name, width, height] of [['ipad-portrait', 820, 1180], ['desktop', 1440, 900]] as const) {
      await page.setViewportSize({ width, height })
      await page.reload()
      await expect(review.getByTestId('ds-review-counts')).toBeVisible()
      await page.screenshot({ path: `${process.env.REVIEW_SHOTS}/review-${name}.png` })
    }
  }
  // a tablet held upright has no right column: the targets and the files follow the page
  await page.setViewportSize({ width: 820, height: 1180 })
  await expect(review.getByTestId('ds-review-beside').getByTestId('ds-review-target')).toHaveCount(2)
  for (const [width, height] of [[820, 1180], [1440, 900]]) {
    await page.setViewportSize({ width, height })
    expect((await overflowing(page)).filter((o) => !o.clippedBy), `${width}x${height}`).toEqual([])
  }
})

test('a phone reads Review and edits nothing', async ({ page }, info) => {
  test.skip(!info.project.name.includes('phone'), 'the phone only')
  await mockNight(page)
  await page.goto('/#/review')
  await page.getByTestId('ds-nav-more').click()
  await page.getByTestId('phone-more').getByRole('button', { name: 'What the night made' }).click()
  await expect(page.getByTestId('ds-review-counts')).toContainText('left out 2')
  await expect(page.getByRole('button', { name: 'Put back' })).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})
