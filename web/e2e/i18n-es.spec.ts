import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// Spanish (ADR 0052): the language follows the browser's, can always be changed, is kept on this device, and a server notice is shown in it.
// The other specs run in English (playwright.config.ts sets the browser's locale); this one asks for Spanish by its own browser locale.
// The Spanish texts in es.json are a starter set for this test until stage 2 (#337) translates the whole page and a native speaker reads it.

test.use({ locale: 'es-ES' })

test.describe('Spanish', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })

  test('the language is the browser\'s, the tabs and the Language row are in it, and the choice is kept', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('lang', 'es')
    for (const tab of ['Cámara', 'Enfoque', 'Apuntado', 'Seguimiento', 'Grabación', 'Más']) await expect(page.getByRole('tab', { name: new RegExp(`^${tab}`) })).toBeVisible()
    // the first screen has the switch, set to the language in use
    await expect(page.getByTestId('lang-switch')).toHaveValue('es')
    await expect(page.getByTestId('lang-switch')).toHaveAttribute('aria-label', 'Idioma')
    // More: the Language row, by its own name, with Automatic first
    await page.getByRole('tab', { name: /^Más/ }).click()
    await page.getByText('Idioma', { exact: true }).first().click()
    await expect(page.getByTestId('lang-pick')).toHaveValue('auto')
    await expect(page.getByTestId('lang-pick').locator('option').first()).toHaveText('Automático (el idioma del navegador: Español)')
    // a text with no Spanish yet shows in English (the fallback), nothing breaks
    await expect(page.getByText('Before you start (set once)')).toBeVisible()
    // overridable: choose English in the header, the page changes at once and keeps the choice after a reload
    await page.getByTestId('lang-switch').selectOption('en')
    await expect(page.locator('html')).toHaveAttribute('lang', 'en')
    await expect(page.getByRole('tab', { name: /^Camera/ })).toBeVisible()
    await page.reload()
    await expect(page.getByRole('tab', { name: /^Camera/ })).toBeVisible()
    expect(await page.evaluate(() => localStorage.getItem('rf-lang'))).toBe('en')
  })

  test('a server notice is shown in Spanish, and the API still says it in English with its key', async ({ page }) => {
    test.setTimeout(90_000)
    await page.goto('/')
    await page.request.post('/api/notices/ack', { data: {} })
    await page.request.put('/api/power-off-when-done', { data: { enabled: true } })
    // a short recording that finishes by itself: the power-off is announced (a dry run on the test server, see playwright.config.ts)
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'i18n-notice', frames: 5, format: 'ser' } })).ok()).toBe(true)
    const found = async () => ((await (await page.request.get('/api/status')).json()).notices as { text: string; key?: string; params?: object; acked: boolean }[]).find((x) => !x.acked && x.key === 'notice.dry_run_the_pi_would_be')
    await expect.poll(async () => !!(await found()), { timeout: 60_000 }).toBe(true)
    const n = (await found())!
    expect(n.text).toBe('Dry run: the Pi would be powered off now.') // English on the wire, as before
    expect(n.params).toEqual({})
    await expect(page.getByText(/Simulacro: el Pi se apagaría ahora/).first()).toBeVisible({ timeout: 10_000 })
    await page.request.post('/api/notices/ack', { data: {} })
    await page.request.put('/api/power-off-when-done', { data: { enabled: false } })
  })

  test('an error response carries its key next to the English text', async ({ page }) => {
    await page.request.post('/api/camera/close')
    const r = await page.request.post('/api/capture/sequence', { data: { name: 'x', frames: 3, format: 'ser' } })
    expect(r.ok()).toBe(false)
    const j = await r.json()
    expect(j.error).toBe('no camera open')
    expect(j.key).toBe('error.no_camera_open')
    expect(j.params).toEqual({})
  })
})
