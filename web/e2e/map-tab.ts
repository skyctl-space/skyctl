import { expect, Page } from '@playwright/test'

/**
 * Presses a tab (Target, Plan, Inspector) of the map panel, in its docked rail or in its sheet. The panel is a sheet until it is 880 px wide, and it may still be
 * one for a moment after the page opens (the column beside it hides by a width rule): so the sheet is not read once and believed, the whole step is tried again.
 */
export async function openTab(page: Page, id: 'target' | 'plan' | 'inspector') {
  await expect(async () => {
    // a sheet at its peek has no tabs: the handle lifts it
    const peek = page.locator('[data-testid="ds-sheet"][data-h="peek"]')
    if (await peek.count()) await peek.getByTestId('ds-sheet-handle').click({ timeout: 1000 })
    await page.getByTestId(`ds-tab-${id}`).click({ timeout: 1000 })
  }).toPass()
}
