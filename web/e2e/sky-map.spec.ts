import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'
import { HAS_DEEP, needArtifact, serveArtifact } from './skyview'

// The map in the Sky sheet (milestone I6): the component draws what the box says, a tap is only a suggestion that ends in the same selection and card as a
// search pick, the map never sends a move, the red theme is the component's own strict red, and a map that cannot start leaves the rest of the sheet working.
// The map specs need a built skyview artifact (SKYVIEW_E2E_DIR, see skyview.ts); the sky's own routes are answered here, the simulators have no sky pack.

const NOW = Math.floor(Date.now() / 1000)
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
const json = (route: Route, status: number, body: unknown) => route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body) })
const m31 = { id: 'dso:NGC 224', name: 'M 31', names: ['M 31', 'Andromeda Galaxy'], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 0.7123, dec_deg: 41.27, mag: 3.4, size_arcmin: [190, 60], pa_deg: 35, constellation: 'Andromeda', match: 'designation', copies_catalogue: false }
const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }

async function stubSky(page: Page) {
  await page.route(/\/api\/sky\/objects\?/, (r) => json(r, 200, { q: 'm31', limit: 20, objects: [m31], pack: { state: 'ready' } }))
  await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, { object: m31, visibility: vis }))
}
const posts = (page: Page) => { const out: string[] = []; page.on('request', (r) => { if (r.method() !== 'GET' && /\/api\/(mount|sky)\//.test(r.url())) out.push(`${r.method()} ${new URL(r.url()).pathname}`) }); return out }
const mapState = (page: Page) => page.getByTestId('sky-map').getAttribute('data-state')
const el = (page: Page) => page.locator('sky-view')

test.describe('the map in the Sky sheet', () => {
  test.setTimeout(120_000) // the map loads the pack and compiles wasm: slow on a busy machine

  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await put(page, '/site', { latitude: 40, longitude: -105 })
    await put(page, '/ui', { key: 'ui.theme', value: 'night' })
    await page.addInitScript(() => { localStorage.removeItem('rf-sky-recents'); localStorage.removeItem('rf-sky-panel') })
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

  test('a panel that covers the whole map offers Show map, and full is never remembered', async ({ page }, info) => {
    test.skip(info.project.name !== 'phone', 'only a phone has the panel over the map')
    await stubSky(page)
    await page.goto('/#sky')
    const panel = page.getByTestId('sky-body')
    await expect(panel).toHaveAttribute('data-h', 'half')
    await expect(page.getByTestId('sky-showmap')).toBeHidden()
    await page.getByTestId('sky-handle').click()
    await expect(panel).toHaveAttribute('data-h', 'full')
    const b = (await page.getByTestId('sky-showmap').boundingBox())!
    expect(b.height).toBeGreaterThanOrEqual(44)
    await page.getByTestId('sky-showmap').click()
    await expect(panel).toHaveAttribute('data-h', 'half')
    // left at full, or stored full by an older version: the sheet opens at half
    await page.getByTestId('sky-handle').click()
    expect(await page.evaluate(() => localStorage.getItem('rf-sky-panel'))).toBe('half')
    await page.addInitScript(() => localStorage.setItem('rf-sky-panel', 'full'))
    await page.reload()
    await expect(panel).toHaveAttribute('data-h', 'half')
  })

  test('a map that cannot start says so and leaves search and the card working', async ({ page }) => {
    await stubSky(page)
    await page.route('**/api/sky/setup', (r) => r.fulfill({ status: 503, contentType: 'application/json', body: JSON.stringify({ error: 'no data', key: 'error.sky.no_data' }) }))
    await page.goto('/#sky')
    await expect(page.getByTestId('sky-map-failed')).toContainText('The sky map cannot be drawn')
    await page.getByTestId('sky-search').fill('m31')
    await page.getByTestId('sky-result').click()
    await expect(page.getByTestId('sky-card')).toContainText('M 31')
    await page.getByTestId('sky-search').fill('')
    await page.getByTestId('sky-card').getByRole('button', { name: 'Close' }).click().catch(() => {})
  })

  test('the deep star pack is offered to the map only when the box has it, and the slow-device knobs are set', async ({ page }) => {
    needArtifact()
    test.skip(!HAS_DEEP, 'no dp/ (the deep star pack) in SKYVIEW_E2E_DIR')
    await serveArtifact(page)
    await stubSky(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page)).toBe('ready')
    await expect(el(page)).toHaveAttribute('pack-deep', /^\/sky\/deep\/[0-9A-Za-z._+-]+\/$/)
    await expect(el(page)).toHaveAttribute('idle-fps', '4')
    // a field under 3 degrees asks for it: its files are read from the box and nothing else is
    const asked: string[] = []
    page.on('request', (r) => { if (r.url().includes('/sky/deep/')) asked.push(new URL(r.url()).pathname.split('/').pop() ?? '') })
    const deep = page.evaluate(() => new Promise<string>((ok) => { const e = document.querySelector('sky-view')!; e.addEventListener('sky-deep', () => ok('deep'), { once: true }); e.addEventListener('sky-deep-error', () => ok('error'), { once: true }); (e as unknown as { setView(a: number, b: number, c: number): void }).setView(83.8, -5.4, 0.8) }))
    expect(await deep).toBe('deep')
    expect(asked).toEqual(expect.arrayContaining(['manifest.json', 'stars-L2.svs', 'stars-L3.svs', 'stars-L4.svs']))
  })

  test('without a deep pack on the box the map asks for none', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await page.route(/\/sky\/deep\//, (r) => r.fulfill({ status: 404, body: '' }))
    await stubSky(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page)).toBe('ready')
    await expect(el(page)).not.toHaveAttribute('pack-deep', /./)
  })

  test('the map is drawn, in the box\'s site, with the app\'s theme', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    const st = await el(page).evaluate((e: any) => e.getState()) // eslint-disable-line @typescript-eslint/no-explicit-any
    expect(st.w).toBeGreaterThan(200)
    expect(st.theme).toBe('default')
    // the map's size is the same with the panel at every height and with a card open
    const size = async () => (await page.getByTestId('sky-map').boundingBox())!
    const a = await size()
    await page.getByTestId('sky-handle').click(); await page.getByTestId('sky-handle').click()
    const b = await size()
    expect([b.width, b.height]).toEqual([a.width, a.height])
    // nothing scrolls
    expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight && document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
    for (const id of ['sky-zoom-in', 'sky-zoom-out', 'sky-recentre']) { const bb = (await page.getByTestId(id).boundingBox())!; expect(bb.width).toBeGreaterThanOrEqual(44); expect(bb.height).toBeGreaterThanOrEqual(44) }
  })

  test('the field rectangle is the sensor in degrees (a square sensor is square), on every profile, and absent without optics', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    let patch: (s: Record<string, any>) => void = () => {} // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    patch = (s) => {
      s.profile = 'planet'
      s.camera = { ...(s.camera ?? { driver: 'sim', id: 'x', name: 'Square', controls: [], temperature_c: null, bits: 16, fps: 0, mean: 0, saturated: 0, histogram: [] }), width: 3008, height: 3008, binning: 1 }
      s.optics = { ...s.optics, focal_length_mm: 1500, focal_multiplier: 1.25, effective_focal_mm: 1875, pixel_size_um: 3.76, binning: 1 }
      s.rotator = null; s.solve = null
    }
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    const side = 2 * Math.atan(3008 * 3.76e-3 / 2 / 1875) * 180 / Math.PI
    await expect.poll(async () => { const v = await el(page).getAttribute('fov-rect'); return v ? v.split(',').map(Number) : null }, { timeout: 30_000 }).toEqual([Number(side.toFixed(5)), Number(side.toFixed(5)), 0])
    // no optics: the component's own default box is not drawn (its field layers go off), the attribute is never the default shape
    patch = (s) => { s.optics = { ...s.optics, effective_focal_mm: null, pixel_size_um: null } }
    await expect.poll(() => el(page).evaluate((e: any) => e.layers.fov), { timeout: 30_000 }).toBe(false) // eslint-disable-line @typescript-eslint/no-explicit-any
  })

  test('the red theme is the component\'s strict red, and day is its light theme', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    await put(page, '/ui', { key: 'ui.theme', value: 'red' })
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => el(page).evaluate((e: any) => e.getState().theme), { timeout: 30_000 }).toBe('night') // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.evaluate(() => { document.documentElement.dataset.theme = 'day' })
    await expect.poll(() => el(page).evaluate((e: any) => e.getState().theme), { timeout: 30_000 }).toBe('default') // eslint-disable-line @typescript-eslint/no-explicit-any
    await put(page, '/ui', { key: 'ui.theme', value: 'night' })
  })

  test('a tap on an object is a suggestion: the same selection and card as a search pick, and nothing is sent that moves', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    const sent = posts(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    // bring the object to a known place under the finger (clear of the slider and the buttons on the map), then tap it there
    const at = await el(page).evaluate(async (e: any) => { // eslint-disable-line @typescript-eslint/no-explicit-any
      const p = e.hostPosition('dso:NGC 224'), wait = (ms: number) => new Promise((r) => setTimeout(r, ms))
      for (const dy of [-6, -3, 0, 3, 6, 10, -10]) { // the first place where nothing of the sheet lies over the object (the slider, the buttons, the panel)
        e.setView(p[0], p[1] + dy, 20); await wait(400); e.selectHostId('dso:NGC 224'); await wait(400)
        const sel = e.getState().selection, r = e.getBoundingClientRect()
        if (sel && document.elementFromPoint(r.x + sel[0], r.y + sel[1]) === e) return sel
      }
      return null
    })
    expect(at).not.toBeNull()
    const box = (await el(page).boundingBox())!
    await page.mouse.click(box.x + at![0], box.y + at![1])
    await expect(page).toHaveURL(/#sky\/dso%3ANGC%20224/)
    await expect(page.getByTestId('sky-card')).toContainText('M 31')
    expect(sent.filter((s) => /goto|slew|stop|sync/.test(s))).toEqual([])
    // the card closes: the same state a search pick leaves
    await page.keyboard.press('Escape')
    await expect(page.getByTestId('sky-card')).toHaveCount(0)
  })

  test('a search pick centres the map on the object in the part that shows above the card', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    await page.getByTestId('sky-search').fill('m31')
    await page.getByTestId('sky-result').click()
    await expect(page.getByTestId('sky-card')).toBeVisible()
    await expect.poll(() => el(page).evaluate((e: any) => e.getState().selection !== null), { timeout: 30_000 }).toBe(true) // eslint-disable-line @typescript-eslint/no-explicit-any
    const map = (await page.getByTestId('sky-map').boundingBox())!, panel = (await page.getByTestId('sky-body').boundingBox())!
    const portrait = panel.width > map.width * 0.8
    // the component keeps the ground level, so this holds at any hour only because the shift is made in altitude and azimuth
    if (portrait) await expect.poll(async () => { const at = await el(page).evaluate((e: any) => e.getState().selection); return at ? at[1] + map.y : Infinity }).toBeLessThan(panel.y) // eslint-disable-line @typescript-eslint/no-explicit-any
  })

  test('Layers: switches reach the component, are 44 px, persist after a reload, and a layer that draws nothing is greyed with its reason', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    await page.getByTestId('sky-layers-open').click()
    const sw = page.getByTestId('sky-layer-constellation_lines')
    await expect(sw).toHaveAttribute('role', 'switch')
    await expect(sw).toBeChecked()
    const row = await sw.locator('xpath=ancestor::label').boundingBox()
    expect(row!.height).toBeGreaterThanOrEqual(44)
    await sw.locator('xpath=ancestor::label').click()
    await expect(sw).not.toBeChecked()
    await expect.poll(() => el(page).evaluate((e: any) => e.layers.constellation_lines), { timeout: 30_000 }).toBe(false) // eslint-disable-line @typescript-eslint/no-explicit-any
    // a layer the component marks as not drawing yet is greyed and says why
    const later = page.locator('[data-testid^=sky-layer-]:disabled').first()
    if (await later.count()) await expect(page.getByText('Not in this version yet').first()).toBeVisible()
    await page.getByTestId('sky-layers-close').click()
    await page.reload()
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => el(page).evaluate((e: any) => e.layers.constellation_lines), { timeout: 30_000 }).toBe(false) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith('rf-sky-layers-')).forEach((k) => localStorage.removeItem(k)))
  })

  test('a fresh map has the Ground on, and turning it off is remembered', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => el(page).evaluate((e: any) => e.layers.horizon_fill), { timeout: 30_000 }).toBe(true) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.getByTestId('sky-layers-open').click()
    const sw = page.getByTestId('sky-layer-horizon_fill')
    await expect(sw).toBeChecked()
    await sw.locator('xpath=ancestor::label').click()
    await expect(sw).not.toBeChecked()
    await expect.poll(() => el(page).evaluate((e: any) => e.layers.horizon_fill), { timeout: 30_000 }).toBe(false) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.getByTestId('sky-layers-close').click()
    await page.reload()
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => el(page).evaluate((e: any) => e.layers.horizon_fill), { timeout: 30_000 }).toBe(false) // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.evaluate(() => Object.keys(localStorage).filter((k) => k.startsWith('rf-sky-layers-')).forEach((k) => localStorage.removeItem(k)))
  })

  test('the sky strip moves the map\'s time and never the mount; Now is always there and puts it back', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    const sent = posts(page)
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    const track = page.getByTestId('sky-time-track'), now = page.getByTestId('sky-time-now')
    await expect(track).toBeVisible({ timeout: 30_000 })
    await expect(now).toBeDisabled()
    expect((await now.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    expect((await track.boundingBox())!.height).toBeGreaterThanOrEqual(44)
    await track.focus()
    for (let i = 0; i < 3; i++) await page.keyboard.press('Shift+ArrowRight') // three hours ahead
    await expect(now).toBeEnabled()
    await expect(page.getByTestId('sky-time-strip')).toHaveAttribute('data-moved', '')
    await expect.poll(() => el(page).evaluate((e: any) => e.time !== null && e.time.getTime() > Date.now() + 600_000), { timeout: 30_000 }).toBe(true) // eslint-disable-line @typescript-eslint/no-explicit-any
    expect(sent.filter((x) => /mount|goto|slew/.test(x))).toEqual([])
    expect(await page.evaluate(() => document.documentElement.scrollHeight <= window.innerHeight && document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
    await now.click()
    await expect(now).toBeDisabled()
    await expect.poll(() => el(page).evaluate((e: any) => e.time), { timeout: 30_000 }).toBeNull() // eslint-disable-line @typescript-eslint/no-explicit-any
    expect(sent.filter((x) => /mount|goto|slew/.test(x))).toEqual([])
  })

  test('the Frame button puts the camera field on the selected object, and back on the mount; the Layers sheet offers the planets\' moons', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await stubSky(page)
    let patch: (s: Record<string, any>) => void = () => {} // eslint-disable-line @typescript-eslint/no-explicit-any
    await page.routeWebSocket(/\/api\/ws/, (ws) => {
      const server = ws.connectToServer()
      server.onMessage((m) => { try { const s = JSON.parse(String(m)); patch(s); ws.send(JSON.stringify(s)) } catch { ws.send(m) } })
      ws.onMessage((m) => server.send(m))
    })
    patch = (s) => {
      s.camera = { ...(s.camera ?? { driver: 'sim', id: 'x', name: 'Cam', controls: [], temperature_c: null, bits: 16, fps: 0, mean: 0, saturated: 0, histogram: [] }), width: 3008, height: 3008, binning: 1 }
      s.optics = { ...s.optics, focal_length_mm: 1500, focal_multiplier: 1.25, effective_focal_mm: 1875, pixel_size_um: 3.76, binning: 1 }
    }
    await page.goto('/#sky')
    await expect.poll(() => mapState(page), { timeout: 60_000 }).toBe('ready')
    const frame = page.getByTestId('sky-frame')
    await expect(frame).toBeEnabled()
    expect((await frame.boundingBox())!.width).toBeGreaterThanOrEqual(44)
    await page.getByTestId('sky-search').fill('m31')
    await page.getByTestId('sky-result').click()
    await expect(page.getByTestId('sky-card')).toBeVisible()
    await frame.click()
    await expect(frame).toHaveAttribute('aria-pressed', 'true')
    const near = await el(page).evaluate((e: any) => { const p = e.hostPosition('dso:NGC 224'), c = e.frameCentre; return !!c && Math.abs(c.ra_deg - p[0]) < 0.01 && Math.abs(c.dec_deg - p[1]) < 0.01 }) // eslint-disable-line @typescript-eslint/no-explicit-any
    expect(near).toBe(true)
    await frame.click()
    await expect(frame).toHaveAttribute('aria-pressed', 'false')
    await page.getByTestId('sky-card').getByRole('button', { name: 'Close' }).click().catch(() => {})
    await page.getByTestId('sky-layers-open').click()
    await expect(page.getByTestId('sky-layer-planet_moons')).toHaveAttribute('role', 'switch')
  })

  test('Layers opens without a map too, and says there is nothing to switch', async ({ page }) => {
    await stubSky(page)
    await page.route('**/api/sky/setup', (r) => r.fulfill({ status: 503, contentType: 'application/json', body: JSON.stringify({ error: 'no data', key: 'error.sky.no_data' }) }))
    await page.goto('/#sky')
    await page.getByTestId('sky-layers-open').click()
    await expect(page.getByTestId('sky-layers-none')).toBeVisible()
    await page.getByTestId('sky-layers-close').click()
    await expect(page.getByTestId('sky-layers')).toHaveCount(0)
  })

  test('Settings > Sky: the section is there, opens at #settings/sky, links to Site and clock, and shows the credits as text', async ({ page }) => {
    needArtifact()
    await serveArtifact(page)
    await page.goto('/#settings/sky')
    await expect(page.getByTestId('sky-settings')).toBeVisible()
    await expect(page.getByTestId('sky-credits')).toContainText('Gaia')
    await expect(page.getByTestId('sky-credits')).toContainText('CC-BY-SA-3.0-IGO')
    await expect(page.getByTestId('sky-credits')).toContainText('non-commercial')
    await page.getByTestId('sky-settings-site').click()
    await expect(page).toHaveURL(/#settings\/site/)
  })

  test('Settings > Sky without sky data says so', async ({ page }) => {
    await page.route('**/api/sky/setup', (r) => r.fulfill({ status: 503, contentType: 'application/json', body: '{}' }))
    await page.goto('/#settings/sky')
    await expect(page.getByTestId('sky-credits-none')).toBeVisible()
  })

  test('the ? in the sheet starts the tour level The sky, which opens the sheet by itself', async ({ page }) => {
    await page.request.put('/api/ui', { data: { key: 'ui.tour_seen', value: true } })
    await page.goto('/#sky')
    await page.getByRole('button', { name: /Guides: a short tour of the sky/ }).click()
    await expect(page.locator('.tour-head')).toContainText('The sky')
    await expect(page.getByTestId('sky-sheet')).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.locator('.tour')).toHaveCount(0)
  })
})
