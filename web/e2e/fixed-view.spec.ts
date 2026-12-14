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
