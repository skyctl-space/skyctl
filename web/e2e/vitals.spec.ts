import { expect, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// ADR 0078, PR A: the vitals strip (five fixed cells) and the strip under the picture that is 58 px in every state.
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

test('the vitals strip has five cells, a cell that does not apply says why, and a tap opens the tab that fixes it', async ({ page }) => {
  await page.goto('/')
  const vitals = page.getByTestId('vitals')
  await expect(vitals).toBeVisible()
  await expect(vitals.locator('button')).toHaveCount(5)
  expect(await vitals.locator('button').evaluateAll((els) => els.map((e) => e.getAttribute('data-vital')))).toEqual(['guide', 'buffer', 'drops', 'free', 'flip'])
  // it is fixed: a row of its own right under the picture, never on it
  const live = (await page.locator('.live').boundingBox())!
  const v = (await vitals.boundingBox())!
  expect(v.y).toBeGreaterThanOrEqual(live.y + live.height - 1) // below the picture (a picture that is narrower than its slot is centred in it, so there can be a gap)
  // no mount: Guide and Flip stay in place, greyed, and a tap says why
  await page.request.post('/api/mount/disconnect', { data: {} })
  const guide = vitals.locator('[data-vital="guide"]')
  await expect(guide).toHaveAttribute('aria-disabled', 'true')
  await guide.click({ force: true }) // greyed, not disabled: a tap says why (Playwright treats aria-disabled as disabled)
  await expect(vitals.getByRole('status')).toContainText('connect the mount first')
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  // a cell that applies opens its tab
  await vitals.locator('[data-vital="free"]').click()
  await expect(page.getByRole('tab', { name: /^Record/ })).toHaveAttribute('aria-selected', 'true')
})

test('the strip under the picture is 58 px in every state and the picture keeps its size', async ({ page }) => {
  await page.goto('/')
  const strip = page.locator('.strip')
  const live = page.locator('.live')
  await expect(page.getByRole('button', { name: /^Start/ })).toBeVisible()
  // the first picture (and the fonts) arrive after the buttons: the picture's size is the one to compare with only once two looks in a row agree
  let last = ''
  await expect.poll(async () => {
    const h = (await strip.boundingBox())!.height
    const l = (await live.boundingBox())!
    const now = `${Math.round(h)} ${Math.round(l.width)}x${Math.round(l.height)}`
    const settled = now === last && Math.round(h) === 58
    last = now
    return settled ? 'settled' : `still moving: strip and picture were ${now} (strip must be 58)`
  }, { intervals: [150], timeout: 15_000 }).toBe('settled')
  const h0 = (await strip.boundingBox())!.height
  const l0 = (await live.boundingBox())!
  expect(Math.round(h0)).toBe(58)
  const same = async (what: string) => {
    expect(Math.round((await strip.boundingBox())!.height), what).toBe(58)
    const l = (await live.boundingBox())!
    expect([Math.round(l.width), Math.round(l.height)], what).toEqual([Math.round(l0.width), Math.round(l0.height)])
  }
  await page.request.post('/api/capture/sequence', { data: { name: 'strip58', frames: 3000, format: 'ser' } })
  await expect(page.locator('.recbar')).toContainText('Recording')
  await same('recording')
  await page.getByRole('button', { name: 'Stop', exact: true }).click()
  await expect(page.getByRole('alertdialog', { name: 'Stop recording?' })).toContainText('No send home, no power off')
  await same('stop asked')
  await page.getByRole('button', { name: 'Keep recording' }).click()
  await page.getByRole('button', { name: 'Pause', exact: true }).click()
  // pausing a SER closes its file first: the bar says "Saving: finishing the files" until the flush is done, which takes a while on a busy runner
  await expect(page.locator('.recbar')).toContainText('Paused', { timeout: 30_000 })
  await same('paused')
  // why it is paused is behind a tap on the text
  await page.locator('.recbar .t2-tap').click()
  await expect(page.locator('.rec-why')).toContainText('You paused this recording')
  await same('paused, reason open')
  await page.getByRole('button', { name: 'End recording' }).click()
})

// the picture of a square sensor is narrow: the vitals strip lies under it, across the whole picture column, and never on the picture
for (const lang of ['en-US', 'fr-FR', 'es-ES']) {
  test(`the vitals strip never covers the picture and its labels never overlap (${lang})`, async ({ page }) => {
    test.slow()
    await page.addInitScript((l) => { Object.defineProperty(navigator, 'language', { get: () => l }); Object.defineProperty(navigator, 'languages', { get: () => [l] }) }, lang)
    await page.goto('/')
    const vitals = page.getByTestId('vitals')
    await expect(vitals).toBeVisible()
    // one cell in the warning tone (the page's .warn paragraph rule once pushed it down by its margin)
    await vitals.locator('[data-vital="flip"]').evaluate((e) => { e.classList.remove('off', 'info', 'ok'); e.classList.add('warn') })
    for (const [w, h] of [[390, 844], [360, 740], [320, 640]]) {
      await page.setViewportSize({ width: w, height: h })
      await page.locator('.live-wrap').evaluate((e) => e.style.setProperty('--ar', '1')) // a square sensor: the narrowest picture
      await expect.poll(async () => { const a = (await page.locator('.live').boundingBox())!; const b = (await vitals.boundingBox())!; return b.y - (a.y + a.height) }, { message: `${w}x${h}` }).toBeGreaterThanOrEqual(-0.5)
      const live = (await page.locator('.live').boundingBox())!
      const v = (await vitals.boundingBox())!
      expect(v.x, `${w}: as wide as the screen's picture column`).toBeLessThan(live.x)
      expect(v.width).toBeGreaterThanOrEqual(live.width)
      const tops = await vitals.locator('.vt').evaluateAll((cells) => cells.map((c) => Math.round(c.getBoundingClientRect().y)))
      expect(new Set(tops).size, `${w} ${lang}: the five cells sit on one line`).toBe(1)
      const labels = await vitals.locator('.vt').evaluateAll((cells) => cells.map((c) => {
        const l = c.querySelector('.vl')!.getBoundingClientRect(); const icon = c.querySelector('svg')?.getBoundingClientRect(); const cell = c.getBoundingClientRect()
        return { x: l.x, r: l.right, cx: cell.x, cr: cell.right, icon: icon ? { x: icon.x, r: icon.right } : null, clipped: (c.querySelector('.vl') as HTMLElement).scrollWidth > (c.querySelector('.vl') as HTMLElement).clientWidth }
      }))
      for (let i = 0; i < labels.length; i++) {
        const a = labels[i]
        expect(a.x, `${w} ${lang} label ${i} inside its cell`).toBeGreaterThanOrEqual(a.cx - 0.5)
        expect(a.r, `${w} ${lang} label ${i} inside its cell`).toBeLessThanOrEqual(a.cr + 0.5)
        if (a.icon) expect(a.icon.r, `${w} ${lang} icon ${i} before its label`).toBeLessThanOrEqual(a.x + 0.5)
        expect(a.clipped, `${w} ${lang} label ${i} is whole`).toBe(false)
        if (i) expect(a.x, `${w} ${lang} label ${i} after the previous`).toBeGreaterThanOrEqual(labels[i - 1].r)
      }
    }
  })
}
