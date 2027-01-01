import { expect, Page, test } from '@playwright/test'
import fs from 'node:fs'
import path from 'node:path'
import { check, checkTargets } from '../scripts/check-theme-contrast.mjs'
import { openSettings, resetSimulators } from './reset'

/**
 * The red night-vision theme is STRICT RED (owner's decision of 2026-12-16): the header button cycles day, night, red; the red theme sets the attribute,
 * survives a reload, colours the browser bar, and EVERY computed colour of every element on every main screen has green = blue = 0 (colour, background,
 * borders, outline, fill, stroke, shadows, gradients, and the ::before and ::after of each element; a translucent colour is blended on black first).
 * The exceptions are pictures that are not ours to colour: the camera's image, and the pairing QR code (a scanner needs black on white).
 * Rank and state come from size, weight, position, outline and shape, not hue: no block is filled with the ink except STOP (and the bars that show a quantity).
 * With SKYCTL_RED_SHOTS=1 the test also writes a small screenshot of each screen to docs/images/red-theme/ (the pull request shows them).
 */
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })

test('the palette keeps the contract contrast ratios and the hue rule', () => {
  expect(check()).toEqual([])
  expect(checkTargets()).toEqual([])
})

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await put(page, '/ui', { key: 'ui.theme', value: 'night' })
})

/** Where the screenshots go (only when asked for: SKYCTL_RED_SHOTS=1). */
const SHOTS = path.resolve('..', 'docs', 'images', 'red-theme')

/**
 * Every element of the page (and of its open dialogs) with a computed colour that has green or blue in it, and every big block filled with the ink that is
 * not STOP or a bar that shows a quantity. The picture (img, canvas) is the camera's.
 */
async function offenders(page: Page) {
  return page.evaluate(() => {
    const cv = document.createElement('canvas'); cv.width = cv.height = 1
    const cx = cv.getContext('2d', { willReadFrequently: true })!
    /** [r, g, b, a] (0..255, a 0..1) of one colour in a computed value: rgb(), rgba(), color(srgb ..); anything else through a canvas */
    const parse = (v: string): [number, number, number, number] | null => {
      const m = /^(?:rgba?|color)\(\s*(?:srgb\s+)?([^)]*)\)$/.exec(v.trim())
      if (m) {
        const n = m[1].split(/[\s,/]+/).filter(Boolean).map((x) => (x.endsWith('%') ? parseFloat(x) / 100 : parseFloat(x)))
        if (n.length >= 3 && n.every((x) => !Number.isNaN(x))) {
          const unit = v.trim().startsWith('color(') ? 255 : 1
          return [n[0] * unit, n[1] * unit, n[2] * unit, n.length > 3 ? n[3] : 1]
        }
      }
      cx.clearRect(0, 0, 1, 1); cx.fillStyle = '#000'; try { cx.fillStyle = v } catch { return null }
      cx.fillRect(0, 0, 1, 1)
      const d = cx.getImageData(0, 0, 1, 1).data
      return [d[0], d[1], d[2], d[3] / 255]
    }
    /** a problem with every colour inside a CSS value (a shadow or a gradient holds several), or null; a translucent colour is blended on black first */
    const why = (v: string): string | null => {
      if (!v || v === 'none' || v === 'transparent' || v === 'normal' || v === 'auto' || v === 'currentcolor') return null
      const found = v.match(/(?:rgba?|color)\([^)]*\)/g) ?? (/^[a-z]+$/i.test(v) ? [v] : [])
      for (const f of found) {
        const c = parse(f); if (!c || c[3] === 0) continue
        const [r, g, b] = [c[0] * c[3], c[1] * c[3], c[2] * c[3]]
        if (g > 0.5 || b > 0.5) return `${f} (rgb ${r.toFixed(0)}, ${g.toFixed(0)}, ${b.toFixed(0)})`
      }
      return null
    }
    const out: string[] = []
    const nameOf = (el: Element, pseudo = '') => `${el.tagName.toLowerCase()}${typeof el.className === 'string' && el.className ? '.' + el.className.trim().split(/\s+/).join('.') : ''}${pseudo}`
    const own = (el: Element) => !el.closest('.zoomed > img, .fm-thumb, .fm-cell img, .fm-peek img, canvas, [data-camera-image], .pair-qr .qr')
    const check = (el: Element, cs: CSSStyleDeclaration, pseudo: string, hasText: boolean) => {
      const label = nameOf(el, pseudo)
      const props: [string, string][] = [['background-color', cs.backgroundColor], ['background-image', cs.backgroundImage], ['box-shadow', cs.boxShadow], ['text-shadow', cs.textShadow]]
      if (hasText || el instanceof HTMLInputElement || el instanceof HTMLButtonElement || el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement || el instanceof SVGElement) props.push(['color', cs.color])
      if (hasText) props.push(['text-decoration-color', cs.textDecorationLine === 'none' ? '' : cs.textDecorationColor])
      for (const side of ['top', 'right', 'bottom', 'left']) {
        const st = cs.getPropertyValue(`border-${side}-style`)
        if (parseFloat(cs.getPropertyValue(`border-${side}-width`)) > 0 && st !== 'none' && st !== 'hidden') props.push([`border-${side}-color`, cs.getPropertyValue(`border-${side}-color`)])
      }
      if (parseFloat(cs.outlineWidth) > 0 && cs.outlineStyle !== 'none') props.push(['outline-color', cs.outlineColor])
      if (el instanceof SVGElement) { props.push(['fill', cs.fill]); if (parseFloat(cs.strokeWidth) > 0) props.push(['stroke', cs.stroke]) }
      if (el instanceof HTMLInputElement || el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement) props.push(['caret-color', cs.caretColor], ['accent-color', cs.accentColor])
      for (const [p, v] of props) { const w = why(v); if (w) out.push(`${label} ${p}: ${w}`) }
    }
    for (const el of Array.from(document.querySelectorAll('body *'))) {
      const tag = el.tagName.toLowerCase()
      if (tag === 'script' || tag === 'style' || tag === 'defs' || tag === 'mask' || tag === 'option' || tag === 'optgroup') continue
      if (!own(el)) continue
      const r = el.getBoundingClientRect()
      if (r.width === 0 || r.height === 0) continue
      const cs = getComputedStyle(el)
      if (cs.visibility === 'hidden' || cs.display === 'none') continue
      const hasText = Array.from(el.childNodes).some((n) => n.nodeType === 3 && (n.textContent ?? '').trim() !== '')
      check(el, cs, '', hasText)
      for (const pseudo of ['::before', '::after'] as const) {
        const ps = getComputedStyle(el, pseudo)
        if (ps.content && ps.content !== 'none' && ps.content !== 'normal' && ps.display !== 'none') check(el, ps, pseudo, ps.content !== '""' && ps.content !== "''")
      }
      // a filled block: the ink as a background over an area of a thumb or more. STOP and the bars that show a quantity are the only ones.
      const bg = parse(cs.backgroundColor)
      if (bg && bg[3] > 0.5 && bg[0] >= 140 && r.width * r.height >= 28 * 28 && !el.closest('.pad-stop, .hstop, .recbar .danger, .fullrec, .settings-rec button, .sky-stop, [data-stop], [role=progressbar], progress, meter, .fmx-bar')) {
        out.push(`${nameOf(el)} is a filled block (${Math.round(r.width)} x ${Math.round(r.height)}), only STOP may be`)
      }
    }
    return Array.from(new Set(out))
  })
}

async function expectRed(page: Page, where: string, shot?: string) {
  await expect.poll(async () => (await offenders(page)).slice(0, 14), { message: `${where}: elements that are not strict red on black` }).toEqual([])
  const vp = page.viewportSize()!
  const keep = vp.width > 700 ? ['tab-camera', 'tab-aim', 'recording'] : ['tab-camera', 'tab-focus', 'tab-aim', 'tab-track', 'tab-record', 'tab-more', 'recording', 'settings-list', 'stop-question', 'tour']
  if (shot && keep.includes(shot) && process.env.SKYCTL_RED_SHOTS) {
    fs.mkdirSync(SHOTS, { recursive: true })
    await page.screenshot({ path: path.join(SHOTS, `${vp.width > 700 ? 'desktop' : 'phone'}-${shot}.png`), scale: 'css' })
  }
}

test('the header button cycles day, night, red; red sets the attribute, the browser bar colour and survives a reload', async ({ page }) => {
  await page.goto('/')
  const html = page.locator('html')
  const btn = page.locator('.top .themebtn')
  await expect(html).toHaveAttribute('data-theme', 'night')
  await page.getByRole('button', { name: 'Switch to the red theme' }).click()
  await expect(html).toHaveAttribute('data-theme', 'red')
  await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute('content', '#060000')
  await expect(page.locator('.top h1 span')).toBeVisible()
  // the button is still a 44 px target where it was (the fixed view, ADR 0022): the header does not grow
  const box = (await btn.boundingBox())!
  expect(box.height).toBeGreaterThanOrEqual(39.5)
  // the setting is saved on the box; a reload comes back red, before any click
  await expect.poll(async () => (await (await page.request.get('/api/ui')).json())['ui.theme']).toBe('red')
  await page.reload()
  await expect(html).toHaveAttribute('data-theme', 'red')
  await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute('content', '#060000')
  // red -> day -> night
  await page.getByRole('button', { name: 'Switch to the daylight theme' }).click()
  await expect(html).toHaveAttribute('data-theme', 'day')
  await expect(page.locator('meta[name="theme-color"]')).toHaveAttribute('content', '#f6f3ef')
  await page.getByRole('button', { name: 'Switch to the night theme' }).click()
  await expect(html).toHaveAttribute('data-theme', 'night')
  await expect(page.getByRole('button', { name: 'Switch to the red theme' })).toBeVisible()
})

async function goRed(page: Page) {
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await put(page, '/ui', { key: 'ui.tour_seen', value: true })
  await page.goto('/')
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'red')
}

test('strict red on every tab, with every rail panel and the Tools group opened', async ({ page }) => {
  test.setTimeout(120_000)
  await goRed(page)
  for (const name of ['Camera', 'Focus', 'Aim', 'Track', 'Record', 'More']) {
    await page.getByRole('tab', { name: new RegExp('^' + name) }).click()
    await expectRed(page, `the ${name} tab`, `tab-${name.toLowerCase()}`)
  }
  // every button of the rail, one after the other (a panel opens on the picture, or beside it), then closed again
  await page.getByRole('tab', { name: /^Camera/ }).click()
  const tools = page.getByTestId('rail-tools')
  if (await tools.count()) { await tools.click(); await expectRed(page, 'the rail with Tools open', 'rail-tools') }
  const n = await page.locator('.rail .rail-btn').count()
  for (let i = 0; i < n; i++) {
    const b = page.locator('.rail .rail-btn').nth(i)
    if (!(await b.isVisible()) || (await b.isDisabled())) continue
    const id = (await b.getAttribute('data-testid')) ?? `rail-${i}`
    await b.dispatchEvent('click') // an open card can sit over the Tools drawer on a short picture (the vitals row took 45 px of it): the click goes to the button itself
    await expectRed(page, `the rail button ${id} open`, id === 'rail-tools' ? undefined : undefined)
  }
})

test('strict red in the Settings sheet (every section), the file manager, the guides menu and Hide controls', async ({ page }) => {
  test.setTimeout(120_000)
  await goRed(page)
  await page.getByTestId('settings-gear').click()
  await expect(page.getByRole('dialog', { name: 'Settings', exact: true })).toBeVisible()
  await expectRed(page, 'Settings: the list', 'settings-list')
  const ids = (await page.locator('[data-testid^="settings-row-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')!.replace('settings-row-', ''))))
  expect(ids.length).toBeGreaterThan(5)
  for (const id of ids) {
    await openSettings(page, id)
    await expectRed(page, `Settings > ${id}`, id === 'storage' || id === 'security' ? `settings-${id}` : undefined)
  }
  await page.getByRole('button', { name: 'Close Settings' }).click()
  await page.locator('.top .hfiles').click()
  await expect(page.getByRole('dialog', { name: 'Files' })).toBeVisible()
  await expectRed(page, 'the file manager', 'files')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /^Guides/ }).click()
  await expectRed(page, 'the guides menu', 'guides')
  await page.keyboard.press('Escape')
})

test('strict red with a recording running (the bar, Stop, the Settings bar) and with each profile', async ({ page }) => {
  test.setTimeout(120_000)
  await goRed(page)
  for (const id of ['sun_white', 'moon', 'planet', 'other']) {
    await put(page, '/profile', { id })
    await page.reload()
    for (const name of ['Camera', 'Track']) {
      await page.getByRole('tab', { name: new RegExp('^' + name) }).click()
      await expectRed(page, `${name} with the profile ${id}`, id === 'moon' ? `profile-moon-${name.toLowerCase()}` : undefined)
    }
  }
  await put(page, '/profile', { id: 'sun_ha' })
  await page.reload()
  await expect.poll(async () => (await page.request.post('/api/capture/lanes', { data: { name: 'red1', cycles: 50, cycle_interval_s: 2, format: 'ser', lanes: [{ name: 'a', exposure_us: 1000, frames: 3 }, { name: 'b', exposure_us: 3000, frames: 3 }] } })).ok(), { timeout: 10_000 }).toBe(true)
  await page.getByRole('tab', { name: /^Record/ }).click()
  await expect(page.locator('.recbar')).toBeVisible()
  await expectRed(page, 'the Record tab while recording', 'recording')
  await page.getByTestId('settings-gear').click()
  await expect(page.locator('.settings-rec')).toBeVisible()
  await expectRed(page, 'Settings while recording', 'settings-recording')
  await page.getByRole('button', { name: 'Close Settings' }).click()
  await page.getByRole('button', { name: /^Hide controls/ }).click()
  await expect(page.locator('.fullrec')).toBeVisible()
  await expectRed(page, 'Hide controls while recording', 'hide-controls-recording')
  await page.getByRole('button', { name: /^Show controls/ }).click()
  await page.getByRole('button', { name: 'Stop', exact: true }).click()
  await expectRed(page, 'the Stop question', 'stop-question')
  await page.getByRole('button', { name: /Keep recording/ }).click()
})

test('strict red in the Sky sheet: the search, the card with its greyed Go to, the Stop strip and the arrival', async ({ page }) => {
  const body = (o: unknown) => JSON.stringify(o)
  const obj = { id: 'dso:M 33', name: 'M 33', names: ['M 33', 'Triangulum Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.56, dec_deg: 30.6, mag: 5.7, size_arcmin: [70, 41], pa_deg: 23, constellation: 'Triangulum' }
  const now = Math.floor(Date.now() / 1000)
  await page.route(/\/api\/sky\/objects\?/, (r) => r.fulfill({ contentType: 'application/json', body: body({ objects: [obj] }) }))
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => r.fulfill({ contentType: 'application/json', body: body({ object: obj, visibility: { now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', limit_deg: 30, rise: now, transit: now + 3600, set: now + 9000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } } }) }))
  let moving = true
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); if (moving && s.mount) s.goto = { target: 'moon', phase: 'slewing', ra_hours: 3, dec_deg: 20, from_ra_hours: 1, from_dec_deg: 10, distance_deg: 9, attempt: 0 }; else s.goto = null; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await put(page, '/ui', { key: 'ui.tour_seen', value: true })
  await page.goto('/#sky')
  await expect(page.getByTestId('sky-strip')).toContainText('Going to')
  await expectRed(page, 'the Sky sheet at rest')
  await page.getByTestId('sky-search').fill('m33')
  await expect(page.getByTestId('sky-result')).toHaveCount(1)
  await expectRed(page, 'the Sky sheet with results')
  await page.getByTestId('sky-result').click()
  await expect(page.getByTestId('sky-card')).toBeVisible()
  await expectRed(page, 'the Sky sheet with a card and the Stop strip')
  moving = false
  await expect(page.getByRole('button', { name: 'Show the camera' })).toBeVisible()
  await expectRed(page, 'the Sky sheet after arrival')
})

test('strict red in the Sky sheet\'s Go to confirmation: the question, the near-Sun tick and the late refusal', async ({ page }) => {
  const body = (o: unknown) => JSON.stringify(o)
  const obj = { id: 'dso:M 33', name: 'M 33', names: ['M 33', 'Triangulum Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.56, dec_deg: 30.6, mag: 5.7, size_arcmin: [70, 41], pa_deg: 23, constellation: 'Triangulum' }
  const now = Math.floor(Date.now() / 1000)
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => r.fulfill({ contentType: 'application/json', body: body({ object: obj, visibility: { now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', limit_deg: 30, rise: now, transit: now + 3600, set: now + 9000, transit_alt_deg: 71, sun: { alt_deg: 20, separation_deg: 11 }, moon: { separation_deg: 95 } } }) }))
  let sun = false
  await page.route(/\/api\/mount\/goto$/, (r) => {
    const b = JSON.parse(r.request().postData() ?? '{}')
    if (b.confirm) return r.fulfill({ status: 409, contentType: 'application/json', body: body({ error: 'a recording is running' }) })
    return r.fulfill({ contentType: 'application/json', body: body(sun
      ? { would: 'refuse', kind: 'sun', reason: 'M 33 is 11 degrees from the Sun', reason_key: '', ra_hours: 1.57, dec_deg: 30.7, separation_sun_deg: 11.2, alt_deg: 38, turn_deg: 11, near_sun: { ticket: 'T', expires_s: 60, separation_deg: 11.2 } }
      : { would: 'go', kind: 'ok', ra_hours: 1.57, dec_deg: 30.7, separation_sun_deg: 124, alt_deg: 58, turn_deg: 14 }) })
  })
  await put(page, '/ui', { key: 'ui.theme', value: 'red' })
  await put(page, '/ui', { key: 'ui.tour_seen', value: true })
  // Go to is greyed without a place: set one here, so the test does not depend on an earlier spec having set it
  await put(page, '/site', { latitude: 40, longitude: -105 })
  await page.goto('/#sky/dso%3AM%2033')
  await page.getByTestId('sky-goto').click()
  await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '1')
  await expectRed(page, 'the Go to question')
  await page.getByTestId('sky-ask-confirm').click()
  await expect(page.getByTestId('sky-ask-late')).toBeVisible()
  await expectRed(page, 'the late refusal')
  await page.getByTestId('sky-ask-close').click()
  sun = true
  await page.getByTestId('sky-goto').click()
  await expect(page.getByTestId('sky-ask-tick')).toBeVisible()
  await expectRed(page, 'the near-Sun question, not ticked')
  await page.getByTestId('sky-ask-tick').click()
  await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '1')
  await expectRed(page, 'the near-Sun question, ticked and armed')
})

test('strict red in the Sky sheet lists: the tabs, a list with its rows, the conflict, the object form and the Add to list picker', async ({ page }) => {
  const obj = { id: 'dso:M 33', name: 'M 33', names: ['M 33'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.56, dec_deg: 30.6, mag: 5.7, size_arcmin: [70, 41], pa_deg: 23, constellation: 'Triangulum' }
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify({ object: obj, visibility: null, visibility_reason: 'no_site' }) }))
  const made = await (await page.request.post('/api/sky/lists', { data: { name: 'Red list', items: [{ ref: 'dso:M 33', note: 'a note' }, { ref: 'body:Moon' }] } })).json()
  try {
    await put(page, '/ui', { key: 'ui.theme', value: 'red' })
    await put(page, '/ui', { key: 'ui.tour_seen', value: true })
    await page.goto('/#sky')
    await page.getByTestId('sky-tab-lists').click()
    await expect(page.getByTestId('sky-list-row')).toContainText('Red list')
    await expectRed(page, 'the Sky lists index')
    await page.getByTestId('sky-list-row').click()
    await expect(page.getByTestId('sky-item')).toHaveCount(2)
    await expectRed(page, 'a list with its rows')
    const cur = await (await page.request.get(`/api/sky/lists/${made.id}`)).json()
    await page.request.put(`/api/sky/lists/${made.id}`, { data: { name: 'Red list', items: [{ ref: 'dso:M 33' }] }, headers: { 'If-Match': `"${cur.rev}"` } })
    await page.getByTestId('sky-item-down').first().click()
    await expect(page.getByTestId('sky-conflict')).toBeVisible()
    await expectRed(page, 'the changed-elsewhere notice')
    await page.getByTestId('sky-conflict-reload').click()
    await page.getByTestId('sky-list-back').click()
    await page.getByTestId('sky-newobject').click()
    await page.getByTestId('sky-obj-save').click()
    await expectRed(page, 'the object form with its errors')
    await page.goto('/#sky/dso%3AM%2033')
    await page.getByTestId('sky-add-button').click()
    await expect(page.getByTestId('sky-pick-list')).toBeVisible()
    await expectRed(page, 'the Add to list picker')
  } finally {
    const cur = await page.request.get(`/api/sky/lists/${made.id}`)
    if (cur.ok()) await page.request.delete(`/api/sky/lists/${made.id}`, { headers: { 'If-Match': cur.headers()['etag'] } })
  }
})

test('strict red in the guided tour and the first-run wizard', async ({ page }) => {
  test.setTimeout(120_000)
  await goRed(page)
  await page.getByRole('button', { name: /^Guides/ }).click()
  await page.getByRole('dialog', { name: 'Guides' }).getByRole('button', { name: /Capture a video/ }).click()
  await expect(page.locator('.tour-card')).toBeVisible()
  await expectRed(page, 'the tour', 'tour')
  await page.keyboard.press('Escape')
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'name' } })
  try {
    await page.reload()
    const wiz = page.getByRole('dialog', { name: 'Set up SkyCtl', exact: true })
    await expect(wiz).toBeVisible()
    await expectRed(page, 'the wizard welcome', 'wizard')
    await page.getByRole('button', { name: 'Start setup' }).click()
    await page.getByRole('button', { name: 'Next', exact: true }).click()
    await expectRed(page, 'the wizard name step')
  } finally { await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done' } }) }
})

test('strict red in Still mode: the Save chip and the resting Save button (#675)', async ({ page }) => {
  test.setTimeout(60_000)
  await goRed(page)
  const mode = page.getByRole('radiogroup', { name: 'Exposure mode' })
  await expect(mode).toBeVisible()
  await mode.getByRole('radio', { name: 'Still' }).click()
  await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { manual_exposure: boolean } }).camera.manual_exposure).toBe(true)
  await page.getByRole('button', { name: /^Expose/ }).click()
  await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { camera: { picture_ready: boolean; exposing: boolean } }).camera, { timeout: 20_000 }).toMatchObject({ picture_ready: true, exposing: false })
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByTestId('save-chip')).toContainText('Saved: exposure_')
  await expect(page.getByRole('button', { name: /^Save/ })).toBeDisabled()
  await expectRed(page, 'the Save chip and the resting Save button')
})

// Screenshots are committed to a public repository: the servers the tests (and so the screenshots) run against never name this machine
test('the test server calls its computer skybox', async ({ request }) => {
  test.skip(!!process.env.E2E_URL, 'a real box has its own name')
  expect((await (await request.get('/api/box')).json()).hostname).toBe('skybox')
})
