import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { needArtifact, serveArtifact } from './skyview'
import { decideSlow, detailAttr, SLOW_RATIO, slowNow } from '../src/sky/jitProbe'
import { hostKnobs } from '../src/sky/hostKnobs'
import { SLOW_LAYERS, SLOW_MAG_LIMIT, viewLayers } from '../src/sky/views'

// Slow mode of the sky map (H0): the probe's decision is pure and tested with injected timings; the page tests use the test hook
// `window.__skyctlProbe` (read only when `navigator.webdriver` is true, i.e. under a test runner) to play a browser without its JIT.

test.describe('the decision', () => {
  test('a loop ten times slower than the native reference is slow only past the ratio', () => {
    expect(decideSlow({ js: 300, wasm: 250, ref: 10 })).toBe(true) // typed http://<LAN IP> on Safari: 25x
    expect(decideSlow({ js: 10, wasm: 8, ref: 10 })).toBe(false) // loopback: about the same as the native scan
    expect(decideSlow({ js: 30, wasm: null, ref: 10 }, SLOW_RATIO)).toBe(false)
    expect(decideSlow({ js: 10 * SLOW_RATIO, wasm: null, ref: 10 })).toBe(true)
  })
  test('a slow CPU with a JIT is not slow: everything is slower, the ratio is not', () => {
    expect(decideSlow({ js: 100, wasm: 80, ref: 40 })).toBe(false)
  })
  test('the wasm loop alone can decide, and a missing wasm or a useless clock never says slow', () => {
    expect(decideSlow({ js: 5, wasm: 200, ref: 10 })).toBe(true)
    expect(decideSlow({ js: 500, wasm: null, ref: 0 })).toBe(false)
    expect(decideSlow({ js: Number.NaN, wasm: null, ref: 10 })).toBe(false)
  })
  test('the switch: Always and Never win, Automatic follows the probe, and an unfinished probe is fast', () => {
    expect(slowNow('always', false)).toBe(true)
    expect(slowNow('never', true)).toBe(false)
    expect(slowNow('auto', true)).toBe(true)
    expect(slowNow('auto', false)).toBe(false)
    expect(slowNow('auto', null)).toBe(false)
  })
  test('what the map is asked for: nothing extra when fast, fewer layers and a star limit when slow, the person wins, and everything back afterwards', () => {
    expect(viewLayers('sheet', {})).toEqual({ horizon_fill: true })
    const on = viewLayers('sheet', { star_labels: true }, 'on')
    expect(on.mag_limit).toBe(SLOW_MAG_LIMIT)
    expect(on.star_labels).toBe(true)
    expect(on.deep_sky_labels).toBe(false)
    const back = viewLayers('sheet', {}, 'back')
    expect(back.mag_limit).toBeNull()
    for (const id of Object.keys(SLOW_LAYERS)) expect(back[id]).toBe(true)
    expect(viewLayers('frame', {}, 'back').constellation_lines).toBe(false) // the profile's own value, not the default
  })
})

test('the switch names the detail mode of the component: Automatic watches, Always starts lowered, Never never adapts', () => {
  expect(detailAttr('auto')).toBe('auto')
  expect(detailAttr('always')).toBe('low')
  expect(detailAttr('never')).toBe('off')
})

test.describe('the slow-device knobs', () => {
  test('idle is slowed everywhere, a phone caps draws and resolution, slow mode caps them hard, and a fast desktop is uncapped', () => {
    expect(hostKnobs(false, false)).toEqual({ 'idle-fps': '4', 'max-fps': null, 'gesture-fps': null, 'pixel-ratio': null })
    expect(hostKnobs(true, false)).toEqual({ 'idle-fps': '4', 'max-fps': '30', 'gesture-fps': null, 'pixel-ratio': '2' })
    for (const phone of [false, true]) expect(hostKnobs(phone, true)).toEqual({ 'idle-fps': '4', 'max-fps': '15', 'gesture-fps': '10', 'pixel-ratio': '1' })
  })
})

const setProbe = (page: Page, p: { js: number; ref: number; wasm?: number } | null) =>
  page.addInitScript((v) => { if (v) (window as unknown as { __skyctlProbe: unknown }).__skyctlProbe = v }, p)
const chip = (page: Page) => page.getByTestId('sky-slow-chip')
const detailChip = (page: Page) => page.getByTestId('sky-detail-chip')

test.describe('slow mode on the page', () => {
  test.setTimeout(120_000)
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
    await page.addInitScript(() => { localStorage.removeItem('rf-sky-slow'); localStorage.removeItem('rf-sky-recents'); localStorage.removeItem('rf-sky-panel') })
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

  test('a browser the probe finds fast gets no chip and no change', async ({ page }) => {
    await setProbe(page, { js: 10, wasm: 8, ref: 10 })
    await page.goto('/#sky')
    await expect(page.getByTestId('sky-map')).toBeVisible()
    await page.waitForTimeout(500)
    await expect(chip(page)).toHaveCount(0)
  })

  test('a slow probe shows the chip with the help link; it closes for the visit and never blocks the map; the page does not scroll', async ({ page }) => {
    await setProbe(page, { js: 300, wasm: 250, ref: 10 })
    await page.goto('/#sky')
    await expect(chip(page)).toBeVisible({ timeout: 30_000 })
    await expect(chip(page)).toContainText('Slow mode: this page is not secure')
    await expect(chip(page).getByRole('link', { name: 'How to speed it up' })).toHaveAttribute('href', /docs\/guide\/sky\.md#slow-mode$/)
    const box = (await chip(page).boundingBox())!
    const vp = page.viewportSize()!
    expect(box.x).toBeGreaterThanOrEqual(0)
    expect(box.x + box.width).toBeLessThanOrEqual(vp.width)
    expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight && document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
    await expect(page.getByTestId('sky-search')).toBeVisible() // the chip hides nothing the person needs
    await page.getByTestId('sky-slow-close').click()
    await expect(chip(page)).toHaveCount(0)
  })

  test('the Settings switch: Always shows the chip without a probe, Never hides it, Automatic goes back to the probe', async ({ page }) => {
    await setProbe(page, { js: 300, wasm: 250, ref: 10 })
    await page.goto('/#settings/sky')
    const seg = page.getByTestId('sky-slow-setting').getByRole('radio')
    await expect(seg).toHaveCount(3)
    await page.getByRole('radio', { name: 'Never' }).click()
    expect(await page.evaluate(() => localStorage.getItem('rf-sky-slow'))).toBe('never')
    await page.goto('/#sky')
    await expect(page.getByTestId('sky-map')).toBeVisible()
    await page.waitForTimeout(500)
    await expect(chip(page)).toHaveCount(0)
    await page.goto('/#settings/sky')
    await page.getByRole('radio', { name: 'Always' }).click()
    await page.goto('/#sky')
    await expect(chip(page)).toContainText('Slow mode is on')
    await page.goto('/#settings/sky')
    await page.getByRole('radio', { name: 'Automatic' }).click()
    expect(await page.evaluate(() => localStorage.getItem('rf-sky-slow'))).toBeNull()
  })

  test('the knobs reach the component: labels and the star limit while slow, and back to the defaults when switched off', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await setProbe(page, { js: 300, wasm: 250, ref: 10 })
    await page.goto('/#sky')
    const el = page.locator('sky-view')
    await expect.poll(() => page.getByTestId('sky-map').getAttribute('data-state'), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => el.evaluate((e: any) => [e.layers.mag_limit, e.layers.star_labels, e.layers.deep_sky_labels, e.layers.constellation_names]), { timeout: 30_000 }).toEqual([SLOW_MAG_LIMIT, false, false, false]) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.evaluate(() => localStorage.setItem('rf-sky-slow', 'never'))
    await page.evaluate(() => window.dispatchEvent(new Event('skyctl-slow-setting')))
    await expect.poll(() => el.evaluate((e: any) => [e.layers.mag_limit, e.layers.star_labels, e.layers.constellation_names]), { timeout: 30_000 }).toEqual([null, true, true]) // eslint-disable-line @typescript-eslint/no-explicit-any
  })

  test('the component lowers its detail by itself: one chip with Why, closes for the visit, and never shows beside the slow-mode chip', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await setProbe(page, { js: 10, wasm: 8, ref: 10 })
    await page.goto('/#sky')
    const el = page.locator('sky-view')
    await expect.poll(() => page.getByTestId('sky-map').getAttribute('data-state'), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => el.getAttribute('detail')).toBe('auto') // Slow mode's Automatic
    await expect(detailChip(page)).toHaveCount(0)
    const say = (lowered: boolean) => el.evaluate((e, l) => e.dispatchEvent(new CustomEvent('sky-detail', { detail: { level: l ? 2 : 0, lowered: l, mode: 'auto' } })), lowered)
    await say(true)
    await expect(detailChip(page)).toContainText('Drawn less finely to keep up on this device')
    await expect(detailChip(page).getByRole('link', { name: 'Why' })).toHaveAttribute('href', /docs\/guide\/sky\.md#slow-mode$/)
    await page.getByTestId('sky-detail-close').click()
    await expect(detailChip(page)).toHaveCount(0)
    await say(false)
    await say(true)
    await expect(detailChip(page)).toHaveCount(0) // once per visit
    await page.evaluate(() => localStorage.setItem('rf-sky-slow', 'never'))
    await page.evaluate(() => window.dispatchEvent(new Event('skyctl-slow-setting')))
    await expect.poll(() => el.getAttribute('detail')).toBe('off')
    await page.evaluate(() => localStorage.setItem('rf-sky-slow', 'always'))
    await page.evaluate(() => window.dispatchEvent(new Event('skyctl-slow-setting')))
    await expect.poll(() => el.getAttribute('detail')).toBe('low')
  })
})
