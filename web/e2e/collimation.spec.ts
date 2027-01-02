import { expect, Page, test } from '@playwright/test'
import fs from 'node:fs'
import path from 'node:path'
import { resetSimulators, stopCapture } from './reset'

// The collimation aid (issue #562) on the Focus tab, against the simulator's scene 5: a defocused star with the secondary's shadow in it, and a made-up telescope whose
// three screws move the shadow by hidden vectors (POST /api/debug/sim-collimation turns one). Simulators and synthetic rings only: never run on a real telescope.

type Next = { screw: string; quarters: number; clockwise: boolean }
type Coll = { flow: string; phase: string; turns: number; collimated: boolean; next: Next | null; before: unknown; after: unknown; offset: { pct: number } | null; teach: { kind: string; step: number; screw: string | null; quarters: number } | null }
const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { collimation?: Coll | null; capture: { state: string } }
const coll = async (page: Page) => (await status(page)).collimation ?? null
const put = (page: Page, path: string, data: unknown) => page.request.put(`/api${path}`, { data })
const post = (page: Page, path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })
const turn = (page: Page, screw: string, quarters: number) => post(page, '/debug/sim-collimation', { screw, quarters })

let setup = ''
test.describe('collimation', () => {
  test.beforeEach(async ({ page }) => {
    test.setTimeout(180_000)
    await resetSimulators(page)
    setup = `Newtonian test ${Date.now()}`
    expect((await put(page, `/optics/setups/${encodeURIComponent(setup)}`, { aperture_mm: 150, focal_length_mm: 750, focal_multiplier: 1, activate: false })).ok()).toBe(true)
    expect((await post(page, `/optics/setups/${encodeURIComponent(setup)}/apply`)).ok()).toBe(true)
    await put(page, '/profile', { id: 'other' })
    await put(page, '/camera/control', { id: 'sim_scene', value: 5 })
    await post(page, '/debug/sim-collimation', { reset: true })
  })
  test.afterEach(async ({ page }) => {
    await post(page, '/collimation/stop').catch(() => {})
    await expect.poll(async () => await coll(page)).toBeNull()
    await stopCapture(page)
    await post(page, '/debug/sim-collimation', { reset: true })
    await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
    // the saved rings are a folder at the top of the file manager, which a later test in the same server (the Files tests of ui.spec.ts) must not find
    fs.rmSync(path.resolve('.e2e-data/data/collimation'), { recursive: true, force: true })
    await put(page, '/profile', { id: 'sun_ha' })
    await page.request.delete(`/api/optics/setups/${encodeURIComponent(setup)}`)
  })
  const open = async (page: Page) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Focus/ }).click()
  }
  const startRow = async (page: Page) => {
    await open(page)
    await page.getByText('Collimation', { exact: true }).first().click()
    // the type was guessed from the setup's name: it is asked about once, before anything is taught
    await expect(page.getByTestId('collimation-start')).toBeDisabled()
    await expect(page.getByTestId('collimation-why')).toContainText('Confirm the type of telescope first')
    await page.getByTestId('collimation-confirm-yes').click()
    await expect(page.getByTestId('collimation-start')).toBeEnabled()
    return page.getByTestId('collimation-start')
  }

  test('the row is greyed with its reason on a Sun profile and during a recording, and starts on a star', async ({ page }) => {
    const start = await startRow(page)
    await put(page, '/profile', { id: 'sun_ha' })
    await expect(start).toBeDisabled()
    await expect(page.getByTestId('collimation-why')).toContainText('Collimation measures a defocused star. Pick the Planet, Moon, Deep sky or Other profile')
    await put(page, '/profile', { id: 'other' })
    await expect(start).toBeEnabled()
    // a recording: greyed, with the reason written under it
    expect((await post(page, '/capture/sequence', { name: 'collim', frames: 4000, format: 'ser' })).ok()).toBe(true)
    await expect.poll(async () => (await status(page)).capture.state).not.toBe('idle')
    await expect(start).toBeDisabled()
    await expect(page.getByTestId('collimation-why')).toContainText('Stop the recording first')
    await stopCapture(page)
    await expect(start).toBeEnabled()
  })

  test('measure only: the ring and the number on the picture, a guess on the tube, Start greyed meanwhile', async ({ page }) => {
    const start = await startRow(page)
    await start.click()
    const panel = page.getByTestId('collimation-panel')
    await expect(panel).toBeVisible()
    await expect(page.getByTestId('collimation-offset')).toContainText(/\d+\.\d %/, { timeout: 60_000 })
    // the averaged ring and its two circles are on the picture, and a chip says so on every tab
    await expect(page.getByTestId('collimation-ring')).toBeAttached()
    await expect(page.getByTestId('collimation-disc')).toBeAttached()
    await expect(page.getByTestId('collimation-shadow')).toBeAttached()
    await expect(page.getByTestId('collimation-arrow')).toBeAttached()
    await expect(page.getByRole('list', { name: /warnings and notes/i })).toContainText('Collimation')
    // Start is greyed, with the reason on its second line
    const rec = page.locator('.quick-rec').first()
    await expect(rec).toBeDisabled()
    await expect(rec).toContainText('End collimation first')
    await page.getByTestId('collimation-measure-only-btn').click()
    await expect(page.getByTestId('collimation-measure-only')).toBeVisible()
    await expect(page.getByTestId('collimation-badge')).toHaveText(/guess/i)
    await expect(page.getByTestId('collimation-guess-arrow')).toBeAttached()
    await page.getByRole('radio', { name: '?' }).click()
    await expect(page.getByTestId('collimation-guess-arrow')).toHaveCount(0)
    await page.getByRole('radio', { name: 'B' }).click()
    await expect(page.getByTestId('collimation-guess-arrow')).toBeAttached()
    await page.getByTestId('collimation-end').click()
    await expect(page.getByTestId('collimation-panel')).toHaveCount(0)
    await expect.poll(async () => await coll(page)).toBeNull()
    await expect(rec).toBeEnabled()
  })

  test('teach two screws, follow the instructions to collimated, and the rings are kept @one-viewport', async ({ page }) => {
    test.setTimeout(300_000)
    const start = await startRow(page)
    await start.click()
    await expect(page.getByTestId('collimation-offset')).toContainText(/\d+\.\d %/, { timeout: 60_000 })
    await page.getByTestId('collimation-teach').click()
    await expect(page.getByTestId('collimation-badge')).toHaveText(/step 1 of 4/i)
    await expect(page.getByTestId('collimation-mark')).toBeVisible()
    await page.getByTestId('collimation-marked').click()
    for (const screw of ['A', 'B']) {
      await expect(page.getByTestId('collimation-big')).toContainText(`Turn ${screw} a quarter turn clockwise`, { timeout: 60_000 })
      await expect(page.getByTestId('collimation-tube')).toHaveAttribute('data-hot', screw)
      await turn(page, screw, 1)
    }
    await expect(page.getByTestId('collimation-badge')).toHaveText(/learned/i, { timeout: 60_000 })
    await expect(page.getByTestId('collimation-learned-A')).toContainText('clockwise')
    await expect(page.getByTestId('collimation-learned-C')).toContainText('predicted')
    await expect(page.getByTestId('collimation-letter-A')).toBeAttached()
    await page.getByTestId('collimation-live').click()
    // as a person would: do what it says on ONE side of focus, then check the other side; the average of the two decides (a Newtonian's secondary is offset on purpose)
    for (let round = 0; ; round++) {
      expect(round).toBeLessThan(4)
      for (let i = 0; i < 14; i++) {
        await expect.poll(async () => { const c = await coll(page); return !!c?.next || (c?.turns ?? 0) > 0 && (c?.offset?.pct ?? 9) < 1.6 }, { timeout: 90_000 }).toBe(true)
        const c = (await coll(page))!
        if (!c.next) break
        const n = c.next
        await expect(page.getByTestId('collimation-next').getByTestId('collimation-big')).toContainText(`Turn ${n.screw} `)
        const seen = c.turns
        await turn(page, n.screw, n.quarters)
        await expect.poll(async () => { const d = await coll(page); return !d || d.turns > seen }, { timeout: 90_000 }).toBe(true)
      }
      await page.getByTestId('collimation-side-begin').click()
      await expect(page.getByTestId('collimation-side')).toBeVisible()
      await post(page, '/debug/sim-collimation', { side: -1 })
      await expect.poll(async () => {
        const take = page.getByTestId('collimation-side-take')
        if (await take.isVisible() && await take.isEnabled()) await take.click()
        const d = await coll(page)
        return d?.flow === 'done' || (d as unknown as { side_check?: { stage: string } })?.side_check?.stage === 'back'
      }, { timeout: 60_000 }).toBe(true)
      if ((await coll(page))!.flow === 'done') break
      await expect(page.getByTestId('collimation-side-back')).toBeVisible()
      await post(page, '/debug/sim-collimation', { side: 1 })
      await page.getByTestId('collimation-side-back-yes').click()
    }
    await expect(page.getByTestId('collimation-done')).toBeVisible({ timeout: 90_000 })
    await expect(page.getByTestId('collimation-badge')).toHaveText(/collimated/i)
    await expect(page.getByTestId('collimation-done')).toContainText(/% off centre/)
    await expect(page.getByTestId('collimation-before')).toBeVisible()
    await expect(page.getByTestId('collimation-after')).toBeVisible({ timeout: 30_000 })
    const c = (await coll(page))!
    expect(c.collimated).toBe(true)
    expect(c.offset!.pct).toBeLessThan(2)
    await page.getByTestId('collimation-end').click()
    await expect.poll(async () => await coll(page)).toBeNull()
    // what was learned is kept for the optical setup: the row says so
    await expect(page.getByText(/learned /).first()).toBeVisible()
  })

  test('a star far from the axis pauses the measure and says what to do', async ({ page }) => {
    const start = await startRow(page)
    await start.click()
    await expect(page.getByTestId('collimation-offset')).toContainText(/\d+\.\d %/, { timeout: 60_000 })
    await post(page, '/debug/sim-collimation', { star_x: 150, star_y: 0 }) // pixels from the centre of the frame
    await expect(page.getByTestId('collimation-offaxis')).toBeVisible({ timeout: 60_000 })
    await expect(page.getByTestId('collimation-badge')).toHaveText(/paused/i)
    await expect(page.getByRole('list', { name: /warnings and notes/i })).toContainText('Star off the axis: re-centre it')
    await expect(page.getByTestId('collimation-offset')).toContainText('paused while off the axis')
    await page.getByTestId('collimation-slew').click()
    await expect(page.getByRole('group', { name: /slew pad/i }).first()).toBeVisible()
  })
})
