import { expect, Locator, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture, tool } from './reset'

// Issue #348, ADR 0046: every card on the picture lives in one shared container (PictureCard). Its title and Close sit in a 40 px strip at the card's
// left edge, which is also the drag handle; the card floats over the whole page (never off the screen, never over the header, the tab bar or the
// status line), its content scrolls inside it, its place is remembered, and the page never scrolls.
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const box = async (l: Locator) => (await l.boundingBox())!
const slew = (page: Page) => page.getByRole('dialog', { name: 'Slew pad' })
const openSlew = async (page: Page) => { await page.getByRole('button', { name: 'Slew pad', exact: true }).click(); await expect(slew(page)).toBeVisible() }
const handleOf = (card: Locator) => card.getByRole('button', { name: /^Move / })
// the page never scrolls because of a card: it is no taller or wider than it was before the card opened (a few pixels of the page's own may overflow, and it settles for a moment after loading), and not scrolled
const pageSize = (page: Page) => page.evaluate(() => [document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth])
const noPageScroll = async (page: Page, before: number[]) => (await page.evaluate(() => [document.documentElement.scrollHeight - innerHeight, document.documentElement.scrollWidth - innerWidth, scrollY, scrollX])).every((v, i) => (i < 2 ? v <= Math.max(before[i], 6) : v === 0))
/** drag the strip's handle with the pointer from where it is to (x, y) */
const dragBy = async (page: Page, card: Locator, dx: number, dy: number) => {
  const h = await box(handleOf(card))
  const x = h.x + h.width / 2, y = h.y + Math.min(40, h.height / 2)
  await page.mouse.move(x, y)
  await page.mouse.down()
  await page.mouse.move(x + dx, y + dy, { steps: 10 })
  await page.mouse.up()
}
/** the room a card may be in: below the header, above the tab bar and the status line (with the tab bar at the top, below it) */
const room = (page: Page) => page.evaluate(() => {
  const r = (s: string) => { const e = document.querySelector(s)?.getBoundingClientRect(); return e && e.width > 0 ? e : null }
  const top = r('.top'), tabs = r('.tabs'), sbar = r('.sbar')
  let t = top?.bottom ?? 0, b = window.innerHeight
  if (tabs) { if (tabs.top < window.innerHeight / 2) t = Math.max(t, tabs.bottom); else b = Math.min(b, tabs.top) }
  if (sbar) b = Math.min(b, sbar.top)
  return { t, b, w: document.documentElement.clientWidth }
})

test.beforeEach(async ({ page }) => { await resetSimulators(page); await post(page, '/rotator/close') })
test.afterEach(async ({ page }) => { await stopCapture(page); await post(page, '/rotator/close') })

test.describe('the card handle', () => {
  test('a card opens with its title and Close in a 40 px strip at its left edge, which drags it, never off the room, and keeps the page still', async ({ page }) => {
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.card.slew'))
    await page.reload()
    const size = await pageSize(page)
    await expect(slew(page)).toBeHidden() // closed: the pad stays mounted for its keys, but is not shown
    await openSlew(page)
    const card = slew(page)
    const c = await box(card), strip = await box(card.locator('.card-strip')), x = await box(card.getByRole('button', { name: 'Close' })), body = await box(card.locator('.card-body'))
    expect(Math.abs(strip.x - c.x)).toBeLessThan(2)
    expect(strip.width).toBeGreaterThanOrEqual(39)
    expect(strip.width).toBeLessThanOrEqual(41)
    expect(x.x).toBeGreaterThanOrEqual(strip.x - 1)
    expect(x.x + x.width).toBeLessThanOrEqual(strip.x + strip.width + 1)
    expect(body.x).toBeGreaterThanOrEqual(strip.x + strip.width - 1) // the content is to the right of the strip, with the card's full height
    expect(body.height).toBeGreaterThan(c.height - 4)
    await expect(handleOf(card)).toContainText('Slew')
    expect(await noPageScroll(page, size)).toBe(true)
    const R = await room(page)
    // dragging far up and to the left stops at the edge of the room; far down and to the right too
    await dragBy(page, card, -3000, -3000)
    let b = await box(card)
    expect(b.x).toBeGreaterThanOrEqual(0)
    expect(b.y).toBeGreaterThanOrEqual(R.t - 1)
    expect(b.x).toBeLessThan(10)
    await dragBy(page, card, 3000, 3000)
    b = await box(card)
    expect(b.x + b.width).toBeLessThanOrEqual(R.w + 1)
    expect(b.y + b.height).toBeLessThanOrEqual(R.b + 1)
    const tabs = await page.locator('.tabs').boundingBox()
    if (tabs && tabs.y > 100) expect(b.y + b.height, 'never over the tab bar').toBeLessThanOrEqual(tabs.y + 1)
    expect(await noPageScroll(page, size)).toBe(true)
    // the card is one the user can still reach with its Close
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(card).toBeHidden()
  })

  test('the place is remembered after a reload, the arrow keys move the focused handle, a double tap puts it back, Escape closes', async ({ page }) => {
    await page.goto('/')
    await page.evaluate(() => localStorage.removeItem('rf.card.slew'))
    await page.reload()
    await openSlew(page)
    const card = slew(page)
    const home = await box(card)
    await dragBy(page, card, 30, -25)
    const moved = await box(card)
    expect(Math.abs(moved.x - home.x) + Math.abs(moved.y - home.y)).toBeGreaterThan(10)
    await page.reload()
    await openSlew(page)
    const again = await box(card)
    expect(Math.abs(again.x - moved.x)).toBeLessThan(2)
    expect(Math.abs(again.y - moved.y)).toBeLessThan(2)
    // keyboard
    await handleOf(card).focus()
    await page.keyboard.press('ArrowLeft')
    await page.keyboard.press('ArrowLeft')
    const left = await box(card)
    expect(again.x - left.x).toBeGreaterThanOrEqual(30) // two steps of 16 px (less only at the edge of the room)
    await page.keyboard.press('ArrowDown')
    const down = await box(card)
    expect(down.y).toBeGreaterThanOrEqual(left.y)
    // a double tap on the handle: back where it opens
    const h = await box(handleOf(card))
    await page.mouse.click(h.x + h.width / 2, h.y + h.height / 2)
    await page.mouse.click(h.x + h.width / 2, h.y + h.height / 2)
    await expect.poll(async () => Math.abs((await box(card)).x - home.x) + Math.abs((await box(card)).y - home.y)).toBeLessThan(3)
    expect(await page.evaluate(() => localStorage.getItem('rf.card.slew'))).toBeNull()
    await page.keyboard.press('Escape')
    await expect(card).toBeHidden()
  })

  test('the Set up pill steps aside while a card is open', async ({ page }) => {
    await post(page, '/mount/disconnect') // the set-up is not finished without a mount
    await page.goto('/')
    await page.getByRole('tab', { name: /^Record/ }).click() // the pill is a chip on every tab but Camera
    await expect(page.locator('.setup-pill')).toBeVisible()
    await (await tool(page, page.getByTestId('display-open'))).evaluate((e: HTMLElement) => e.click())
    const card = page.getByRole('dialog', { name: 'Display' })
    await expect(card).toBeVisible()
    await expect(page.locator('.setup-pill')).toHaveCount(0)
    await card.getByRole('button', { name: 'Close' }).click()
    await expect(page.locator('.setup-pill')).toBeVisible()
  })
})

// The short picture of a narrow phone: the card is as tall as the room, its content scrolls inside it, and every control is reachable.
for (const [w, h] of [[320, 556], [360, 640], [412, 915], [800, 360]] as const) {
  test.describe(`${w} x ${h} phone`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({}, info) => { test.skip(info.project.name !== 'phone', 'the phone layout only') })

    test('the rotator and the display cards fit the room, scroll inside, and reach every control', async ({ page }) => {
      expect((await post(page, '/rotator/open', { driver: 'simulator', id: '0' })).ok()).toBe(true)
      await page.goto('/')
      const size = await pageSize(page)
      await (await tool(page, page.getByTestId('rotator-open'))).evaluate((e: HTMLElement) => e.click())
      const card = page.getByRole('dialog', { name: 'Rotator' })
      await expect(card).toBeVisible()
      const R = await room(page)
      let c = await box(card)
      expect(c.x).toBeGreaterThanOrEqual(0)
      expect(c.x + c.width).toBeLessThanOrEqual(w + 1)
      expect(c.y).toBeGreaterThanOrEqual(R.t - 1)
      expect(c.y + c.height).toBeLessThanOrEqual(R.b + 1)
      expect(await noPageScroll(page, size)).toBe(true)
      // the controls are reachable: scrolled into view inside the card, they are inside the card and the room
      for (const name of ['Turn by 10 degrees', 'Go to angle', 'Halt']) {
        const b = card.getByRole('button', { name })
        await b.scrollIntoViewIfNeeded()
        const r = await box(b)
        c = await box(card)
        expect(r.y, name).toBeGreaterThanOrEqual(c.y - 1)
        expect(r.y + r.height, name).toBeLessThanOrEqual(c.y + c.height + 1)
        expect(r.y + r.height, name).toBeLessThanOrEqual(R.b + 1)
        expect(r.height, name).toBeGreaterThanOrEqual(43)
      }
      // dragged up to the top of the room, the same
      await dragBy(page, card, 0, -2000)
      c = await box(card)
      expect(c.y).toBeGreaterThanOrEqual(R.t - 1)
      await card.getByRole('button', { name: 'Close' }).click()
      await expect(card).toHaveCount(0)

      // the Display card is tall: its content scrolls inside the card down to the last control
      await (await tool(page, page.getByTestId('display-open'))).evaluate((e: HTMLElement) => e.click())
      const disp = page.getByRole('dialog', { name: 'Display' })
      await expect(disp).toBeVisible()
      const body = disp.locator('.card-body')
      await body.evaluate((e) => { e.scrollTop = e.scrollHeight })
      const last = await body.evaluate((e) => { const items = [...e.querySelectorAll('button, input, select')].filter((x) => (x as HTMLElement).offsetParent); const l = items[items.length - 1].getBoundingClientRect(), b = e.getBoundingClientRect(); return { top: l.top - b.top, bottom: l.bottom - b.bottom } })
      expect(last.bottom).toBeLessThanOrEqual(1)
      expect(await noPageScroll(page, size)).toBe(true)
      const d = await box(disp)
      expect(d.y + d.height).toBeLessThanOrEqual(R.b + 1)
      await page.keyboard.press('Escape')
      await expect(disp).toHaveCount(0)
    })

    test('a finger drags the handle and the card keeps its place after a reload', async ({ page }) => {
      await page.goto('/')
      await page.evaluate(() => localStorage.removeItem('rf.card.slew'))
      await page.reload()
      const size = await pageSize(page)
      await openSlew(page)
      const card = slew(page)
      const before = await box(card)
      const h = await box(handleOf(card))
      // a real touch drag (CDP), the way a thumb does it
      const cdp = await page.context().newCDPSession(page)
      const x = h.x + h.width / 2, y = h.y + Math.min(50, h.height / 2)
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] })
      for (let i = 1; i <= 8; i++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: x + i * 3, y: y + i * 8 }] })
      await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
      const after = await box(card)
      expect(after.x !== before.x || after.y !== before.y).toBe(true)
      expect(await noPageScroll(page, size)).toBe(true)
      await page.reload()
      await openSlew(page)
      const again = await box(card)
      expect(Math.abs(again.x - after.x)).toBeLessThan(2)
      expect(Math.abs(again.y - after.y)).toBeLessThan(2)
    })
  })
}
