import { expect, Page, test } from '@playwright/test'
import { resetSimulators, skipWhereUnsupported } from './reset'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { resolve } from '../src/i18n/core'

const readJson = (f: string) => JSON.parse(readFileSync(path.resolve('src/i18n', f), 'utf8')) as Record<string, string>
const en = readJson('en.json')
const es = readJson('es.json')

// Spanish (ADR 0053, stage 2 #337): the language follows the browser's, can always be changed, is kept on this device, the whole page is in it
// (a machine translation, review open as #452), a server notice and a server error are shown in it, and the fixed screen holds at 320 and
// 360 px (Spanish runs 20 to 30 % longer than English). The other specs run in English (playwright.config.ts sets the browser's locale); this
// one asks for Spanish by its own browser locale.

test.use({ locale: 'es-ES' })

const TABS = ['Cámara', 'Enfoque', 'Apuntar', 'Seguir', 'Grabar', 'Más']

/** Nothing wider than the screen, and no tab name or rail word cut by an ellipsis. */
const holds = async (page: Page, where: string) => {
  const r = await page.evaluate(() => {
    const e = document.scrollingElement!
    const cut = (sel: string) => [...document.querySelectorAll(sel)].filter((el) => (el as HTMLElement).scrollWidth > (el as HTMLElement).clientWidth + 1).map((el) => el.textContent)
    return { x: e.scrollWidth - e.clientWidth, tabs: cut('.tabs button > span:not(.sr-only)'), rail: cut('.rail-label'), quick: cut('.quick-rec .qr-main, .quick-rec .qr-keep') }
  })
  expect(r.x, `${where}: the page grew sideways`).toBeLessThanOrEqual(1)
  expect(r.tabs, `${where}: a tab name is cut`).toEqual([])
  expect(r.rail, `${where}: a rail word is cut`).toEqual([])
  expect(r.quick, `${where}: the Start button is cut`).toEqual([])
}

test.describe('Spanish', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page) })
  // the tests below arm "power off when done" and switch it off again in their body: a failure between the two must not leave it armed
  test.afterEach(async ({ page }) => { await page.request.put('/api/power-off-when-done', { data: { enabled: false } }) })

  test('the language is the browser\'s, the tabs and the Language row are in it, and the choice is kept', async ({ page }) => {
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('lang', 'es')
    for (const tab of TABS) await expect(page.getByRole('tab', { name: new RegExp(`^${tab}`) })).toBeVisible()
    // the header has no language switch: the language is in Settings, by its own name, with Automatic first
    await expect(page.getByTestId('lang-switch')).toHaveCount(0)
    await page.goto('/#settings/language')
    await expect(page.getByTestId('lang-pick')).toHaveValue('auto')
    await expect(page.getByTestId('lang-pick').locator('option').first()).toHaveText('Automático (el idioma del navegador: Español)')
    await page.keyboard.press('Escape')
    // the whole page is translated now: a text that used to fall back to English is in Spanish
    await page.getByRole('tab', { name: /^Más/ }).click()
    await expect(page.getByText('Preparación', { exact: true })).toBeVisible()
    await expect(page.getByText('Setup', { exact: true })).toHaveCount(0)
    // overridable: choose English in Settings, the page changes at once and keeps the choice after a reload
    await page.goto('/#settings/language')
    await page.getByTestId('lang-pick').selectOption('en')
    await expect(page.locator('html')).toHaveAttribute('lang', 'en')
    await expect(page.getByRole('tab', { name: /^Camera/ })).toBeVisible()
    await page.reload()
    await expect(page.getByRole('tab', { name: /^Camera/ })).toBeVisible()
    expect(await page.evaluate(() => localStorage.getItem('rf-lang'))).toBe('en')
  })

  test('the language buttons and the picker say nothing about the translation being unreviewed (the owner decided so)', async ({ page }) => {
    await page.goto('/#settings/language')
    const text = (await page.locator('#lang-pick').locator('xpath=..').innerText()).toLowerCase()
    expect(text).not.toMatch(/automatic translation|traducción automática|not yet reviewed|#452/)
  })

  for (const [w, h] of [[320, 556], [360, 640]] as const) {
    test(`${w} px: every tab holds (no sideways scroll, no cut tab name, rail word or Start button)`, async ({ page }, info) => {
      test.skip(info.project.name !== 'phone', 'the phone layout only')
      await page.setViewportSize({ width: w, height: h })
      await page.goto('/')
      await expect(page.locator('.quick-rec')).toBeVisible()
      for (const tab of TABS) {
        await page.getByRole('tab', { name: new RegExp(`^${tab}`) }).click()
        await holds(page, `${w} px, ${tab}`)
      }
    })
  }

  // the wide fonts of other systems (a Raspberry Pi's DejaVu, Windows' Verdana) are what clipped the tab names first, on a desktop and on a phone
  for (const wide of [false, true]) {
    test(`desktop${wide ? ' (wide fonts)' : ''}: every tab holds`, async ({ page }, info) => {
      test.skip(info.project.name !== 'desktop', 'the desktop layout only')
      if (wide) await page.addInitScript(() => { const st = document.createElement('style'); st.textContent = '* { font-family: Verdana, "DejaVu Sans", sans-serif !important; letter-spacing: .02em !important }'; document.addEventListener('DOMContentLoaded', () => document.head.appendChild(st)) })
      await page.goto('/')
      for (const tab of TABS) {
        await page.getByRole('tab', { name: new RegExp(`^${tab}`) }).click()
        await holds(page, `desktop, ${tab}`)
      }
    })
  }

  test('a server notice is shown in Spanish, and the API still says it in English with its key @one-viewport', async ({ page }) => {
    test.setTimeout(90_000)
    await page.goto('/')
    await page.request.post('/api/notices/ack', { data: {} })
    await skipWhereUnsupported(page, () => page.request.put('/api/power-off-when-done', { data: { enabled: true } }))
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

  test('a server error is shown in Spanish where the person pressed the button', async ({ page }) => {
    // the simulator has a camera open, so the server's own answer for "no camera open" is put in place of a real one
    await page.route('**/api/capture/sequence', (route) => route.fulfill({ status: 400, json: { error: 'a recording is running', key: 'error.a_recording_is_running', params: {} } }))
    await page.goto('/')
    await page.getByRole('tab', { name: /^Grabar/ }).click()
    await page.locator('.quick-rec').click()
    await expect(page.getByText(/hay una grabación en curso/i).first()).toBeVisible({ timeout: 10_000 })
    await expect(page.getByText('a recording is running')).toHaveCount(0)
  })

  // the server's words that a sentence needs in the language (ADR 0053, addendum): the notice carries `@sun`, the page writes "El Sol"
  test('a notice about the Sun being lost reads "El Sol se perdió", and the Moon "La Luna"', async ({ page }) => {
    const text = 'The Sun was lost for 12 s while calibrating, so the calibration was stopped and the mount too. Calibrate again when the target is back.'
    let noun = '@sun'
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => {
        try {
          const s = JSON.parse(String(m))
          s.notices = [{ id: 9001, level: 'warning', text, key: 'notice.calibration_lost_blind', params: { noun, blind: '12' }, at: new Date().toISOString(), acked: false }]
          ws.send(JSON.stringify(s))
        } catch { ws.send(m) }
      })
      ws.onMessage((m) => server.send(m))
    })
    await page.goto('/')
    await expect(page.getByText(/El Sol se perdió durante 12 s mientras se calibraba/).first()).toBeVisible({ timeout: 10_000 })
    await expect(page.getByText('Sun se perdió')).toHaveCount(0)
    noun = '@moon'
    await expect(page.getByText(/La Luna se perdió durante 12 s/).first()).toBeVisible({ timeout: 10_000 })
  })

  test('the server puts a term id in the parameters of an error and keeps the English text as it was', async ({ page }) => {
    const r = await page.request.put('/api/tags', { data: { scope: 'camera', full: 'No such camera', tag: 'abc' } })
    expect(r.ok()).toBe(false)
    const j = await r.json()
    expect(j.error).toBe('no camera named No such camera has a tag yet')
    expect(j.key).toBe('error.no_named_has_a_tag_yet')
    expect(j.params).toEqual({ scope: '@camera', full: 'No such camera' })
  })

  test('the camera controls have Spanish labels by their id, and an id the page does not know keeps the label the driver sent', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Cámara/ }).click() // the tab last used is kept on the server and may be another one
    await expect.poll(async () => (await page.locator('.ctl-name label').allTextContents()).join('|'), { timeout: 10_000 }).toMatch(/Exposición.*Sim disc size/)
    const labels = await page.locator('.ctl-name label').allTextContents()
    expect(labels).not.toContain('Exposure')
    expect(labels).toContain('Gain') // stays in English by the owner's decision (#335)
    await expect(page.getByText('Salida de 16 bits').first()).toBeAttached() // high_bit_depth, a switch
    // the simulator's own controls have ids the page does not know: the label the driver sent, in English, as it came
    expect(labels.some((l) => l.startsWith('Sim disc size'))).toBe(true)
    await expect(page.locator('.disc-sum').filter({ hasText: 'Sim disc size' }).first()).toBeAttached()
  })

  test('plurals follow the Spanish rule (one, other)', async () => {
    const files = (count: number) => resolve('es', es, en, 'filemanager.n_files', { count })!.text
    expect(files(1)).toBe('{count} archivo')
    expect(files(0)).toBe('{count} archivos')
    expect(files(2)).toBe('{count} archivos')
    expect(files(1_000_000)).toBe('{count} archivos')
    const dropped = (count: number) => resolve('es', es, en, 'messages.camera_dropped', { count })!.text
    expect(dropped(1)).toBe('la cámara se desconectó {count} vez')
    expect(dropped(3)).toBe('la cámara se desconectó {count} veces')
  })

  test('the guided tour starts in Spanish, and so does the glossary', async ({ page }) => {
    await page.goto('/')
    await page.getByRole('button', { name: /^Guías/ }).click()
    const guides = page.getByRole('dialog', { name: 'Guías' })
    await expect(guides).toBeVisible()
    await guides.getByRole('button', { name: /Grabar un vídeo/ }).click()
    const card = page.locator('.tour-card')
    await expect(card.getByRole('heading', { name: 'La imagen en directo' })).toBeVisible()
    await expect(card).toContainText('Esto es lo que ve la cámara')
    await expect(card.getByRole('button', { name: 'Siguiente' })).toBeVisible()
    await page.getByRole('button', { name: 'Cerrar la guía' }).click()
    // the glossary
    await page.getByRole('button', { name: /^Guías/ }).click()
    await page.getByRole('dialog', { name: 'Guías' }).getByRole('button', { name: 'Glosario de términos' }).click()
    await expect(page.locator('.glossary dt').first()).toBeVisible()
    await page.getByPlaceholder(/Buscar/).fill('desfase')
    await expect(page.locator('.glossary dt')).toHaveText(['Desfase de apuntado'])
    await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
  })

  test('the Spanish file keeps the terms that stay in English, and keeps italics out of plain labels', async () => {
    const t = es
    // the owner's decisions (#335): these stay in English
    expect(t['filemanager.stacks']).toBe('Stacks')
    expect(t['glossary.flat.term']).toBe('Flat')
    expect(t['glossary.flat.short']).toMatch(/viñeteo/)
    // a label that is read by `t()` shows its text as it is: no asterisks in it
    for (const k of ['app.tab_camera', 'tour.step.capture.exposure.title', 'filemanager.stack', 'glossary.dark.term', 'flats.flats']) expect(t[k], k).not.toMatch(/\*/)
  })
})
