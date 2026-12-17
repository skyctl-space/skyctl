import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture, tool } from './reset'

// Choosing a region: Cancel is its own, unmistakable control. It is at least 44 px, at least 12 px from every other button (above all Apply region,
// Centre and Full frame), and it leaves the selection with nothing applied. A phone at 390 and 320 px wide, and a desktop.
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()

test.afterEach(async ({ page }) => { await stopCapture(page) })
test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await put(page, '/camera/roi', { x: 100, y: 60, width: 400, height: 300 })
  await expect.poll(async () => (await status(page)).camera?.width ?? 0, { timeout: 10_000 }).toBe(400)
})

async function enter(page: Page) {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await (await tool(page, page.getByRole('navigation', { name: 'Picture panels and tools' }).getByRole('button', { name: 'Region…' }))).click()
  await expect(page.getByTestId('region-select')).toBeVisible()
  await expect.poll(async () => (await status(page)).camera.width, { timeout: 10_000 }).toBe(1280)
}

const gap = (a: { x: number; y: number; width: number; height: number }, b: { x: number; y: number; width: number; height: number }) => {
  const dx = Math.max(b.x - (a.x + a.width), a.x - (b.x + b.width), 0)
  const dy = Math.max(b.y - (a.y + a.height), a.y - (b.y + b.height), 0)
  return Math.hypot(dx, dy)
}

for (const vp of [{ name: 'phone 390', width: 390, height: 844 }, { name: 'phone 320', width: 320, height: 640 }, { name: 'desktop', width: 1280, height: 800 }]) {
  test(`${vp.name}: Cancel is 44 px, 12 px from every other button, and applies nothing`, async ({ page }, info) => {
    test.skip(info.project.name !== 'phone', 'sizes are set in each test; one project is enough')
    await page.setViewportSize({ width: vp.width, height: vp.height })
    await enter(page)
    const cancel = page.getByTestId('region-panel').getByRole('button', { name: 'Cancel' })
    await expect(cancel).toBeVisible()
    const box = (await cancel.boundingBox())!
    expect(box.height).toBeGreaterThanOrEqual(44)
    expect(box.width).toBeGreaterThanOrEqual(44)
    const inView = box.y >= 0 && box.y + box.height <= vp.height && box.x >= 0 && box.x + box.width <= vp.width
    expect(inView, 'Cancel is on the screen').toBe(true)
    await page.screenshot({ path: `test-results/region-cancel-${vp.name.replace(' ', '-')}.png` })
    // every other visible button on the page
    const others = page.getByRole('button').filter({ hasNot: cancel })
    const n = await others.count()
    for (let i = 0; i < n; i++) {
      const b = await others.nth(i).boundingBox()
      if (!b || b.width === 0 || (b.x === box.x && b.y === box.y)) continue
      // a button scrolled out of sight under the sticky bottom bar is not on the screen: only what a finger can reach counts
      if (!(await others.nth(i).evaluate((el) => { const r = el.getBoundingClientRect(); const top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return !!top && el.contains(top) }))) continue
      const name = (await others.nth(i).innerText()).trim() || (await others.nth(i).getAttribute('aria-label')) || `#${i}`
      expect(gap(box, b), `Cancel to "${name}"`).toBeGreaterThanOrEqual(12)
    }
    expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight + 1)).toBe(true)
    // it applies nothing: the earlier region is back
    await cancel.click()
    await expect(page.getByTestId('region-panel')).toHaveCount(0)
    await expect(page.getByTestId('region-done')).toHaveCount(0)
    await expect.poll(async () => (await status(page)).roi).toMatchObject({ x: 100, y: 60, width: 400, height: 300 })
    await expect.poll(async () => (await status(page)).camera.width).toBe(400)
  })
}
