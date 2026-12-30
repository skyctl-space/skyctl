import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture, tool } from './reset'

// A real iPhone, the Display button turned orange and no card could be read: on a short picture the card lies over the panels, and a see-through card shows their text
// through it. Every card on the picture, opened on a phone held either way: it is inside the room (below the header, above the tab bar and the status line), its
// Close is reachable, and it is solid where it reaches beyond the picture. The page never scrolls. The Record strip never clips a label.
const room = (page: Page) => page.evaluate(() => {
  const r = (s: string) => { const e = document.querySelector(s)?.getBoundingClientRect(); return e && e.width > 0 ? e : null }
  const top = r('.top'), tabs = r('.tabs'), sbar = r('.sbar')
  let t = 0, b = window.innerHeight
  if (top) { if (top.top < window.innerHeight / 2) t = top.bottom; else b = Math.min(b, top.top) } // the header is the foot row on a phone held on its side
  if (tabs) { if (tabs.top < window.innerHeight / 2) t = Math.max(t, tabs.bottom); else b = Math.min(b, tabs.top) }
  if (sbar) b = Math.min(b, sbar.top)
  return { t, b, w: document.documentElement.clientWidth }
})
const settle = async (page: Page, sel: string) => {
  let last = ''
  await expect.poll(async () => { const now = JSON.stringify(await page.locator(sel).boundingBox()); const same = now === last; last = now; return same }).toBe(true)
}

const CARDS: [string, string, string][] = [
  ['slew-open', 'Slew pad', 'slew-card'], ['goto-open', 'Go to', 'goto-card'],
  ['display-open', 'Display', 'display-card'], ['widgets-open', 'Overlay widgets', 'widgets-card'],
]
for (const [w, h] of [[390, 844], [844, 390]] as const) {
  test.describe(`${w} x ${h} iPhone`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== 'phone', 'the phone layout only'); await resetSimulators(page) })
    test.afterEach(async ({ page }) => { await stopCapture(page) })

    for (const [open, name, tid] of CARDS) {
      test(`the ${name} card is inside the room with its Close reachable`, async ({ page }) => {
        await page.goto('/')
        await page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith('rf.card.')).forEach((k) => localStorage.removeItem(k)))
        await page.reload()
        const before = await page.evaluate(() => [document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth])
        const btn = page.getByTestId(open)
        const b = await tool(page, btn)
        if (!(await b.count())) test.skip(true, 'this card has no rail button on this box')
        await b.click()
        const card = page.getByTestId(tid)
        await expect(card).toBeVisible()
        await settle(page, `[data-testid=${tid}]`)
        const R = await room(page)
        const c = (await card.boundingBox())!
        expect(c.x).toBeGreaterThanOrEqual(-1)
        expect(c.x + c.width).toBeLessThanOrEqual(R.w + 1)
        expect(c.y).toBeGreaterThanOrEqual(R.t - 1)
        expect(c.y + c.height).toBeLessThanOrEqual(R.b + 1)
        expect(c.height).toBeGreaterThan(100)
        const x = (await card.getByRole('button', { name: 'Close' }).boundingBox())!
        expect(x.width).toBeGreaterThanOrEqual(36)
        expect(x.height).toBeGreaterThanOrEqual(36)
        expect(x.x).toBeGreaterThanOrEqual(0)
        expect(x.y).toBeGreaterThanOrEqual(R.t - 1)
        expect(x.y + x.height).toBeLessThanOrEqual(R.b + 1)
        // a card over the panels is solid (nothing shows through it); one wholly over the picture may keep the overlay opacity
        const solid = await card.evaluate((e) => ({ cls: e.classList.contains('solid'), a: getComputedStyle(e).backgroundColor }))
        const stage = (await page.locator('.stage').boundingBox())!
        const inside = c.x >= stage.x - 1 && c.y >= stage.y - 1 && c.x + c.width <= stage.x + stage.width + 1 && c.y + c.height <= stage.y + stage.height + 1
        if (!inside) { expect(solid.cls).toBe(true); expect(solid.a).not.toMatch(/\/ 0\.\d+\)/) }
        const after = await page.evaluate(() => [document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth, scrollY, scrollX])
        expect(after[0]).toBeLessThanOrEqual(Math.max(before[0], 6)); expect(after[1]).toBeLessThanOrEqual(Math.max(before[1], 6)); expect(after[2] + after[3]).toBe(0)
        await card.getByRole('button', { name: 'Close' }).click()
        await expect(card).toBeHidden()
      })
    }
  })
}

// The Record strip while tracking runs (a real iPad: the Video/Still switch stretched to the hint's width and "Start recording" was cut)
for (const [w, h] of [[1024, 768], [1180, 820], [820, 1180], [390, 844], [844, 390]] as const) {
  test.describe(`${w} x ${h} record strip`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== 'phone', 'touch layouts only'); await resetSimulators(page) })
    test.afterEach(async ({ page }) => { await page.request.post('/api/tracking/stop', { data: {} }); await stopCapture(page) })
    test('with tracking on, the switch hugs its labels and nothing in the strip is clipped', async ({ page }) => {
      await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
      await page.goto('/')
      await expect(page.getByTestId('quick-snap')).toBeVisible({ timeout: 15_000 })
      await settle(page, '.mode-seg')
      const seg = (await page.locator('.mode-seg').boundingBox())!
      const labels = await page.locator('.mode-seg button').evaluateAll((bs) => bs.map((b) => { const r = b.getBoundingClientRect(); return { w: r.width, sw: b.scrollWidth, cw: b.clientWidth } }))
      expect(seg.width).toBeLessThan(labels.reduce((a, l) => a + l.w, 0) + 12)
      for (const l of labels) expect(l.sw).toBeLessThanOrEqual(l.cw + 1)
      const clipped = await page.evaluate(() => [...document.querySelectorAll('.strip, .strip *')].filter((e) => getComputedStyle(e).display !== 'inline' && e.scrollWidth > e.clientWidth + 1).map((e) => `${e.className}:${e.scrollWidth}>${e.clientWidth}`))
      expect(clipped).toEqual([])
      const start = await page.locator('.quick-rec .qr-main').first().evaluate((e) => ({ sw: e.scrollWidth, cw: e.clientWidth, sh: e.scrollHeight, ch: e.clientHeight, text: e.textContent }))
      expect(start.sw).toBeLessThanOrEqual(start.cw + 1)
      expect(start.sh).toBeLessThanOrEqual(start.ch + 1)
    })
  })
}

// While a recording runs (a real iPad): the bar stays inside the picture column, the status cells above it stay whole, nothing runs under the right column,
// and the sentence that says what happens next is in the bar (wrapped) or, when it is longer still, in its title
for (const [w, h] of [[1024, 768], [1180, 820], [820, 1180]] as const) {
  test.describe(`${w} x ${h} recording bar`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({ page }, info) => { test.skip(info.project.name !== 'phone', 'touch layouts only'); await resetSimulators(page) })
    test.afterEach(async ({ page }) => { await stopCapture(page); await page.request.put('/api/capture/after-burst', { data: { mode: 'video' } }) })
    test('the bar and the status cells overlap nothing and are not cut', async ({ page }) => {
      await page.request.put('/api/capture/after-burst', { data: { mode: 'video_stack' } })
      expect((await page.request.post('/api/capture/bursts', { data: { name: 'bar', frames: 400, interval_s: 40, format: 'ser', home_when_done: true, bursts: 400 } })).ok()).toBe(true)
      await page.goto('/')
      await expect(page.locator('.recbar')).toBeVisible({ timeout: 15_000 })
      await settle(page, '.recbar')
      const r = await page.evaluate(() => {
        const q = (s: string) => { const e = document.querySelector(s); if (!e) return null; const b = e.getBoundingClientRect(); return { l: b.left, t: b.top, r: b.right, b: b.bottom, sw: e.scrollWidth, cw: e.clientWidth } }
        const small = document.querySelector('.recbar .t2') as HTMLElement | null
        return { strip: q('.strip'), bar: q('.recbar'), vitals: q('.strip .vitals, .strip .chips-wrap'), side: q('.panels, .panel'), small: small && { text: small.textContent, title: small.title, } }
      })
      expect(r.strip && r.bar).toBeTruthy()
      expect(r.bar!.r).toBeLessThanOrEqual(r.strip!.r + 1)
      expect(r.bar!.l).toBeGreaterThanOrEqual(r.strip!.l - 1)
      expect(r.strip!.sw).toBeLessThanOrEqual(r.strip!.cw + 1)
      expect(r.bar!.sw).toBeLessThanOrEqual(r.bar!.cw + 1)
      if (r.vitals) expect(r.vitals.b).toBeLessThanOrEqual(r.bar!.t + 1)
      if (r.side && r.side.l > r.strip!.l) expect(r.bar!.r).toBeLessThanOrEqual(r.side.l + 1)
      // the bar is one line high (the strip keeps its 58 px) and what happens next is in full in its title
      expect(r.small!.title).toContain('then the mount goes home')
    })
  })
}
