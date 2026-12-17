import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Go to foot is anchored to the bottom of the sheet and never covers the card: the card scrolls in a region of its own above the foot (the owner's iPhone
// showed the foot in the middle of the card, over the Framing drawing, while the card was not scrolled to its end). The test does not lean on how a
// desktop browser treats `position: sticky`: it scrolls the card to the top, the middle and the end, with the viewport as tall as the phone is with Safari's
// toolbar out and as short as it is with the toolbar in (Safari resizes the layout viewport that way), and compares boxes.

const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const NOW = Math.floor(Date.now() / 1000)
const m31 = { id: 'dso:NGC 224', name: 'NGC 224', names: ['NGC 224', 'M 31', 'Andromeda Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.712, dec_deg: 41.27, mag: 3.4, size_arcmin: [177.8, 69.7], pa_deg: 35, constellation: 'And', copies_catalogue: false }
// below the horizon: the foot is the greyed Go to with its reason under it, the case on the owner's screen
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: -20, az_deg: 20, above_limit: false }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 58, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 40 } }
const framing = {
  field: { width_deg: 0.43, height_deg: 0.32, diagonal_deg: 0.54, scale_arcsec_px: 0.79, frame_px: [1944, 1096] },
  field_missing: [], sampling_arcsec_px: 0.79, angle: { source: 'solve', angle_deg: 20 }, parity: 'normal',
  percent_of_short_side: 916, object_px: 11515, verdict: 'too_big', object_angle_in_frame_deg: 15,
}

type Box = { x: number; y: number; width: number; height: number }
const overlap = (a: Box, b: Box) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height

async function openCard(page: Page, w: number, h: number) {
  await page.setViewportSize({ width: w, height: h })
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, { object: m31, visibility: vis }))
  await page.route(/\/api\/sky\/framing\?/, (r) => json(r, 200, framing))
  await page.goto('/#sky/dso%3ANGC%20224')
  await expect(page.getByTestId('sky-card')).toBeVisible()
  await expect(page.getByTestId('sky-framing-svg')).toBeVisible()
  await expect(page.getByTestId('sky-foot')).toBeVisible()
}

/** Scroll whatever scrolls (the card's own region, or the sheet body) to a fraction of its range. */
const scrollTo = (page: Page, frac: number) => page.evaluate((f) => {
  const card = document.querySelector<HTMLElement>('[data-testid=sky-card-scroll]')
  const body = document.querySelector<HTMLElement>('[data-testid=sky-body]')!
  for (const e of [card, body]) if (e && e.scrollHeight > e.clientHeight) e.scrollTop = (e.scrollHeight - e.clientHeight) * f
}, frac)

async function expectClear(page: Page, where: string) {
  await expect.poll(async () => {
    const foot = await page.getByTestId('sky-foot').boundingBox(), svg = await page.getByTestId('sky-framing-svg').boundingBox()
    const body = await page.getByTestId('sky-body').boundingBox(), sheet = await page.getByTestId('sky-sheet').boundingBox()
    const last = await page.getByTestId('sky-framing-verdict').boundingBox()
    if (!foot || !svg || !body || !sheet || !last) return 'missing'
    if (overlap(foot, svg)) return `${where}: the foot ${foot.y}-${foot.y + foot.height} covers the drawing ${svg.y}-${svg.y + svg.height}`
    // anchored: the foot lies at the bottom of the body, whatever the scroll
    if (Math.abs(foot.y + foot.height - (body.y + body.height)) > 90) return `${where}: the foot is not at the bottom: ${foot.y + foot.height} vs body end ${body.y + body.height}`
    // the card keeps a region of its own above the foot, even on a phone on its side
    if (foot.y - body.y < 56) return `${where}: the foot leaves the card no room: foot ${foot.y}, body ${body.y}`
    // what is visible above it (not scrolled out of its region) is clear of it: a row is under the foot only if its box meets the foot's
    if (overlap(foot, last)) return `${where}: the last row ${last.y}-${last.y + last.height} is under the foot ${foot.y}`
    return 'clear'
  }, { timeout: 5000 }).toBe('clear')
  expect(await page.evaluate(() => document.scrollingElement!.scrollTop)).toBe(0)
}

for (const [w, h, name] of [[390, 844, 'iPhone'], [320, 568, 'small phone'], [844, 390, 'landscape'], [1280, 800, 'desktop']] as const) {
  test.describe(`foot anchor ${name} ${w}x${h}`, () => {
    test.beforeEach(async ({ page }) => {
      await resetSimulators(page)
      await page.request.put('/api/site', { data: { latitude: 40, longitude: -105 } })
      await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
    })
    test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

    test('the foot stays at the bottom and the card never goes under it', async ({ page }) => {
      await openCard(page, w, h)
      // Safari's toolbar comes and goes: the layout viewport is 80 to 110 px shorter with it in than with it out
      for (const dh of [0, -90, -40, 0]) {
        await page.setViewportSize({ width: w, height: Math.max(300, h + dh) })
        for (const frac of [0, 0.5, 1]) {
          await scrollTo(page, frac)
          // the drawing may be scrolled out of its region: it must not be seen over the foot. When it is out of the region it is clipped, so test its VISIBLE part
          await expectVisibleClear(page, `${w}x${h + dh} at ${frac}`)
        }
      }
      // at the end of the scroll the last row of the card lies wholly above the foot
      await scrollTo(page, 1)
      await expectClear(page, 'end')
    })
  })
}

/** The drawing's box clipped by the card's scrolling region (what the eye sees) does not meet the foot's box. */
async function expectVisibleClear(page: Page, where: string) {
  const r = await page.evaluate(() => {
    const q = (id: string) => document.querySelector<HTMLElement>(`[data-testid=${id}]`)!
    const rect = (e: Element) => { const b = e.getBoundingClientRect(); return { top: b.top, bottom: b.bottom, left: b.left, right: b.right } }
    const foot = rect(q('sky-foot')), body = rect(q('sky-body'))
    // clip by every scrolling ancestor
    let clip = { top: body.top, bottom: body.bottom }
    for (let e: HTMLElement | null = q('sky-framing-svg'); e; e = e.parentElement) {
      const s = getComputedStyle(e)
      if (/(auto|scroll|hidden|clip)/.test(s.overflowY) && e !== document.body && e !== document.documentElement) { const b = e.getBoundingClientRect(); clip = { top: Math.max(clip.top, b.top), bottom: Math.min(clip.bottom, b.bottom) } }
    }
    const svg = rect(q('sky-framing-svg'))
    const vt = Math.max(svg.top, clip.top), vb = Math.min(svg.bottom, clip.bottom)
    return { foot, vt, vb }
  })
  if (r.vb > r.vt && r.vb > r.foot.top + 0.5 && r.vt < r.foot.bottom - 0.5) throw new Error(`${where}: the visible part of the drawing ${r.vt}-${r.vb} meets the foot ${r.foot.top}-${r.foot.bottom}`)
}
