import { expect, Page, test } from '@playwright/test'
import { HUE_MAX, LUM_MAX, SAT_FLOOR, check } from '../scripts/check-theme-contrast.mjs'
import { openSettings, resetSimulators } from './reset'

/**
 * The red night-vision theme (UI shell contract, section O): the header button cycles day, night, red; the red theme sets the attribute, survives a
 * reload, colours the browser bar, and NOTHING on any screen has a blue, green or orange hue or is bright (the camera's own picture is the one exception:
 * it keeps its Display settings). The numbers are the contract's: green and blue at most HUE_MAX of red, luminance at most LUM_MAX, "black" below SAT_FLOOR.
 */
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })

test('the palette keeps the contract contrast ratios and the hue rule', () => {
  expect(check()).toEqual([])
})

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
})

/** Every element of the page (and of its open dialogs) whose computed colour is not red ink on black. The picture (img, canvas) is the camera's. */
async function offenders(page: Page) {
  return page.evaluate(({ HUE, LUM, SAT }) => {
    const cv = document.createElement('canvas'); cv.width = cv.height = 1
    const cx = cv.getContext('2d', { willReadFrequently: true })!
    const lin = (c: number) => { const s = c / 255; return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4 }
    /** rgba of any CSS colour (rgb, color(srgb), color-mix), premultiplied on black: a translucent white is a grey */
    const rgba = (v: string): [number, number, number] | null => {
      if (!v || v === 'none' || v === 'transparent') return null
      cx.clearRect(0, 0, 1, 1); cx.fillStyle = '#000'; cx.fillStyle = v
      cx.fillRect(0, 0, 1, 1)
      const d = cx.getImageData(0, 0, 1, 1).data
      if (d[3] === 0) return null
      const a = d[3] / 255
      return [d[0] * a, d[1] * a, d[2] * a] // getImageData is un-premultiplied: this is the colour as seen on black
    }
    const why = (v: string): string | null => {
      const c = rgba(v); if (!c) return null
      const [r, g, b] = c
      if (Math.max(r, g, b) < SAT) return null
      const L = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
      if (g > r * HUE + 2 || b > r * HUE + 2) return `hue ${v}`
      if (L > LUM) return `bright ${v} (${L.toFixed(2)})`
      return null
    }
    const out: string[] = []
    for (const el of Array.from(document.querySelectorAll('body *'))) {
      const tag = el.tagName.toLowerCase()
      if (tag === 'script' || tag === 'style' || tag === 'defs' || tag === 'mask') continue
      if (el.closest('.zoomed > img, .fm-thumb, .fm-cell img, .fm-peek img, canvas, [data-camera-image]')) continue
      const r = el.getBoundingClientRect()
      if (r.width === 0 || r.height === 0) continue
      const cs = getComputedStyle(el)
      if (cs.visibility === 'hidden' || cs.display === 'none') continue
      const label = `${tag}${el.className && typeof el.className === 'string' ? '.' + el.className.split(' ').join('.') : ''}`
      const props: [string, string][] = [['color', cs.color], ['background-color', cs.backgroundColor]]
      if (parseFloat(cs.borderTopWidth) > 0 && cs.borderTopStyle !== 'none') props.push(['border-top-color', cs.borderTopColor])
      if (parseFloat(cs.borderBottomWidth) > 0 && cs.borderBottomStyle !== 'none') props.push(['border-bottom-color', cs.borderBottomColor])
      if (parseFloat(cs.outlineWidth) > 0 && cs.outlineStyle !== 'none') props.push(['outline-color', cs.outlineColor])
      if (el instanceof SVGElement) { props.push(['fill', cs.fill]); if (parseFloat(cs.strokeWidth) > 0) props.push(['stroke', cs.stroke]) }
      // text colour only matters where there is text; a box's `color` is inherited by its children
      const hasText = Array.from(el.childNodes).some((n) => n.nodeType === 3 && (n.textContent ?? '').trim() !== '')
      for (const [p, v] of props) {
        if (p === 'color' && !hasText && !(el instanceof SVGElement) && !(el instanceof HTMLInputElement) && !(el instanceof HTMLButtonElement)) continue
        const w = why(v); if (w) out.push(`${label} ${p}: ${w}`)
      }
    }
    return Array.from(new Set(out))
  }, { HUE: HUE_MAX, LUM: LUM_MAX, SAT: SAT_FLOOR })
}

async function expectRed(page: Page, where: string) {
  await expect.poll(async () => (await offenders(page)).slice(0, 12), { message: `${where}: elements that are not red ink on black` }).toEqual([])
}

test('the header button cycles day, night, red; red sets the attribute, the browser bar colour and survives a reload', async ({ page }) => {
  await page.goto('/')
  const html = page.locator('html')
  const btn = page.locator('.top .themebtn')
  await expect(html).toHaveAttribute('data-theme', 'night')
  await page.getByRole('button', { name: 'Switch to the red theme' }).click()
  await expect(html).toHaveAttribute('data-theme', 'red')
  await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute('content', '#070101')
  await expect(page.locator('.top h1 span')).toBeVisible()
  // the button is still a 44 px target where it was (the fixed view, ADR 0022): the header does not grow
  const box = (await btn.boundingBox())!
  expect(box.height).toBeGreaterThanOrEqual(39.5)
  // the setting is saved on the box; a reload comes back red, before any click
  await expect.poll(async () => (await (await page.request.get('/api/ui')).json())['ui.theme']).toBe('red')
  await page.reload()
  await expect(html).toHaveAttribute('data-theme', 'red')
  await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute('content', '#070101')
  // red -> day -> night
  await page.getByRole('button', { name: 'Switch to the daylight theme' }).click()
  await expect(html).toHaveAttribute('data-theme', 'day')
  await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute('content', '#f6f3ef')
  await page.getByRole('button', { name: 'Switch to the night theme' }).click()
  await expect(html).toHaveAttribute('data-theme', 'night')
  await expect(page.getByRole('button', { name: 'Switch to the red theme' })).toBeVisible()
})

test('the red theme has no blue, green, orange or bright element on any main screen, the Settings sheet, a dialog or the guides', async ({ page }) => {
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await put(page, '/ui', { key: 'ui.tour_seen', value: true })
  await page.goto('/')
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'red')
  for (const name of ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) {
    await page.getByRole('tab', { name: new RegExp('^' + name) }).click()
    await expectRed(page, `the ${name} tab`)
  }
  // the Settings sheet and one of its pages
  await page.getByRole('tab', { name: /^Camera/ }).click()
  await openSettings(page, 'storage')
  await expectRed(page, 'Settings > Storage')
  await page.getByRole('button', { name: 'Close Settings' }).click()
  // the file manager (a modal)
  await page.locator('.top .hfiles').click()
  await expect(page.getByRole('dialog', { name: 'Files' })).toBeVisible()
  await expectRed(page, 'the file manager')
  await page.keyboard.press('Escape')
  // the guides menu
  await page.getByRole('button', { name: /^Guides/ }).click()
  await expectRed(page, 'the guides menu')
})
