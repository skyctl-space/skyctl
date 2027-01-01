import { expect, Locator, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { needArtifact, serveArtifact } from './skyview'

// The Sky sheet without the map (milestone I3): the way in and out, search, the object card, a Go to that is greyed with its reason (the server takes an
// object in I2), the Stop strip while the mount moves, and the calm answers when the sky is busy, waits for a recording or has no data. The sky's own routes
// are answered by the test (the simulators have no sky pack); the mount, the recording and the status are the simulators'.

const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const NOW = Math.floor(Date.now() / 1000)

const m33 = { id: 'dso:M 33', name: 'M 33', names: ['M 33', 'Triangulum Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.5641, dec_deg: 30.66, mag: 5.7, size_arcmin: [70.8, 41.7], pa_deg: 23, constellation: 'Triangulum', match: 'designation', copies_catalogue: false }
const m31 = { ...m33, id: 'dso:NGC 224', name: 'M 31', names: ['M 31', 'Andromeda Galaxy'], mag: 3.4, size_arcmin: [190, 60], constellation: 'Andromeda' }
const vis = (alt: number) => ({
  site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: alt, az_deg: 225, above_limit: alt >= 30, look: { compass: 'sw', fists: alt < 0 ? 0 : Math.max(1, Math.round(alt / 10)), level: alt < 0 ? 'below' : alt < 10 ? 'low' : alt >= 80 ? 'overhead' : 'above' } }, state: 'crosses',
  rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 },
})
const json = (route: Route, status: number, body: unknown, headers: Record<string, string> = {}) => route.fulfill({ status, headers, contentType: 'application/json', body: JSON.stringify(body) })
const SEARCH = /\/api\/sky\/objects\?/
const CARD = /\/api\/sky\/objects\/[^?]+/

async function patchStatus(page: Page, patch: (s: any) => void) { // eslint-disable-line @typescript-eslint/no-explicit-any
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

async function openSky(page: Page): Promise<Locator> {
  await page.goto('/')
  await page.getByRole('tab', { name: /^Aim/ }).click()
  await page.getByTestId('sky-entry').click()
  const sheet = page.getByTestId('sky-sheet')
  await expect(sheet).toBeVisible()
  return sheet
}

test.describe('Sky sheet', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await page.addInitScript(() => localStorage.removeItem('rf-sky-recents'))
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

  test('the way in is a quiet row; the sky is not asked before the sheet opens; Camera closes it and focus returns', async ({ page }) => {
    const sky: string[] = []
    page.on('request', (r) => { if (/\/api\/sky\/|SkySheet/.test(r.url())) sky.push(r.url()) })
    await page.goto('/')
    await page.getByRole('tab', { name: /^Aim/ }).click()
    const entry = page.getByTestId('sky-entry')
    await expect(entry).toBeVisible()
    expect(sky).toEqual([])
    await entry.click()
    await expect(page).toHaveURL(/#sky$/)
    const sheet = page.getByTestId('sky-sheet')
    await expect(sheet).toBeVisible()
    await expect(page.getByTestId('sky-search')).toBeFocused()
    // the page under it does not scroll or grow, and the status bar is still there
    const fixed = await page.evaluate(() => ({ h: document.documentElement.scrollHeight <= window.innerHeight, w: document.documentElement.scrollWidth <= window.innerWidth }))
    expect(fixed).toEqual({ h: true, w: true })
    await expect(page.locator('.sbar')).toBeVisible()
    const box = await sheet.boundingBox(); const bar = await page.locator('.sbar').boundingBox()
    expect(box!.y + box!.height).toBeLessThanOrEqual(bar!.y + 1)
    await page.getByRole('button', { name: 'Camera: back to the picture' }).click()
    await expect(sheet).toHaveCount(0)
    await expect(page).not.toHaveURL(/#sky/)
    await expect(entry).toBeFocused()
  })

  test('a link to the sheet opens it and the Go to card has the same row @webkit', async ({ page }) => {
    await page.goto('/#sky')
    await expect(page.getByTestId('sky-sheet')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByTestId('sky-sheet')).toHaveCount(0)
    const utcH = (Date.now() % 86_400_000) / 3_600_000 // the Sun must be up for the launcher to be enabled
    await page.request.put('/api/site', { data: { latitude: 20, longitude: (((11 - utcH) * 15 + 180) % 360 + 360) % 360 - 180 } })
    await page.reload()
    await page.getByRole('tab', { name: /^Aim/ }).click()
    await page.getByTestId('goto-launch-btn').click()
    await page.getByTestId('goto-card').getByTestId('sky-entry').click()
    await expect(page.getByTestId('sky-sheet')).toBeVisible()
  })

  test('search waits for a pause in the typing, asks once, and shows the answer; a recent comes back on the next opening', async ({ page }) => {
    const asked: string[] = []
    await page.route(SEARCH, (r) => { asked.push(new URL(r.request().url()).searchParams.get('q')!); return json(r, 200, { q: 'm33', limit: 20, objects: [m33, m31], pack: { state: 'ready' } }) })
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(58) }))
    await openSky(page)
    const box = page.getByTestId('sky-search')
    await box.pressSequentially('m33', { delay: 30 })
    await expect(page.getByTestId('sky-result')).toHaveCount(2)
    expect(asked).toEqual(['m33'])
    await expect(page.getByTestId('sky-result').first()).toContainText('Triangulum Galaxy')
    await page.getByTestId('sky-result').first().click()
    await expect(page).toHaveURL(/#sky\/dso%3AM%2033/)
    await expect(page.getByTestId('sky-card')).toContainText('M 33')
    await page.getByRole('button', { name: 'Camera: back to the picture' }).click()
    await page.getByTestId('sky-entry').click()
    await page.getByTestId('sky-tab-recent').click() // the Sun profile opens on the solar system (I10)
    await expect(page.getByTestId('sky-recent')).toHaveCount(1)
    await expect(page.getByTestId('sky-recent')).toContainText('M 33')
  })

  test('a stale answer never replaces a newer one', async ({ page }) => {
    let release: () => void = () => {}
    const slow = new Promise<void>((res) => { release = res })
    const asked: string[] = []
    await page.route(SEARCH, async (r) => {
      const q = new URL(r.request().url()).searchParams.get('q')
      asked.push(q!)
      if (q === 'm3') { await slow.catch(() => {}); return json(r, 200, { objects: [m31] }).catch(() => {}) }
      return json(r, 200, { objects: [m33] })
    })
    await openSky(page)
    const box = page.getByTestId('sky-search')
    await box.fill('m3')
    await expect.poll(() => asked).toEqual(['m3'])
    await box.fill('m33')
    await expect(page.getByTestId('sky-result')).toHaveCount(1)
    await expect(page.getByTestId('sky-result')).toContainText('M 33')
    release()
    await expect(page.getByTestId('sky-result')).toContainText('M 33')
  })

  test('nothing found says what to try', async ({ page }) => {
    await page.route(SEARCH, (r) => json(r, 200, { objects: [] }))
    await openSky(page)
    await page.getByTestId('sky-search').fill('zzzz')
    await expect(page.getByTestId('sky-none')).toContainText('Nothing is called “zzzz”')
  })

  test('a busy sky (429 with Retry-After) is said calmly and asked again by itself', async ({ page }) => {
    let n = 0
    await page.route(SEARCH, (r) => (++n === 1 ? json(r, 429, { error: 'busy', key: 'error.sky.busy' }, { 'Retry-After': '1' }) : json(r, 200, { objects: [m33] })))
    await openSky(page)
    await page.getByTestId('sky-search').fill('m33')
    await expect(page.getByTestId('sky-busy')).toContainText('Asking again in 1 s')
    await expect(page.getByTestId('sky-result')).toHaveCount(1)
  })

  test('a new question during a recording waits, and the sheet says so and what still works', async ({ page }) => {
    await page.route(SEARCH, (r) => json(r, 503, { error: 'waits', key: 'error.sky.waits_for_recording' }, { 'Retry-After': '10' }))
    await openSky(page)
    await page.getByTestId('sky-search').fill('m33')
    await expect(page.getByTestId('sky-waits')).toContainText('A recording is running')
    await expect(page.getByTestId('sky-waits')).toContainText('Objects you looked at before still open')
  })

  test('a box without the sky pack says "No sky data yet" and what to do', async ({ page }) => {
    await page.route(SEARCH, (r) => json(r, 503, { error: 'no data', key: 'error.sky.no_data', pack: { state: 'missing' } }))
    await openSky(page)
    await page.getByTestId('sky-search').fill('m33')
    await expect(page.getByTestId('sky-nodata')).toContainText('No sky data yet')
    await expect(page.getByTestId('sky-nodata')).toContainText('Update SkyCtl')
  })

  test('the card: what it is, when it is up, the Moon; Go to is live and looking sends nothing', async ({ page }) => {
    const posts: string[] = []
    page.on('request', (r) => { if (r.method() === 'POST' && /\/mount\//.test(r.url())) posts.push(r.url()) })
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(58) }))
    await page.goto('/#sky/dso%3AM%2033')
    const card = page.getByTestId('sky-card')
    await expect(card).toContainText('Triangulum Galaxy')
    await expect(page.getByTestId('sky-meta')).toContainText('Galaxy')
    await expect(page.getByTestId('sky-meta')).toContainText('magnitude 5.7')
    await expect(page.getByTestId('sky-verdict')).toContainText('Up now')
    await expect(page.getByTestId('sky-verdict')).toContainText('58° high')
    await expect(page.getByTestId('look-title')).toHaveText('South-west, about six fists up')
    await expect(page.getByTestId('look-sub')).toContainText('azimuth 225°, altitude 58°')
    await expect(page.getByTestId('sky-facts')).toContainText('71°')
    await expect(page.getByTestId('sky-facts')).toContainText('95° away')
    const go = page.getByTestId('sky-goto')
    await expect(go).not.toHaveAttribute('aria-disabled', 'true')
    await expect(page.getByTestId('sky-goto-why')).toHaveCount(0)
    expect((await go.boundingBox())!.height).toBeGreaterThanOrEqual(56)
    expect(posts).toEqual([]) // looking at a card moves nothing (the Go to question is in sky-goto.spec.ts)
  })

  test('where to look: a low object, a nearly overhead one and one below the horizon each say so in words, with the dial', async ({ page }) => {
    const card = page.getByTestId('where-to-look')
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(4) }))
    await page.goto('/#sky/dso%3AM%2033')
    await expect(page.getByTestId('look-title')).toHaveText('South-west, low: under one fist')
    await expect(page.getByTestId('look-sub')).toContainText('trees and roofs may hide it')
    expect((await page.getByTestId('look-dial').boundingBox())!.width).toBe(44)
    await page.unroute(CARD)
    await page.route(CARD, (r) => json(r, 200, { object: m31, visibility: vis(84) }))
    await page.goto('/#sky/dso%3ANGC%20224')
    await expect(page.getByTestId('look-title')).toHaveText('Nearly overhead')
    await expect(page.getByTestId('look-sub')).toContainText('look straight up')
    await page.unroute(CARD)
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(-20) }))
    await page.goto('/#sky/dso%3AM%2033')
    await expect(page.getByTestId('look-title')).toHaveText('Below the horizon')
    await expect(page.getByTestId('look-sub')).toContainText('Rises')
    await expect(card).toHaveAttribute('data-level', 'below')
  })

  test('where to look follows the map time: moving the slider asks the card for that moment and says so', async ({ page }) => {
    needArtifact()
    test.setTimeout(120_000)
    await serveArtifact(page)
    const asked: string[] = []
    await page.route(CARD, (r) => {
      const t = new URL(r.request().url()).searchParams.get('t')
      if (t) asked.push(t)
      return json(r, 200, { object: m33, visibility: t ? { ...vis(20), now: { ...vis(20).now, az_deg: 100, look: { compass: 'e', fists: 2, level: 'above' } } } : vis(58) })
    })
    await page.goto('/#sky/dso%3AM%2033')
    await expect(page.getByTestId('look-title')).toHaveText('South-west, about six fists up')
    await expect.poll(() => page.getByTestId('sky-map').getAttribute('data-state'), { timeout: 60_000 }).toBe('ready')
    const slider = page.getByTestId('sky-time-track')
    await slider.focus()
    await page.keyboard.press('Shift+ArrowRight')
    await expect(page.getByTestId('look-title')).toHaveText('East, about two fists up')
    await expect(page.getByTestId('look-sub')).toContainText("on the map's time")
    expect(asked.length).toBeGreaterThan(0)
    await page.getByTestId('sky-time-now').click()
    await expect(page.getByTestId('look-title')).toHaveText('South-west, about six fists up')
  })

  test('below the horizon, with no mount, and with no site each say their own reason', async ({ page }) => {
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(-20) }))
    await page.goto('/#sky/dso%3AM%2033')
    await expect(page.getByTestId('sky-goto-why')).toContainText('below the horizon. It rises at')
    await expect(page.getByTestId('sky-verdict')).toContainText('Below the horizon')
    await page.request.post('/api/mount/disconnect')
    await expect(page.getByTestId('sky-goto-why')).toContainText('No mount is connected')
    await page.getByRole('button', { name: 'Open the Aim tab' }).click()
    await expect(page.getByTestId('sky-sheet')).toHaveCount(0)
    await expect(page.getByRole('tab', { name: /^Aim/ })).toHaveAttribute('aria-selected', 'true')
  })

  test('with no site the card asks for one and Settings returns to the sheet with the object kept', async ({ page }) => {
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: null, visibility_reason: 'no_site' }))
    await page.goto('/#sky/dso%3AM%2033')
    await expect(page.getByTestId('sky-nosite')).toContainText('Set your site to see your own sky')
    await page.getByTestId('sky-nosite').getByRole('button', { name: 'Open Site and clock' }).click()
    await expect(page.getByRole('dialog', { name: 'Settings', exact: true })).toBeVisible()
    await expect(page.getByTestId('sky-sheet')).toHaveAttribute('data-behind', '1')
    await page.goBack()
    await expect(page.getByRole('dialog', { name: 'Settings', exact: true })).toHaveCount(0)
    await expect(page.getByTestId('sky-card')).toBeVisible()
    await expect(page).toHaveURL(/#sky\/dso%3AM%2033/)
  })

  test('while a recording runs the sheet shows the recording bar and Go to says why it is greyed', async ({ page }) => {
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(58) }))
    await expect.poll(async () => (await page.request.post('/api/capture/sequence', { data: { name: 'sky', frames: 400, format: 'ser' } })).text(), { timeout: 10_000 }).toContain('buffer_frames')
    await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state).not.toBe('idle')
    try {
      await page.goto('/#sky/dso%3AM%2033')
      await expect(page.getByTestId('settings-rec')).toBeVisible()
      await expect(page.getByTestId('sky-goto-why')).toContainText('A recording is running')
      // the recording bar lies over the top of the map: the Layers button is below it, the element at its own centre, and it opens the layers sheet
      const hit = () => page.getByTestId('sky-layers-open').evaluate((b) => { const r = b.getBoundingClientRect(); const e = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return e ? (b.contains(e) ? true : e.className + '|' + e.parentElement?.className) : null })
      await expect.poll(hit).toBe(true)
      await page.getByTestId('sky-layers-open').click()
      await expect(page.getByTestId('sky-layers-close')).toBeVisible()
    } finally {
      await page.request.post('/api/capture/stop', { data: {} })
    }
  })

  test('the Stop strip: 64 px at the foot while the mount moves, Stop stops, arrival offers the camera', async ({ page }) => {
    const stops: string[] = []
    await page.route(/\/api\/mount\/stop/, (r) => { stops.push(r.request().method()); return json(r, 200, {}) })
    let moving = true
    await patchStatus(page, (s) => {
      if (moving && s.mount) s.goto = { target: 'moon', phase: 'slewing', ra_hours: 3, dec_deg: 20, from_ra_hours: 1, from_dec_deg: 10, distance_deg: 9, attempt: 0 }
      else if (s.goto) s.goto = null
    })
    await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(58) }))
    await page.goto('/#sky/dso%3AM%2033')
    const strip = page.getByTestId('sky-time-strip')
    await expect(strip).toContainText('Going to')
    await expect(strip).toContainText('9.0° left')
    const sb = await strip.boundingBox(); const stop = page.getByTestId('sky-stop'); const b = await stop.boundingBox()
    expect(sb!.height).toBeGreaterThanOrEqual(64)
    expect(b!.height).toBeGreaterThanOrEqual(64); expect(b!.width).toBeGreaterThanOrEqual(120)
    // nothing tappable within 12 px of it
    const near = await page.evaluate(([x, y, w, h]) => Array.from(document.querySelectorAll('button, a, input')).filter((e) => !e.closest('[data-testid=sky-strip]') && !!e.closest('[data-testid=sky-sheet], .sbar')).filter((e) => {
      // only the part that can be seen and tapped: what a scroll area has cut off (a button further down the card) is not near anything
      const box = e.getBoundingClientRect()
      let top = box.top, bottom = box.bottom
      for (let up = e.parentElement; up; up = up.parentElement) {
        if (getComputedStyle(up).overflowY === 'visible') continue
        const clip = up.getBoundingClientRect(); top = Math.max(top, clip.top); bottom = Math.min(bottom, clip.bottom)
      }
      return box.width > 0 && bottom > top && box.right > x - 12 && box.left < x + w + 12 && bottom > y - 12 && top < y + h + 12
    }).map((e) => (e as HTMLElement).innerText), [b!.x, b!.y, b!.width, b!.height])
    expect(near).toEqual([])
    // the card above does not move when the strip comes and goes
    const top = (await page.getByTestId('sky-card').boundingBox())!.y
    await stop.click()
    await expect.poll(() => stops.length).toBe(1)
    moving = false
    await expect(strip).toContainText('Stopped before')
    expect((await page.getByTestId('sky-card').boundingBox())!.y).toBe(top)
    await strip.getByRole('button', { name: 'Show the camera' }).click()
    await expect(page.getByTestId('sky-sheet')).toHaveCount(0)
  })

  test('a lost connection greys Stop with the reason and sends nothing', async ({ page }) => {
    const stops: string[] = []
    await page.route(/\/api\/mount\/stop/, (r) => { stops.push('x'); return json(r, 200, {}) })
    let connections = 0
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      if (++connections > 1) { ws.close(); return } // the page tries again: the box stays gone
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); if (s.mount) s.goto = { target: 'moon', phase: 'slewing', ra_hours: 3, dec_deg: 20, from_ra_hours: 1, from_dec_deg: 10, distance_deg: 9, attempt: 0 }; ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
      lost = () => ws.close()
    })
    let lost = () => {}
    await page.goto('/#sky')
    const stop = page.getByTestId('sky-stop')
    await expect(stop).toBeVisible()
    await expect(stop).not.toHaveAttribute('aria-disabled', 'true')
    lost()
    await expect(stop).toHaveAttribute('aria-disabled', 'true')
    await expect(page.getByTestId('sky-time-strip')).toContainText('No connection to the computer')
    await stop.click({ force: true })
    expect(stops).toEqual([])
  })

  for (const [w, h] of [[320, 568], [360, 740], [390, 844]]) {
    test(`at ${w} x ${h} nothing is wider than the screen and every target is 44 px`, async ({ page }, info) => {
      test.skip(info.project.name !== 'phone', 'the size is set here')
      await page.setViewportSize({ width: w, height: h })
      await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(58) }))
      await page.goto('/#sky/dso%3AM%2033')
      await expect(page.getByTestId('sky-card')).toBeVisible()
      const bad = await page.evaluate(() => {
        const sheet = document.querySelector('[data-testid=sky-sheet]')!
        const out: string[] = []
        if (document.documentElement.scrollWidth > window.innerWidth) out.push('page wider')
        for (const e of Array.from(sheet.querySelectorAll<HTMLElement>('button, input'))) {
          const r = e.getBoundingClientRect()
          if (r.width === 0) continue
          if (r.height < 43.5) out.push(`${e.innerText || e.getAttribute('aria-label')} is ${r.height} high`)
          if (r.right > window.innerWidth + 0.5) out.push(`${e.innerText} sticks out`)
        }
        return out
      })
      expect(bad).toEqual([])
    })
  }
})
