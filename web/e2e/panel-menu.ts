import { expect, Page } from '@playwright/test'

/**
 * A card that no default layout places (a strip with no live summary, or one that belongs to a later design: cohesion K3) is brought back from the menu of
 * any card of the workspace ("Show <panel>"), the way a person does it, and opened. Does nothing when it is already there.
 */
export async function showPanel(page: Page, id: string, via: string) {
  const card = page.locator(`[data-panel="ds.${id}"]`)
  if (!(await card.count())) {
    await page.locator(`[data-panel="ds.${via}"]`).getByRole('button', { name: /^Menu of/ }).click()
    await page.getByTestId(`pm-show-ds.${id}`).click()
    await expect(card).toBeVisible()
  }
  const toggle = page.getByTestId(`pc-ds.${id}`)
  if ((await toggle.count()) && (await toggle.getAttribute('aria-expanded')) === 'false') await toggle.click()
}
