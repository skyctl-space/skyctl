import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// A tablet held upright (744 to 834 px wide) has the phone's one-column layout, but the rule that gives the picture its height stopped at 699 px: the tab
// panel took the whole column and the live picture was squeezed to nothing on every tab.
for (const [w, h] of [[744, 1133], [820, 1180], [834, 1194]] as const) {
  test.describe(`${w} x ${h} upright tablet`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== 'phone', 'sets its own size: once is enough'); await resetSimulators(page) })

    test('the picture keeps its share of the screen on every tab, and the panel keeps its own', async ({ page }) => {
      await page.goto('/')
      for (const tab of ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) {
        await page.getByRole('tab', { name: new RegExp(`^${tab}`) }).click()
        await expect(page.locator(`.app[data-tab="${tab.toLowerCase()}"]`)).toBeVisible()
        const slot = await page.locator('.live-slot').boundingBox()
        const panel = await page.locator('.panel').boundingBox()
        expect(slot!.height, `${tab}: picture`).toBeGreaterThan(h * 0.22)
        expect(panel!.height, `${tab}: panel`).toBeGreaterThan(h * 0.25)
        // nothing overlaps, and the page does not scroll
        expect(slot!.y + slot!.height, tab).toBeLessThanOrEqual(panel!.y + 1)
        expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight), tab).toBe(true)
      }
    })
  })
}
