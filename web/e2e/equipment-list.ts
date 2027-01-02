import { expect, type Locator, type Page } from '@playwright/test'

/** Equipment opens as the drawing of the rig; the specs that work with the rows of the List ask for it, as the person's own choice would be kept. */
export const listView = (page: Page) => page.addInitScript(() => localStorage.setItem('skyctl.equipment.view', 'list'))

/** The guide camera's settings are behind the Inspector's Advanced fold, open by itself only while the guide optics are not entered (a box keeps them per camera). */
export async function openAdvanced(card: Locator) {
  // the fold decides itself (open while the optics are missing) when the scale arrives: read it after that, or it closes again under the click
  await expect(card.getByTestId('ds-guide-scale')).toContainText('″/px')
  const fold = card.locator('.disc')
  if ((await fold.getAttribute('open')) === null) await fold.locator('> summary').click()
  await expect(card.getByTestId('ds-guide-settings')).toBeVisible()
}
