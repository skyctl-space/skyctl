import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// Card chrome (cohesion K3): in a default layout a column holds at most three cards, a strip has a live summary (its badge), and the help that used to be a
// line under a control is behind a small i. Runs on the deep-sky server against the simulators.
test.beforeEach(async ({ page }) => {
  await page.goto('/')
  await resetSimulators(page)
  await page.request.put('/api/box', { data: { mode: 'deepsky' } })
})
test.afterEach(async ({ page }) => {
  await page.request.put('/api/box', { data: { mode: 'solar' } })
})

const sizes = [{ name: 'desktop', width: 1440, height: 900 }, { name: 'laptop', width: 1100, height: 720 }, { name: 'tablet landscape', width: 1180, height: 820 }]
const workspaces = ['monitor', 'plan', 'frame', 'sequence', 'equipment', 'review', 'logs']

for (const size of sizes) {
  test(`${size.name}: no column holds more than three cards and every strip has its summary`, async ({ page }, info) => {
    test.skip(info.project.name.includes('phone'), 'a phone has no columns')
    await page.setViewportSize({ width: size.width, height: size.height })
    for (const ws of workspaces) {
      await page.goto(`/#/${ws}`)
      await expect(page.getByTestId('deepsky')).toBeVisible()
      await expect(page.locator('[data-panel]').first()).toBeVisible()
      const right = page.locator('.ws-right [data-panel]')
      expect(await right.count(), `${ws} at ${size.name}`).toBeLessThanOrEqual(3)
      for (const strip of await page.locator('.pf.strip').all()) {
        await expect(strip.locator('.badge'), `${ws}: ${await strip.getAttribute('data-panel')}`).toHaveCount(1)
      }
    }
  })
}

test('a help line behind the small i: the Mount commands card says what it lists only when asked', async ({ page }, info) => {
  test.skip(info.project.name.includes('phone'), 'a phone has no Logs card')
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/#/logs')
  const card = page.locator('[data-panel="ds.mount_log"]')
  await expect(card).toBeVisible()
  await expect(card).not.toContainText('The last 100 commands and replies')
  await card.getByRole('button', { name: 'What is Mount commands?' }).click()
  await expect(page.getByRole('dialog', { name: 'Mount commands' })).toContainText('The last 100 commands and replies, newest first')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog', { name: 'Mount commands' })).toHaveCount(0)
})
