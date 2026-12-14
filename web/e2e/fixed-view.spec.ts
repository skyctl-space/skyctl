import { expect, Page, test } from '@playwright/test'
import { documentSize, overflowing } from './overflow'
import { resetSimulators, stopCapture } from './reset'

// Issue #459: the page never scrolls (ADR 0022). Nothing inside the app shell may make the document taller or wider than the
// window, and nothing may scroll the document (the guided tour's scrollIntoView did, by 5 px).
const SIZES = [[320, 640], [390, 844], [1180, 800], [844, 390]] as const // the last is a phone on its side
const LANGS = ['en', 'es', 'fr']

test.beforeEach(async ({ page }) => { await resetSimulators(page); await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } }) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

const check = async (page: Page, what: string) => {
  // what a programmatic scroll could do: bring the last element of the panel, the tabs and the status bar into view, or scroll the document
  await page.evaluate(() => {
    const last = document.querySelector('.panel')?.lastElementChild as HTMLElement | null
    last?.scrollIntoView(); document.querySelector<HTMLElement>('.tabs')?.scrollIntoView(); document.querySelector<HTMLElement>('.sbar')?.scrollIntoView()
    document.documentElement.scrollTo(0, 99999); document.body.scrollTo(0, 99999)
  })
  const d = await documentSize(page)
  const bad = (await overflowing(page)).filter((o) => o.clippedBy === null)
  expect(d.scrollHeight, `${what}: document height (not clipped: ${JSON.stringify(bad.slice(0, 5))})`).toBeLessThanOrEqual(d.innerHeight)
  expect(d.scrollWidth, `${what}: document width`).toBeLessThanOrEqual(d.innerWidth)
  expect(d.scrollY, `${what}: document scrolled`).toBe(0)
  expect(d.scrollX, `${what}: document scrolled sideways`).toBe(0)
}

for (const lang of LANGS) for (const [w, h] of SIZES) {
  test(`the document never grows or scrolls on any tab: ${lang} ${w} x ${h}`, async ({ page }, info) => {
    test.skip(info.project.name !== 'desktop', 'the sizes are set here: one project is enough')
    test.setTimeout(90_000)
    await page.setViewportSize({ width: w, height: h })
    await page.addInitScript((l) => localStorage.setItem('rf-lang', l), lang)
    await page.goto('/')
    const tabs = page.getByRole('tab')
    await expect(tabs.first()).toBeVisible()
    const n = await tabs.count()
    expect(n).toBeGreaterThanOrEqual(6)
    for (let i = 0; i < n; i++) {
      await tabs.nth(i).click()
      await check(page, `${lang} ${w}x${h} tab ${i}`)
      // one closed card opened
      const card = page.locator('.panel details:not([open]) > summary').first()
      if (await card.count()) { await card.click(); await check(page, `${lang} ${w}x${h} tab ${i} with a card open`) }
    }
  })
}

test('the document does not scroll while the tour shows a step', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'the sizes are set here: one project is enough')
  test.setTimeout(90_000)
  for (const [w, h] of SIZES) {
    await page.setViewportSize({ width: w, height: h })
    await page.goto('/')
    await page.getByRole('button', { name: /^Guides/ }).click()
    await page.getByRole('dialog', { name: 'Guides' }).getByRole('button', { name: /Capture a video/ }).click()
    await expect(page.locator('.tour-card')).toBeVisible()
    await check(page, `tour ${w}x${h}`)
    await page.locator('.tour-btns .primary').click()
    await check(page, `tour next ${w}x${h}`)
    await page.keyboard.press('Escape')
  }
})

// Settings (a dialog on a desktop, a sheet on a phone): its list, a section page and the Storage page while recording
for (const lang of LANGS) for (const [w, h] of SIZES) {
  test(`Settings does not make the document grow or scroll: ${lang} ${w} x ${h}`, async ({ page }, info) => {
    test.skip(info.project.name !== 'desktop', 'the sizes are set here: one project is enough')
    test.setTimeout(90_000)
    await page.setViewportSize({ width: w, height: h })
    await page.addInitScript((l) => localStorage.setItem('rf-lang', l), lang)
    await page.goto('/')
    const gear = page.getByTestId('settings-gear')
    await expect(gear).toBeVisible()
    await gear.click()
    const dialog = page.getByRole('dialog')
    await expect(dialog).toBeVisible()
    // the dialog and its header (title, close) end inside the window
    const inside = async (what: string) => {
      const b = (await dialog.boundingBox())!
      expect(b.y + b.height, `${what}: the dialog ends inside the window`).toBeLessThanOrEqual(h + 0.5)
      expect(b.x + b.width, `${what}: the dialog fits the width`).toBeLessThanOrEqual(w + 0.5)
      const head = (await page.locator('.settings-head').boundingBox())!
      expect(head.y + head.height, `${what}: the header is on screen`).toBeLessThanOrEqual(h)
    }
    // scrolling what scrolls inside the dialog (and its last element into view) must not move the document
    const scrollInside = async (what: string) => {
      await page.evaluate(() => {
        const d = document.querySelector('[role=dialog]')!
        for (const e of Array.from(d.querySelectorAll<HTMLElement>('*'))) if (e.scrollHeight > e.clientHeight + 1 && /(auto|scroll)/.test(getComputedStyle(e).overflowY)) e.scrollTo(0, 99999)
        ;(d.querySelector('.settings-body')?.lastElementChild as HTMLElement | null)?.scrollIntoView()
      })
      await check(page, what)
    }
    await check(page, `${lang} ${w}x${h} settings list`)
    await inside('list'); await scrollInside(`${lang} ${w}x${h} settings list scrolled`)
    await page.getByTestId('settings-row-site').click()
    await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'site')
    await check(page, `${lang} ${w}x${h} settings site page`)
    await inside('site'); await scrollInside(`${lang} ${w}x${h} settings site page scrolled`)
    // the Storage page while recording
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'fixedview', frames: 100000, format: 'ser', on_full: 'drop' } })).ok()).toBe(true)
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state).not.toBe('idle')
    const back = page.locator('.settings-back-btn')
    if (await back.count()) await back.first().click()
    await page.getByTestId('settings-row-storage').click()
    await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'storage')
    await check(page, `${lang} ${w}x${h} settings storage page while recording`)
    await inside('storage'); await scrollInside(`${lang} ${w}x${h} settings storage page scrolled`)
  })
}
