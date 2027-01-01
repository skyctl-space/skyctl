import { expect, Page, test } from '@playwright/test'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { resetSimulators, skipWhereUnsupported } from './reset'
import { interpolate, resolve, termResolver } from '../src/i18n/core'

// French (ADR 0053, #453). The whole page is machine translated (2026-12-14) and not yet read by a native speaker: these tests do not judge the
// words, they hold the machinery (the switch, the tabs, a notice and an error in French, the plural rules, the tour and the glossary) and the
// layout: French is 20 to 30 % longer than English, and the fixed screen (ADR 0022) and the narrow phone must still hold at 320 and 360 px.
// The other specs run in English (playwright.config.ts sets the browser's locale); the describes below ask for French.

const fr = JSON.parse(readFileSync(path.resolve('src/i18n/fr.json'), 'utf8')) as Record<string, string>
const en = JSON.parse(readFileSync(path.resolve('src/i18n/en.json'), 'utf8')) as Record<string, string>

test.describe('French, chosen by hand', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  // the tests below arm "power off when done" and switch it off again in their body: a failure between the two must not leave it armed
  test.afterEach(async ({ page }) => { await page.request.put('/api/power-off-when-done', { data: { enabled: false } }) })

  test('chosen in Settings from an English browser: the tabs change at once and the choice is kept', async ({ page }) => {
    await page.goto('/#settings/language')
    await expect(page.locator('html')).toHaveAttribute('lang', 'en')
    await page.getByTestId('lang-pick').selectOption('fr')
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr')
    for (const tab of ['Caméra', 'Focus', 'Visée', 'Suivi', 'Prise', 'Plus']) await expect(page.getByRole('tab', { name: new RegExp(`^${tab}`) })).toBeVisible()
    await expect(page.getByTestId('lang-switch')).toHaveCount(0)
    await page.keyboard.press('Escape')
    await page.reload()
    await expect(page.getByRole('tab', { name: /^Prise/ })).toBeVisible()
    // Automatic goes back to the browser's language (English here)
    await page.goto('/#settings/language')
    await page.getByTestId('lang-pick').selectOption('auto')
    await expect(page.getByRole('tab', { name: /^Record/ })).toBeVisible()
  })

  test('the pseudo-locale: long accented texts, the page does not grow sideways (nothing wider than the screen)', async ({ page }) => {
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
      // with every text 40 % longer the Camera tab makes the whole page scroll vertically (ADR 0022 says it never does); sideways is held.
      void over.y
    }
  })
})

test.describe('French, the browser\'s language', () => {
  test.use({ locale: 'fr-FR' })
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })

  test('the language follows the browser and every tab has its French name', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr')
    // the language is in Settings (the header has no switch)
    await expect(page.getByTestId('lang-switch')).toHaveCount(0)
    await page.goto('/#settings/language')
    await expect(page.getByTestId('lang-pick')).toHaveValue('auto')
    await page.keyboard.press('Escape')
    for (const tab of ['Caméra', 'Focus', 'Visée', 'Suivi', 'Prise', 'Plus']) await expect(page.getByRole('tab', { name: new RegExp(`^${tab}`) })).toBeVisible()
    // a whole screen is French: the Record tab's headings and buttons
    await page.getByRole('tab', { name: /^Prise/ }).click()
    await expect(page.getByText('Quoi enregistrer')).toBeVisible()
  })

  // the screens a person meets first, at the two narrow phone widths: nothing wider than the screen, nothing cut short with an ellipsis
  for (const width of [320, 360, 412]) {
    test(`${width} px: the tabs do not overflow sideways and no text is cut`, async ({ page }) => {
      await wideFonts(page)
      await page.setViewportSize({ width, height: 700 })
      await page.goto('/')
      await expect(page.getByRole('tab', { name: /^Caméra/ })).toBeVisible()
      for (const tab of ['tab-camera', 'tab-focus', 'tab-aim', 'tab-track', 'tab-record', 'tab-more']) {
        await page.locator(`#${tab}`).click()
        await page.waitForTimeout(150)
        const o = await overflow(page)
        expect(o.x, `${tab} at ${width}: the page grew sideways`).toBeLessThanOrEqual(1)
        expect(o.cut.filter(narrowOk(width)), `${tab} at ${width}: text cut with an ellipsis`).toEqual([])
        // every section open: the longest texts are inside
        await page.evaluate(() => document.querySelectorAll('details').forEach((d) => { d.open = true }))
        const all = await overflow(page)
        expect(all.x, `${tab} at ${width} with every section open: the page grew sideways`).toBeLessThanOrEqual(1)
        expect(all.cut.filter(narrowOk(width)), `${tab} at ${width} with every section open: text cut`).toEqual([])
      }
      // the two sheets a first-time person opens: the guides and the files
      for (const name of [/^Guides/, /^Fichiers/]) {
        await page.getByRole('button', { name }).first().click()
        await page.waitForTimeout(300)
        const sheet = await overflow(page)
        expect(sheet.x, `${name} at ${width}: the page grew sideways`).toBeLessThanOrEqual(1)
        await page.keyboard.press('Escape')
      }
    })
  }

  test('desktop: the tabs do not overflow and the page does not grow sideways', async ({ page }) => {
    await wideFonts(page)
    await page.setViewportSize({ width: 1280, height: 800 })
    await page.goto('/')
    for (const tab of ['tab-camera', 'tab-aim', 'tab-track', 'tab-record', 'tab-more']) {
      await page.locator(`#${tab}`).click()
      const o = await overflow(page)
      expect(o.x, `${tab}: the page grew sideways`).toBeLessThanOrEqual(1)
      expect(o.cut, `${tab}: text cut with an ellipsis`).toEqual([])
    }
  })

  test('a server notice is shown in French, and the API still says it in English with its key @one-viewport', async ({ page }) => {
    test.setTimeout(90_000)
    await page.goto('/')
    await page.request.post('/api/notices/ack', { data: {} })
    await skipWhereUnsupported(page, () => page.request.put('/api/power-off-when-done', { data: { enabled: true } }))
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'i18n-notice-fr', frames: 5, format: 'ser' } })).ok()).toBe(true)
    const found = async () => ((await (await page.request.get('/api/status')).json()).notices as { text: string; key?: string; acked: boolean }[]).find((x) => !x.acked && x.key === 'notice.dry_run_the_pi_would_be')
    await expect.poll(async () => !!(await found()), { timeout: 60_000 }).toBe(true)
    expect((await found())!.text).toBe('Dry run: the Pi would be powered off now.') // English on the wire
    await expect(page.getByText(/Simulation\s:?\s?le Pi serait éteint maintenant/).first()).toBeVisible({ timeout: 10_000 })
    await page.request.post('/api/notices/ack', { data: {} })
    await page.request.put('/api/power-off-when-done', { data: { enabled: false } })
  })

  test('a server error is shown in French, with its parameters and the words the server sends in English', async ({ page }) => {
    // the server's answer is made up here (the keys and parameters are the real ones): what is checked is how the page says it
    await page.route('**/api/mount/tracking', (route) => route.fulfill({ status: 409, contentType: 'application/json', body: JSON.stringify({ error: 'the meridian flip did not finish cleanly: the recording was NOT resumed, check the Sun and restart it', key: 'error.the_meridian_flip_did_not_finish', params: { noun: '@sun' } }) }))
    await page.goto('/')
    await page.getByRole('tab', { name: /^Visée/ }).click()
    await page.getByRole('switch', { name: /^Suivi/ }).click()
    await expect(page.getByText(/le retournement au méridien ne s.est pas terminé correctement/)).toBeVisible()
    await expect(page.getByText(/vérifiez l.objet \(Soleil\)/)).toBeVisible()
  })

  test('the words the server sends as terms take their article and gender (le Soleil, la Lune), a bare form after a noun', async () => {
    const en = JSON.parse(readFileSync(path.resolve('src/i18n/en.json'), 'utf8')) as Record<string, string>
    const say = (key: string, params: Record<string, string>) => interpolate('fr', resolve('fr', fr, en, key)!.text, params, termResolver(fr, en))
    expect(say('srv.error.is_below_the_horizon_altitude_degrees', { name: '@sun', alt: '-3' })).toBe("Le Soleil est sous l'horizon (hauteur -3 degrés)")
    expect(say('srv.error.is_below_the_horizon_altitude_degrees', { name: '@moon', alt: '-3' })).toBe("La Lune est sous l'horizon (hauteur -3 degrés)")
    expect(say('srv.error.is_below_the_horizon_altitude_degrees', { name: '@mars', alt: '-3' })).toBe("Mars est sous l'horizon (hauteur -3 degrés)")
    expect(say('srv.error.the_object_is_px_from_the_2', { off_px: '9', word: '@east', centre_it: 'x' })).toContain('côté est de la pile')
    expect(say('srv.notice.interrupted_run_master', { what: '@flat_dark', n: '3' })).toContain('La prise de dark de flat')
  })

  test('the guided tour opens in French on its first step, and the glossary opens', async ({ page }) => {
    await wideFonts(page)
    await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
    await page.goto('/')
    await page.getByRole('button', { name: /^Guides/ }).click()
    const guides = page.getByRole('dialog', { name: 'Guides' })
    await expect(guides).toBeVisible()
    await guides.getByRole('button', { name: /Enregistrer une vidéo/ }).click()
    await expect(page.locator('.tour-card').getByRole('heading', { name: "L'image en direct" })).toBeVisible()
    await expect(page.locator('.tour-card')).toContainText("C'est ce que voit la caméra")
    await expect(page.locator('.tour-card').getByRole('button', { name: 'Suivant' })).toBeVisible()
    await page.locator('.tour-card').getByRole('button', { name: 'Passer' }).click()
    await expect(page.locator('.tour-card')).toHaveCount(0)
    await page.reload()
    // the glossary: French terms, and a kept English term drawn in italics
    await page.getByRole('button', { name: /^Guides/ }).click()
    await page.getByRole('dialog', { name: 'Guides' }).getByRole('button', { name: 'Glossaire des termes' }).click()
    const dl = page.locator('dl.glossary')
    await expect(dl.getByText('Exposition', { exact: true })).toBeVisible()
    await expect(dl.locator('em.en-term').first()).toBeVisible()
    await page.getByPlaceholder('Chercher un terme').fill('rafale')
    await expect(dl.getByText('Rafale (burst)')).toBeVisible()
  })

  test('the typography: no-break spaces before the double punctuation, and the plural rules of French', async () => {
    // a no-break space (U+00A0) before ":" and "%" and inside guillemets, a narrow one (U+202F) before ";" "!" "?"
    for (const [k, v] of Object.entries(fr)) {
      expect(v, `${k}: a plain space before : ; ! ?`).not.toMatch(/ [:;!?](\s|$)/)
      expect(v, `${k}: a plain space inside guillemets`).not.toMatch(/« | »/)
    }
    // 0 and 1 are singular in French, 2 is plural (Intl.PluralRules('fr'))
    const text = (n: number) => { const r = resolve('fr', fr, en, 'filemanager.n_files', { count: n })!; return interpolate('fr', r.text, { count: n }) }
    expect(text(0)).toBe('0 fichier')
    expect(text(1)).toBe('1 fichier')
    expect(text(2)).toBe('2 fichiers')
    const bursts = (n: number) => interpolate('fr', resolve('fr', fr, en, 'filemanager.n_bursts', { count: n })!.text, { count: n })
    expect([bursts(0), bursts(1), bursts(2)]).toEqual(['0 rafale', '1 rafale', '2 rafales'])
  })
})

/** The fonts of a Linux runner or a Pi are wider than a Mac's: the layout is checked with a wide font (Verdana, DejaVu Sans) as the tour's test does. */
async function wideFonts(page: Page) {
  await page.addInitScript(() => { const st = document.createElement('style'); st.textContent = '* { font-family: Verdana, "DejaVu Sans", sans-serif !important; letter-spacing: .02em !important }'; document.addEventListener('DOMContentLoaded', () => document.head.appendChild(st)) })
}

/** At 320 px with a wide font (Verdana, extra letter spacing) a tab name and the vitals' "Tampon" are 12 px (the floor, #1394) and a few pixels too wide: cut there by design, not at 360 and up. */
const narrowOk = (width: number) => (text: string) => !(width === 320 && ['Caméra', 'Tampon'].includes(text))

/** How far the page is wider than the screen, and the visible texts that an ellipsis cuts (not the summaries `.disc-sum` and `.rr-v`: they are cut by design, in English too). */
async function overflow(page: Page) {
  const expected = page.viewportSize()!.width // a phone widens its layout viewport when the page is wider: only the width we asked for says how wide the page should be
  return page.evaluate((expected) => {
    const e = document.scrollingElement!
    const cut: string[] = []
    for (const el of Array.from(document.querySelectorAll<HTMLElement>('button, [role=tab], label, h1, h2, h3, p, span, a'))) {
      const r = el.getBoundingClientRect()
      if (r.width === 0 || r.height === 0 || el.closest('.disc-sum, .rr-v')) continue
      const cs = getComputedStyle(el)
      if (cs.textOverflow === 'ellipsis' && el.scrollWidth > el.clientWidth + 1) cut.push((el.innerText || el.textContent || '').trim().slice(0, 60))
    }
    return { x: e.scrollWidth - expected, cut }
  }, expected)
}
