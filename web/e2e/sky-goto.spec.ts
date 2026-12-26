import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Go to of the Sky sheet (milestone I3b, ADR 0070): Go to asks the server what it WOULD do (`check_only`, which moves nothing), the answer is the
// confirmation in words, and only the second press sends the real request. Cancel lies on the rectangle of Go to; the button that moves is the row below.
// The sky's read routes and the Go to's answers are made by the test (the simulators have no sky pack, and the Sun is not near on demand); one test asks
// the real server's `check_only` and shows that it never moves. The mount, the status and STOP are the simulators'.

const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const NOW = Math.floor(Date.now() / 1000)
const m33 = { id: 'dso:M 33', name: 'M 33', names: ['M 33', 'Triangulum Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.5641, dec_deg: 30.66, mag: 5.7, size_arcmin: [70.8, 41.7], pa_deg: 23, constellation: 'Triangulum' }
const vis = (alt: number, sunAlt = -30) => ({
  site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: alt, az_deg: 225, above_limit: alt >= 30 }, state: 'crosses',
  rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: sunAlt, separation_deg: 124 }, moon: { separation_deg: 95 },
})
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const CARD = /\/api\/sky\/objects\/[^?]+/
const GOTO = /\/api\/mount\/goto$/
const ok = { would: 'go', kind: 'ok', ra_hours: 1.57, dec_deg: 30.7, separation_sun_deg: 124, alt_deg: 58, below_limit: false, ends_tracking_on: true, turn_deg: 14 }
const sunRefusal = (ticket: string, expires = 60) => ({ would: 'refuse', kind: 'sun', reason: 'Venus is 11 degrees from the Sun, which is up: a telescope without a solar filter must not point there.', reason_key: 'error.goto.near_the_sun', reason_params: { name_The: 'Venus', sep: '11' }, ra_hours: 1.57, dec_deg: 30.7, separation_sun_deg: 11.2, alt_deg: 38, ends_tracking_on: true, turn_deg: 11, near_sun: { ticket, expires_s: expires, separation_deg: 11.2 } })

type Sent = Record<string, unknown>

/** The Go to route answered by the test: what each body gets, and what was sent. */
async function mockGoto(page: Page, answer: (body: Sent) => { status: number; body: unknown }): Promise<Sent[]> {
  const sent: Sent[] = []
  await page.route(GOTO, (r) => {
    const body = JSON.parse(r.request().postData() ?? '{}') as Sent
    sent.push(body)
    const a = answer(body)
    return json(r, a.status, a.body)
  })
  return sent
}

async function openCard(page: Page, alt = 58, sunAlt = -30) {
  await page.route(CARD, (r) => json(r, 200, { object: m33, visibility: vis(alt, sunAlt) }))
  await page.goto('/#sky/dso%3AM%2033')
  await expect(page.getByTestId('sky-card')).toBeVisible()
}

async function patchStatus(page: Page, patch: (s: any) => void) { // eslint-disable-line @typescript-eslint/no-explicit-any
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
    ws.onMessage((m) => server.send(m))
  })
}

const rect = async (page: Page, id: string) => (await page.getByTestId(id).boundingBox())!

test.describe('Sky sheet: Go to', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await put(page, '/ui', { key: 'ui.tour_seen', value: true })
    await page.addInitScript(() => localStorage.removeItem('rf-sky-recents'))
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

  test('a Go to that flips says so and gives the turn of the axis, not the distance on the sky (#677)', async ({ page }) => {
    await mockGoto(page, () => ({ status: 200, body: { ...ok, turn_deg: 2.6, flip: true, axis_turn: { ra_deg: 177, dec_deg: 120 } } }))
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-turn')).toContainText('will flip to the other side of the pier: the right ascension axis turns 177° to M 33')
    await expect(page.getByTestId('sky-ask-turn')).not.toContainText('3°')
    await page.getByTestId('sky-ask-cancel').click()
  })

  test('Go to asks first (check_only), shows the answer in words, Cancel sits on Go to, the second press sends confirm and the sheet stays open', async ({ page }) => {
    const sent = await mockGoto(page, (b) => b.confirm ? { status: 200, body: { target: 'point', name: 'M 33' } } : { status: 200, body: ok })
    let moving = false
    await patchStatus(page, (s) => { if (moving && s.mount) s.goto = { target: 'point', name: 'M 33', phase: 'slewing', ra_hours: 1.57, dec_deg: 30.7, from_ra_hours: 1, from_dec_deg: 10, distance_deg: 9, attempt: 0 } })
    await openCard(page)
    const before = await rect(page, 'sky-goto')
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-foot')).toHaveAttribute('role', 'alertdialog')
    expect(sent).toEqual([{ object_id: 'dso:M 33', check_only: true }]) // asking moves nothing and names the object by its id alone
    await expect(page.getByTestId('sky-ask-head')).toHaveText('Go to M 33?')
    const text = page.getByTestId('sky-ask-text')
    await expect(text).toContainText('turn 14° to M 33')
    await expect(text).toContainText('right ascension 01h 34m')
    await expect(page.getByTestId('sky-ask-facts')).toContainText('58° up. The Sun is down, 124° away.')
    // Cancel is exactly where Go to was; the button that moves is the row below, and has no overlap with Cancel
    const cancel = await rect(page, 'sky-ask-cancel'), confirm = await rect(page, 'sky-ask-confirm')
    expect(Math.abs(cancel.x - before.x)).toBeLessThan(1); expect(Math.abs(cancel.y - before.y)).toBeLessThan(1)
    expect(Math.abs(cancel.width - before.width)).toBeLessThan(1); expect(Math.abs(cancel.height - before.height)).toBeLessThan(1)
    expect(confirm.y).toBeGreaterThanOrEqual(cancel.y + cancel.height + 7)
    expect(confirm.height).toBeGreaterThanOrEqual(56)
    await expect(page.getByTestId('sky-ask-cancel')).toBeFocused()
    // armed after half a second; a tap before that is answered in words and sends nothing
    const btn = page.getByTestId('sky-ask-confirm')
    await expect(btn).toHaveText('Go to M 33')
    await expect(btn).toHaveAttribute('data-armed', '1')
    await btn.click()
    await expect.poll(() => sent.length).toBe(2)
    expect(sent[1]).toEqual({ object_id: 'dso:M 33', confirm: true }) // no ticket, no override, no coordinate
    moving = true
    await expect(page.getByTestId('sky-strip')).toContainText('Going to M 33')
    await expect(page.getByTestId('sky-sheet')).toBeVisible() // the sheet stays open
    await expect(page.getByTestId('sky-goto')).toHaveAttribute('aria-disabled', 'true')
    await expect(page.getByTestId('sky-goto-why')).toContainText('already moving')
  })

  test('Cancel sends nothing; a second tap in the same place cannot confirm', async ({ page }) => {
    const sent = await mockGoto(page, () => ({ status: 200, body: ok }))
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '1')
    await page.getByTestId('sky-ask-cancel').click()
    await expect(page.getByTestId('sky-foot')).not.toHaveAttribute('role', 'alertdialog')
    expect(sent.filter((b) => b.confirm)).toEqual([])
  })

  test('a question left alone closes after 30 s with the reason and Ask again; a hidden page does not burn the time; nothing is sent', async ({ page }) => {
    const sent = await mockGoto(page, () => ({ status: 200, body: { ...ok, kind: 'leave' } }))
    await page.addInitScript(() => { (window as any).__hid = false; Object.defineProperty(document, 'hidden', { configurable: true, get: () => (window as any).__hid }) }) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.clock.install()
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-head')).toHaveText('Go to M 33? Tracking stops.')
    await expect(page.getByTestId('sky-ask-safe')).toBeVisible()
    await expect(page.getByTestId('sky-ask-confirm')).toHaveText('Go to M 33')
    await expect(page.getByTestId('sky-ask-confirm')).not.toHaveClass(/danger/)
    await page.evaluate(() => { (window as any).__hid = true }) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.clock.runFor(70_000)
    await expect(page.getByTestId('sky-ask-confirm')).toBeVisible()
    await page.evaluate(() => { (window as any).__hid = false }) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.clock.runFor(22_000)
    await expect(page.getByTestId('sky-ask-ready')).toContainText('closes in')
    await page.clock.runFor(10_000)
    const gone = page.getByTestId('sky-ask-timeout')
    await expect(gone).toContainText('Go to M 33 was not started: the question closed after 30 s without an answer. Nothing was sent to the mount.')
    expect(sent.filter((b) => b.confirm)).toEqual([])
    await page.getByTestId('sky-ask-again').click()
    await expect(page.getByTestId('sky-ask-confirm')).toBeVisible()
    await expect(gone).toHaveCount(0)
  })

  test('an unusual move says so on its button and arms for longer, and an early tap sends nothing', async ({ page }) => {
    const sent = await mockGoto(page, () => ({ status: 200, body: { ...ok, kind: 'user' } }))
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-head')).toHaveText('Go to M 33, your own coordinates?')
    const btn = page.getByTestId('sky-ask-confirm')
    await expect(btn).toHaveText('Go to my coordinates')
    await expect(btn).toHaveAttribute('data-armed', '0')
    await expect(page.getByTestId('sky-ask-ready')).toContainText('Ready in a moment.')
    await btn.click({ force: true })
    expect(sent.filter((b) => b.confirm)).toEqual([])
    await expect(btn).toHaveAttribute('data-armed', '1')
  })

  test('a refusal is shown in words with what to do and sends nothing; the Aim tab is one tap away', async ({ page }) => {
    const sent = await mockGoto(page, () => ({ status: 200, body: { would: 'refuse', kind: 'ok', reason: 'no mount connected', reason_key: 'error.no_mount_connected', reason_params: {}, ra_hours: 1.57, dec_deg: 30.7, separation_sun_deg: 124, alt_deg: 58, ends_tracking_on: false } }))
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-head')).toHaveText('Go to M 33 is not possible now')
    await expect(page.getByTestId('sky-ask-reason')).toHaveText('no mount connected')
    await expect(page.getByTestId('sky-ask-text')).toContainText('Connect the mount on the Aim tab')
    await expect(page.getByTestId('sky-ask-confirm')).toHaveCount(0)
    expect((await rect(page, 'sky-ask-close')).height).toBeGreaterThanOrEqual(56)
    await page.getByRole('button', { name: 'Open the Aim tab' }).click()
    await expect(page.getByTestId('sky-sheet')).toHaveCount(0)
    expect(sent.filter((b) => b.confirm)).toEqual([])
  })

  test('near the Sun: the way past is a tick that gets a fresh ticket, the button names the distance, and the real request carries the ticket', async ({ page }) => {
    let n = 0
    const sent = await mockGoto(page, (b) => b.confirm ? { status: 200, body: { target: 'point' } } : { status: 200, body: sunRefusal(`T${++n}`) })
    await openCard(page, 38, 40)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-head')).toHaveText('M 33 is 11° from the Sun')
    await expect(page.getByTestId('sky-ask-text')).toContainText('destroys the camera and blinds an eye')
    // the heading says how near once: the server's refusal is not repeated under it, and nothing talks of tickets or check_only
    await expect(page.getByTestId('sky-ask-reason')).toHaveCount(0)
    await expect(page.getByTestId('sky-ask-text')).not.toContainText(/degrees from the Sun|from the Sun\.|check_only/)
    const btn = page.getByTestId('sky-ask-confirm')
    await expect(btn).toHaveText('Go to M 33, 11° from the Sun')
    await expect(btn).toHaveAttribute('data-armed', '0')
    await btn.click({ force: true }) // not ticked: nothing
    expect(sent.filter((b) => b.confirm)).toEqual([])
    await page.getByTestId('sky-ask-tick').click()
    await expect(page.getByTestId('sky-ask-ticket')).toContainText('ends in')
    await expect(page.getByTestId('sky-ask-ticket')).toContainText('never saved')
    await expect(btn).toHaveAttribute('data-armed', '1')
    expect((await page.getByTestId('sky-ask-tick').boundingBox())!.height).toBeGreaterThanOrEqual(24)
    await btn.click()
    await expect.poll(() => sent.filter((b) => b.confirm).length).toBe(1)
    expect(sent.filter((b) => b.confirm)[0]).toEqual({ object_id: 'dso:M 33', confirm: true, allow_near_sun: true, near_sun_ticket: 'T2' }) // the tick's ticket, not the first answer's
    // the ticket is never kept: not in the page's storage
    const kept = await page.evaluate(() => JSON.stringify([localStorage, sessionStorage]) + document.cookie)
    expect(kept).not.toContain('T2')
  })

  test('an expired ticket clears the tick, greys the button and says to ask again; ticking again asks again', async ({ page }) => {
    let n = 0
    const sent = await mockGoto(page, (b) => b.confirm ? { status: 200, body: {} } : { status: 200, body: sunRefusal(`T${++n}`, n === 2 ? 2 : 60) })
    await openCard(page, 38, 40)
    await page.getByTestId('sky-goto').click()
    await page.getByTestId('sky-ask-tick').click() // T2: two seconds
    await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '1')
    await expect(page.getByTestId('sky-ask-ticket')).toContainText('The permission ended', { timeout: 8000 })
    await expect(page.getByTestId('sky-ask-tick')).not.toBeChecked()
    await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '0')
    await page.getByTestId('sky-ask-confirm').click({ force: true })
    expect(sent.filter((b) => b.confirm)).toEqual([])
    await page.getByTestId('sky-ask-tick').click() // asks the server again
    await expect(page.getByTestId('sky-ask-ticket')).toContainText('ends in')
    expect(sent.filter((b) => b.check_only).length).toBe(3)
  })

  test('a ticket the server no longer accepts says so and asks again instead of retrying', async ({ page }) => {
    let n = 0
    const sent = await mockGoto(page, (b) => b.confirm ? { status: 400, body: { error: 'this override needs the one-use ticket', key: 'error.goto.ticket_invalid' } } : { status: 200, body: sunRefusal(`T${++n}`) })
    await openCard(page, 38, 40)
    await page.getByTestId('sky-goto').click()
    await page.getByTestId('sky-ask-tick').click()
    await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '1')
    await page.getByTestId('sky-ask-confirm').click()
    await expect(page.getByTestId('sky-ask-ticket')).toContainText('The permission ended')
    expect(sent.filter((b) => b.confirm).length).toBe(1)
    await expect(page.getByTestId('sky-ask-tick')).not.toBeChecked()
  })

  test('a refusal after the press replaces the buttons with the server\'s reason and a Close', async ({ page }) => {
    await mockGoto(page, (b) => b.confirm ? { status: 409, body: { error: 'a recording is running', key: 'error.a_recording_is_running' } } : { status: 200, body: ok })
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '1')
    await page.getByTestId('sky-ask-confirm').click()
    await expect(page.getByTestId('sky-ask-late')).toContainText('Go to M 33 was not started.')
    await expect(page.getByTestId('sky-ask-late')).toContainText('a recording is running')
    await page.getByTestId('sky-ask-close').click()
    await expect(page.getByTestId('sky-goto')).toBeVisible()
  })

  test('STOP in the strip stops a running slew by the same route as the header, and the sheet stays open', async ({ page }) => {
    const stops: string[] = []
    await page.route(/\/api\/mount\/stop/, (r) => { stops.push(r.request().method()); return json(r, 200, {}) })
    await mockGoto(page, (b) => b.confirm ? { status: 200, body: {} } : { status: 200, body: ok })
    let phase: 'idle' | 'slewing' | 'step2' = 'idle'
    await patchStatus(page, (s) => { if (phase !== 'idle' && s.mount) s.goto = { target: 'point', name: 'M 33', phase: 'slewing', ra_hours: 1.57, dec_deg: 30.7, from_ra_hours: 1, from_dec_deg: 10, distance_deg: 9, attempt: phase === 'step2' ? 1 : 0 } })
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-confirm')).toHaveAttribute('data-armed', '1')
    await page.getByTestId('sky-ask-confirm').click()
    phase = 'slewing'
    const strip = page.getByTestId('sky-strip')
    await expect(strip).toContainText('Going to M 33')
    await expect(strip).toContainText('9.0° left')
    phase = 'step2'
    await expect(strip).toContainText('second step')
    const stop = page.getByTestId('sky-stop')
    const b = (await stop.boundingBox())!
    expect(b.height).toBeGreaterThanOrEqual(64); expect(b.width).toBeGreaterThanOrEqual(120)
    await stop.click()
    await expect.poll(() => stops.length).toBe(1)
    expect(stops).toEqual(['POST'])
    phase = 'idle'
    await expect(strip).toContainText('Stopped before M 33')
    await expect(page.getByTestId('sky-sheet')).toBeVisible()
  })

  test('an unknown id and a user id say so in words, on the card and nothing is asked', async ({ page }) => {
    const sent = await mockGoto(page, () => ({ status: 200, body: ok }))
    await page.route(CARD, (r) => json(r, 404, { error: 'no such object', key: 'error.sky.no_such_object' }))
    await page.goto('/#sky/dso%3ANOPE%201')
    await expect(page.getByTestId('sky-notfound')).toContainText('This object is not in the sky data')
    await page.goto('/#sky/user%3A1234')
    await page.reload()
    await expect(page.getByTestId('sky-notfound')).toContainText('Your own objects are not available yet')
    expect(sent).toEqual([])
  })

  test('the question itself failing with 404 says so in words and leaves Go to as it was', async ({ page }) => {
    await mockGoto(page, () => ({ status: 404, body: { error: 'no such object', key: 'error.sky.no_such_object' } }))
    await openCard(page)
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-failed')).toContainText('This object is not in the sky data')
    await expect(page.getByTestId('sky-goto')).not.toHaveAttribute('aria-disabled', 'true')
  })

  test('the greyed reasons stay: no mount, and the old "later version" line is gone', async ({ page }) => {
    await openCard(page)
    await page.request.post('/api/mount/disconnect')
    await expect(page.getByTestId('sky-goto-why')).toContainText('No mount is connected')
    await expect(page.locator('body')).not.toContainText('later version')
    await page.getByTestId('sky-goto').click({ force: true })
    await expect(page.getByTestId('sky-foot')).not.toHaveAttribute('role', 'alertdialog')
  })

  test('the real server answers check_only (a planet by name: the box has no sky pack) and moves nothing', async ({ page }) => {
    await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
    const before = (await (await page.request.get('/api/status')).json()).goto
    expect(before == null).toBe(true)
    const r = await page.request.post('/api/mount/goto', { data: { target: 'jupiter', check_only: true } })
    expect(r.status()).toBe(200)
    const a = await r.json()
    expect(['go', 'refuse']).toContain(a.would)
    expect(typeof a.separation_sun_deg).toBe('number')
    expect(typeof a.alt_deg).toBe('number')
    if (a.would === 'refuse') expect(typeof a.reason).toBe('string')
    await page.waitForTimeout(500)
    const st = await (await page.request.get('/api/status')).json()
    expect(st.goto == null).toBe(true)
    const bad = await page.request.post('/api/mount/goto', { data: { object_id: 'user:00000000-0000-0000-0000-000000000000', check_only: true } })
    expect(bad.status()).toBe(404)
  })

  for (const [w, h] of [[320, 568], [360, 740], [390, 844]]) {
    test(`at ${w} x ${h} the confirmation fits: buttons in view, 44 px, no page scroll, Cancel on Go to`, async ({ page }, info) => {
      test.skip(info.project.name !== 'phone', 'the size is set here')
      await page.setViewportSize({ width: w, height: h })
      await mockGoto(page, (b) => b.confirm ? { status: 200, body: {} } : { status: 200, body: sunRefusal('T1') })
      await openCard(page, 38, 40)
      const before = await rect(page, 'sky-goto')
      await page.getByTestId('sky-goto').click()
      await page.getByTestId('sky-ask-tick').click()
      const bad = await page.evaluate(([vw, vh]) => {
        const out: string[] = []
        if (document.documentElement.scrollWidth > vw || document.documentElement.scrollHeight > vh + 1) out.push('page scrolls')
        for (const e of Array.from(document.querySelectorAll<HTMLElement>('[data-testid=sky-foot] button, [data-testid=sky-foot] input'))) {
          const r = e.getBoundingClientRect()
          const box = e.matches('input') ? 24 : 43.5
          if (r.height < box) out.push(`${e.innerText} is ${r.height} high`)
          if (r.right > vw + 0.5 || r.left < -0.5) out.push(`${e.innerText} sticks out`)
          if (r.bottom > vh - 44) out.push(`${e.innerText || e.tagName} under the status bar (${r.bottom})`)
        }
        return out
      }, [w, h])
      expect(bad).toEqual([])
      const cancel = await rect(page, 'sky-ask-cancel')
      expect(Math.abs(cancel.x - before.x)).toBeLessThan(1)
      expect(cancel.y + cancel.height).toBeLessThanOrEqual(h)
    })
  }
})
