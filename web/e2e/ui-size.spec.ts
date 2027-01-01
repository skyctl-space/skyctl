import { expect, Page, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { SIZE_KEY } from './gloves'

// The interface sizes Standard and Compact (docs/project/proposal-interface-size.md). The rest of the suite is Gloves (e2e/gloves.ts), so this is the one spec that
// looks at the other two, on a few key screens, with geometric rules only (nothing to compare as a picture):
//   - the page never scrolls (ADR 0022);
//   - no visible text under 12 px;
//   - on a touch screen every enabled control has a hit area of 44 x 44 px or more (a control drawn smaller carries an invisible pad), and no other control
//     covers the pad: the points 21 px from its centre still hit it;
//   - the picture is the same size on every tab.
// It runs once (the desktop project); each case makes its own context with the size stored and the screen it names.

const SIZES = ['standard', 'compact'] as const
const SCREENS = [
  { name: '320x568 touch', width: 320, height: 568, touch: true },
  { name: '390x844 touch', width: 390, height: 844, touch: true },
  { name: '1180x820 touch', width: 1180, height: 820, touch: true },
  { name: '1280x800 mouse', width: 1280, height: 800, touch: false },
]
const TABS = ['camera', 'focus', 'aim', 'track', 'record', 'more']

/** What is wrong on the screen now, as a list of words. */
async function problems(page: Page, touch: boolean): Promise<string[]> {
  return page.evaluate((touch) => {
    const out: string[] = []
    const name = (e: Element) => `${e.tagName.toLowerCase()}${typeof e.className === 'string' && e.className ? '.' + e.className.trim().split(/\s+/).slice(0, 2).join('.') : ''} "${(e.getAttribute('aria-label') || e.textContent || '').trim().slice(0, 24)}"`
    const d = document.documentElement
    if (d.scrollHeight > innerHeight + 1 || d.scrollWidth > innerWidth + 1) out.push(`the page scrolls: ${d.scrollWidth}x${d.scrollHeight} in ${innerWidth}x${innerHeight}`)
    // text
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
    const seen = new Set<string>()
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const e = n.parentElement
      if (!e || !n.nodeValue?.trim() || e.closest('svg, .sr-only')) continue
      const r = e.getBoundingClientRect(); const cs = getComputedStyle(e)
      if (r.width < 2 || r.height < 2 || cs.visibility === 'hidden' || cs.display === 'none') continue
      const px = parseFloat(cs.fontSize)
      if (px < 11.95 && !seen.has(name(e))) { seen.add(name(e)); out.push(`text of ${px.toFixed(1)} px: ${name(e)}`) }
    }
    // hit areas
    if (touch) {
      const sel = 'button, a[href], select, input:not([type=hidden]), [role=tab], [role=switch], [role=radio], [role=checkbox], summary'
      for (const e of Array.from(document.querySelectorAll<HTMLElement>(sel))) {
        if ((e as HTMLButtonElement).disabled || e.getAttribute('aria-disabled') === 'true' || e.closest('[aria-hidden=true], [inert]')) continue
        const r = e.getBoundingClientRect(); const cs = getComputedStyle(e)
        if (r.width < 3 || r.height < 3 || cs.visibility === 'hidden' || cs.pointerEvents === 'none' || parseFloat(cs.opacity) === 0) continue
        if (e.matches('.st-head')) continue // the stats strip's 34 px bar pads itself into the vitals row below (since the strip was made, in every size)
        const cx = r.left + r.width / 2, cy = r.top + r.height / 2
        // a hit of 44 px is checked at 20 px from the middle (40 px: two neighbours that each claim their 44 px meet at the pixel between them)
        const hits = (x: number, y: number) => {
          if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return true
          const t = document.elementFromPoint(x, y)
          if (!t || e === t || e.contains(t) || (t.contains(e) && t.tagName === 'LABEL')) return true
          return !t.closest(sel) // a bar, a panel's edge or a shadow over the pad is not another control to hit by mistake
        }
        const top = document.elementFromPoint(cx, cy)
        if (!top || !(e === top || e.contains(top) || (top.contains(e) && top.tagName === 'LABEL'))) continue // under a bar or a text, clipped by a closed section or by the panel it scrolls in: a person cannot press it where it is
        if (r.height < 44 && !(hits(cx, cy - 20) && hits(cx, cy + 20))) out.push(`hit under 44 high (${Math.round(r.height)} drawn): ${name(e)}`)
        if (r.width < 44 && !(hits(cx - 20, cy) && hits(cx + 20, cy))) out.push(`hit under 44 wide (${Math.round(r.width)} drawn): ${name(e)}`)
      }
    }
    return [...new Set(out)]
  }, touch)
}

for (const size of SIZES) {
  for (const sc of SCREENS) {
    test(`${size}, ${sc.name}: no scrolling, no text under 12 px, touch hits of 44 px, one picture`, async ({ browser, page: base }, info) => {
      test.skip(info.project.name !== 'desktop', 'one run is enough: each case sets its own screen')
      test.setTimeout(90_000)
      await resetSimulators(base)
      const origin = new URL(info.project.use.baseURL as string).origin
      const context = await browser.newContext({
        baseURL: origin, viewport: { width: sc.width, height: sc.height }, hasTouch: sc.touch, isMobile: sc.touch && sc.width < 700, locale: 'en-US',
        storageState: { cookies: [], origins: [{ origin, localStorage: [{ name: SIZE_KEY, value: size }] }] },
      })
      const page = await context.newPage()
      try {
        await page.goto('/')
        await expect(page.locator('html')).toHaveAttribute('data-size', size)
        let picture: string | null = null
        const bad: string[] = []
        for (const tab of TABS) {
          await page.locator(`#tab-${tab}`).click()
          await page.waitForTimeout(200)
          const pic = await page.evaluate(() => { const r = document.querySelector('.live-slot, .live')?.getBoundingClientRect(); return r ? `${Math.round(r.width)}x${Math.round(r.height)}` : null })
          if (picture === null) picture = pic
          else if (pic !== picture) bad.push(`[${tab}] the picture is ${pic}, on the first tab ${picture}`)
          for (const p of await problems(page, sc.touch)) bad.push(`[${tab}] ${p}`)
        }
        // Settings > Display, and a card from the rail
        await page.goto('/#settings/display')
        await expect(page.getByTestId('size-picker')).toBeVisible()
        for (const p of await problems(page, sc.touch)) bad.push(`[settings display] ${p}`)
        await page.keyboard.press('Escape')
        await page.locator('.rail-btn').first().click()
        await page.waitForTimeout(300)
        for (const p of await problems(page, sc.touch)) bad.push(`[rail card] ${p}`)
        expect(bad).toEqual([])
      } finally { await context.close() }
    })
  }
}

test('Automatic: Standard on a touch screen, Compact with a mouse, and the choice is kept on this device', async ({ browser }, info) => {
  test.skip(info.project.name !== 'desktop', 'one run is enough')
  const origin = new URL(info.project.use.baseURL as string).origin
  for (const [touch, want] of [[true, 'standard'], [false, 'compact']] as const) {
    const context = await browser.newContext({ baseURL: origin, viewport: { width: 1180, height: 820 }, hasTouch: touch, locale: 'en-US', storageState: { cookies: [], origins: [] } })
    const page = await context.newPage()
    await page.goto('/')
    await expect(page.locator('html')).toHaveAttribute('data-size', want)
    await page.goto('/#settings/display')
    await page.getByRole('radio', { name: 'Gloves' }).click()
    await expect(page.locator('html')).toHaveAttribute('data-size', 'gloves')
    await page.reload()
    await expect(page.locator('html')).toHaveAttribute('data-size', 'gloves')
    expect(await page.evaluate((k) => localStorage.getItem(k), SIZE_KEY)).toBe('gloves')
    await page.goto('/#settings/display')
    await page.getByRole('radio', { name: 'Automatic' }).click()
    await expect(page.locator('html')).toHaveAttribute('data-size', want)
    expect(await page.evaluate((k) => localStorage.getItem(k), SIZE_KEY)).toBeNull()
    await context.close()
  }
})
