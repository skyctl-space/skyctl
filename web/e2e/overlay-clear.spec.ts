import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'

// What floats over the picture never covers a chip, the status line, a button of Hide controls or another widget (UI review 2026-12-17, finding 23).

/** Every widget switched on, several of them in the same corner: the worst case the placement rule has to untangle. */
const PILED = {
  guide: { on: true, fx: 0, fy: 0, min: false }, hist: { on: true, fx: 0, fy: 0, min: false }, strip: { on: true, fx: 0, fy: 0, min: false },
  mount: { on: true, fx: 0, fy: 1, min: true }, mask: { on: true, fx: 1, fy: 1, min: true }, focus: { on: true, fx: 0, fy: 0.3, min: true },
}

/** Pairs of boxes that intersect, by name. Chips among themselves are a flex row and are not looked at. */
async function covered(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const pick = (sel: string, name: (e: Element) => string) => [...document.querySelectorAll(sel)].map((e) => ({ name: name(e), r: e.getBoundingClientRect() })).filter((x) => x.r.width > 0 && x.r.height > 0)
    const all = [
      ...pick('.hud-w', (e) => `widget ${e.getAttribute('data-hud')}`),
      ...pick('.chips-wrap .chip-item', (e) => `chip ${e.textContent}`),
      ...pick('.sbar', () => 'status bar'), ...pick('.fullbtn', () => 'Show controls'), ...pick('.fullrec', () => 'Stop'), ...pick('.rail', () => 'rail'),
    ]
    const out: string[] = []
    all.forEach((a, i) => all.slice(i + 1).forEach((b) => {
      if (a.name.startsWith('chip') && b.name.startsWith('chip')) return
      if (a.r.left < b.r.right - 0.5 && b.r.left < a.r.right - 0.5 && a.r.top < b.r.bottom - 0.5 && b.r.top < a.r.bottom - 0.5) out.push(`${a.name} / ${b.name}`)
    }))
    return out
  })
}

/** A phone picture is too small for every widget expanded: only the histogram starts open there (the status strip is one line by default), so that there is room
 *  for everything whatever the system's fonts are. */
const piled = (page: Page) => ((page.viewportSize()?.width ?? 0) < 700 ? { ...PILED, strip: { ...PILED.strip, min: true }, guide: { ...PILED.guide, min: true } } : PILED)
const layoutKey = (page: Page) => ((page.viewportSize()?.width ?? 0) < 700 ? 'hud.layout.phone' : 'hud.layout.wide')

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/ui', { data: { key: layoutKey(page), value: {} } })
  await resetSimulators(page)
})

test('no widget, chip or the status line covers another, with the controls shown and hidden', async ({ page }) => {
  await page.request.put('/api/ui', { data: { key: layoutKey(page), value: piled(page) } })
  // a blown-out picture: the clipping chip is on the picture
  await page.request.put('/api/camera/control', { data: { id: 'exposure_us', value: 500_000 } })
  await page.goto('/')
  await expect(page.locator('.chips-wrap .chip-item').first()).toBeVisible({ timeout: 15_000 })
  await expect(page.locator('.hud-w[data-hud="hist"]')).toBeVisible()
  await expect.poll(() => covered(page), { timeout: 10_000 }).toEqual([])
  await page.getByRole('button', { name: 'Hide controls' }).click()
  await expect(page.getByRole('button', { name: 'Show controls' })).toBeVisible()
  await expect.poll(() => covered(page), { timeout: 10_000 }).toEqual([])
  await page.getByRole('button', { name: 'Show controls' }).click()
  await expect.poll(() => covered(page), { timeout: 10_000 }).toEqual([])
})

test('a mount at home past the meridian gives no flip warning', async ({ page }) => {
  const status = async () => (await (await page.request.get('/api/status')).json()) as { sky_sun: { minutes_to_meridian: number }; mount: { at_home: boolean }; auto_flip: { stage: string; message: string } }
  await page.request.put('/api/site', { data: { latitude: 40, longitude: 0 } })
  const m0 = (await status()).sky_sun.minutes_to_meridian
  await page.request.put('/api/site', { data: { latitude: 40, longitude: ((((m0 + 60) / 4) % 360) + 540) % 360 - 180 } })
  expect((await page.request.post('/api/mount/home', { data: { confirm: true } })).ok()).toBe(true)
  await expect.poll(async () => (await status()).mount.at_home, { timeout: 20_000 }).toBe(true)
  await page.request.put('/api/mount/autoflip', { data: { enabled: true, record_min: 5, flip_min: 1 } })
  await page.waitForTimeout(2500) // the engine looks once a second: it has had its chance to say "late"
  const s = await status()
  expect(s.auto_flip.stage).not.toBe('late')
  expect(s.auto_flip.message).toBe('')
  await page.request.put('/api/mount/autoflip', { data: { enabled: false, record_min: 5, flip_min: 1 } })
})
