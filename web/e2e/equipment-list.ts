import { expect, type Locator, type Page } from '@playwright/test'

/** Equipment opens as the drawing of the rig; the specs that work with the rows of the List ask for it, as the person's own choice would be kept. */
export const listView = (page: Page) => page.addInitScript(() => localStorage.setItem('skyctl.equipment.view', 'list'))

/** The guide camera's settings are behind the Inspector's Advanced fold, open by itself only while the guide optics are not entered (a box keeps them per camera). */
export async function openAdvanced(card: Locator) {
  await expect(card.getByTestId('ds-guide-scale')).toBeVisible()
  const fold = card.locator('.disc')
  // the fold decides itself (open while the optics are missing) when the scale arrives: let it settle, or it closes again under the click
  let same = 0
  let last = await fold.getAttribute('open')
  while (same < 4) {
    await fold.page().waitForTimeout(250)
    const now = await fold.getAttribute('open')
    same = now === last ? same + 1 : 0
    last = now
  }
  if (last === null) await fold.locator('> summary').click()
  await expect(card.getByTestId('ds-guide-settings')).toBeVisible()
}
