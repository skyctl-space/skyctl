import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// French and the pseudo-locale (ADR 0053). The French texts in fr.json are a starter set for this test until stage 2 (#337) translates the
// whole page and a native speaker reads it. The pseudo-locale (`qps`: every text longer and accented) is how the layout is checked for the
// 20 to 30 % that French and Spanish take over English: the fixed screen and the narrow phone must still hold.

test.describe('French', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })

  test('chosen in the header from an English browser: the tabs change at once and the choice is kept', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('lang', 'en')
    await page.getByTestId('lang-switch').selectOption('fr')
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr')
    for (const tab of ['Caméra', 'Mise au point', 'Pointage', 'Suivi', 'Enregistrement', 'Plus']) await expect(page.getByRole('tab', { name: new RegExp(`^${tab}`) })).toBeVisible()
    await expect(page.getByTestId('lang-switch')).toHaveAttribute('title', 'Langue')
    await page.reload()
    await expect(page.getByRole('tab', { name: /^Enregistrement/ })).toBeVisible()
    // Automatic goes back to the browser's language (English here)
    await page.getByRole('tab', { name: /^Plus/ }).click()
    await page.getByText('Langue', { exact: true }).first().click()
    await page.getByTestId('lang-pick').selectOption('auto')
    await expect(page.getByRole('tab', { name: /^Record/ })).toBeVisible()
  })

  test('the pseudo-locale: long accented texts, and the page still fits (no scroll, nothing wider than the screen)', async ({ page }) => {
    await page.addInitScript(() => localStorage.setItem('rf-lang', 'qps'))
    await page.goto('/')
    await expect(page.getByRole('tab').first()).toBeVisible()
    // the tab names are the pseudo-localised English: accented and longer
    expect(await page.getByRole('tab').first().innerText()).toMatch(/[éáöüçñ]/)
    for (const tab of ['tab-camera', 'tab-aim', 'tab-record', 'tab-more']) {
      await page.locator(`#${tab}`).click()
      const over = await page.evaluate(() => {
        const e = document.scrollingElement!
        return { x: e.scrollWidth - e.clientWidth, y: e.scrollHeight - e.clientHeight }
      })
      expect(over.x, `${tab}: the page grew sideways`).toBeLessThanOrEqual(1)
      expect(over.y, `${tab}: the page scrolls`).toBeLessThanOrEqual(1)
    }
  })
})
