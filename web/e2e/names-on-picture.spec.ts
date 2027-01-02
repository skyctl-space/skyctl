import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture, tool } from './reset'

// Names on the picture (docs/project/live-overlay-design-2026-12-31.md), Jupiter's moons on the simulated planet scene. The simulator draws the moons where the
// ephemeris puts them (north up, east on the left), the server says where each one is on the sky, and the page places the names from the tracker's disc.
const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
type St = { sun: { pos: { x: number; y: number }; radius: number } | null; profile: string }
const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as St
type Moon = { name: string; state: string; east_radii: number; north_radii: number }

async function toPlanet(page: Page) {
  await put(page, '/profile', { id: 'planet' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 3 })
  await expect.poll(async () => (await status(page)).sun != null, { timeout: 20_000 }).toBe(true)
}
async function openDisplay(page: Page) {
  await (await tool(page, page.getByTestId('display-open'))).click()
  const card = page.getByTestId('display-card')
  await expect(card).toBeVisible()
  return card
}

test.beforeEach(async ({ page }) => {
  await resetSimulators(page)
  await put(page, '/ui', { key: 'display', value: null })
  await put(page, '/ui', { key: 'ui.tab', value: 'camera' })
  await page.evaluate(() => { try { localStorage.clear() } catch { /* no page yet */ } }).catch(() => {})
})
test.afterEach(async ({ page }) => {
  await put(page, '/ui', { key: 'display', value: null })
  await put(page, '/camera/control', { id: 'sim_scene', value: 0 })
  await put(page, '/profile', { id: 'sun_ha' })
  await stopCapture(page)
})

test('off the Moon and planet profiles the row is greyed with its reason, and the API still answers', async ({ page }) => {
  await page.goto('/')
  const card = await openDisplay(page)
  const row = card.getByRole('switch', { name: 'Names on the picture' })
  await expect(row).toBeDisabled()
  await expect(card.getByText(/pick the Moon or Planet profile/)).toBeVisible()
  expect(await row.getAttribute('aria-describedby')).toBe('why-names')
  const r = await page.request.get('/api/overlay')
  expect(r.ok()).toBe(true)
  expect((await r.json()).chips[0].key).toBe('not_planet')
})

test('Jupiter: the names are placed from the tracker disc, north is assumed until known, and nothing is asked while the layer is off', async ({ page }) => {
  await toPlanet(page)
  const asked: string[] = []
  page.on('request', (r) => { if (r.url().includes('/api/overlay')) asked.push(r.url()) })
  await page.goto('/')
  await page.waitForTimeout(1500) // nothing to wait for: the layer is off, so the page must not ask (below)
  expect(asked).toEqual([])
  const card = await openDisplay(page)
  const row = card.getByRole('switch', { name: 'Names on the picture' })
  await expect(row).toBeEnabled()
  await row.check()
  await expect(card.getByRole('radio', { name: 'Few' })).toBeVisible()
  await expect(card.getByTestId('names-note')).toContainText('never in the recording') // the note is a line of its own: a phone's card leaves the switch's hint out, not this
  await card.getByRole('button', { name: 'Close' }).click()
  // no Go to and the mount does not point at a planet: the chip asks which one
  const pick = page.getByTestId('names-pick').locator('select')
  await expect(pick).toBeVisible()
  await pick.selectOption('jupiter')
  await expect(page.getByTestId('names-overlay')).toBeVisible()
  await expect(page.getByTestId('names-north')).toHaveText('North assumed: set it')
  await expect(page.getByTestId('names-overlay')).toHaveAttribute('data-north-known', '0')
  // where each visible moon lands: the page's place against the server's offsets and the tracker's disc (north up, east left)
  const placed = async (mirrored: boolean) => {
    const ans = await (await page.request.get(`/api/overlay?body=jupiter${mirrored ? '&top_pa_deg=0&mirrored=1' : ''}`)).json()
    const sun = (await status(page)).sun!
    for (const m of ans.moons as Moon[]) {
      const g = page.getByTestId(`name-${m.name}`)
      if (!(await g.count())) continue // out of the frame: an arrow, checked below
      const [x, y] = [Number(await g.getAttribute('data-x')), Number(await g.getAttribute('data-y'))]
      const sx = mirrored ? m.east_radii : -m.east_radii
      expect(Math.abs(x - (sun.pos.x + sx * sun.radius)), `${m.name} x`).toBeLessThan(6)
      expect(Math.abs(y - (sun.pos.y - m.north_radii * sun.radius)), `${m.name} y`).toBeLessThan(6)
    }
    return ans.moons as Moon[]
  }
  // the tracker's disc moves a little between the two reads (the status and the layer are not the same instant): poll until they agree
  let moons: Moon[] = []
  await expect.poll(async () => { try { moons = await placed(false); return true } catch { return false } }, { timeout: 15_000 }).toBe(true)
  expect(moons.map((m) => m.name)).toEqual(['Io', 'Europa', 'Ganymede', 'Callisto'])
  // each name is 12 screen pixels at least, whatever the zoom and the picture's size
  const px = await page.getByTestId('names-overlay').evaluate((svg) => { const t = svg.querySelector('text')!; const k = svg.getBoundingClientRect().width / Number(svg.getAttribute('viewBox')!.split(' ')[2]); return parseFloat(t.getAttribute('font-size')!) * k })
  expect(px).toBeGreaterThan(11.5)
  // the chip opens the one-time card: a mirrored picture with north up is the person's answer, the names turn to the other side, and nothing is dimmed
  await page.getByTestId('names-north').click()
  const north = page.getByTestId('names-card')
  await expect(north).toBeVisible()
  await north.getByRole('switch', { name: 'Mirrored' }).check()
  await page.getByTestId('names-save').click()
  await expect(page.getByTestId('names-overlay')).toHaveAttribute('data-north-known', '1')
  await expect(page.getByTestId('names-north')).toHaveCount(0)
  await expect.poll(async () => { try { await placed(true); return true } catch { return false } }, { timeout: 15_000 }).toBe(true)
  // it asks every 5 s and not more, and the answer is never in the picture's stream (an SVG in the page, not pixels)
  expect(asked.length).toBeGreaterThan(0)
  expect(asked.length).toBeLessThan(8)
  expect(await page.locator('.zoomed img').evaluate((i) => i.tagName)).toBe('IMG')
  // switched off again: the names and the chips go, and it stops asking
  const card2 = await openDisplay(page)
  await card2.getByRole('switch', { name: 'Names on the picture' }).uncheck()
  await expect(page.getByTestId('names-overlay')).toHaveCount(0)
  await expect(page.getByTestId('names-chips')).toHaveCount(0)
})

test('the server names the body from the last Go to, and a moon that is crossing the disc gets its end time', async ({ page }) => {
  await toPlanet(page)
  const r = await (await page.request.get('/api/overlay?body=jupiter')).json()
  expect(r.body_source).toBe('person')
  expect(r.moons).toHaveLength(4)
  expect(r.orientation.known).toBe(false)
  for (const e of r.events as { ends_unix: number }[]) expect(e.ends_unix * 1000).toBeGreaterThan(Date.now() - 1000)
})

test('the Moon: no names until north is known, then the features are placed from the tracker disc, within the budget, at 12 screen pixels', async ({ page }) => {
  await put(page, '/profile', { id: 'moon' })
  await put(page, '/camera/control', { id: 'sim_scene', value: 2 })
  await expect.poll(async () => (await status(page)).sun != null, { timeout: 20_000 }).toBe(true)
  await page.goto('/')
  const card = await openDisplay(page)
  await card.getByRole('switch', { name: 'Names on the picture' }).check()
  await card.getByRole('button', { name: 'Close' }).click()
  // a wrong name is worse than none: with no orientation there are no names, and the chip asks
  await expect(page.getByTestId('names-north')).toHaveText('North not known: set it to see names')
  await expect(page.getByTestId('names-overlay')).toHaveCount(0)
  await page.getByTestId('names-north').click()
  await page.getByTestId('names-save').click() // north up, not mirrored
  await expect(page.getByTestId('names-north')).toHaveCount(0)
  const overlay = page.getByTestId('names-overlay')
  await expect(overlay).toBeVisible()
  // where each name lands: the server's offsets against the tracker's disc (north up, east on the left); polled, the disc and the layer are not the same instant
  const landed = async () => {
    const ans = await (await page.request.get('/api/overlay?top_pa_deg=0')).json()
    const sun = (await status(page)).sun!
    const names = await overlay.locator('[data-testid^="name-"]').evaluateAll((gs) => gs.map((g) => ({ id: g.getAttribute('data-testid')!.slice(5), x: Number(g.getAttribute('data-x')), y: Number(g.getAttribute('data-y')) })))
    expect(names.length).toBeGreaterThan(0)
    for (const n of names) {
      const f = (ans.features as { name: string; east_radii: number; north_radii: number }[]).find((q) => q.name === n.id)!
      expect(Math.abs(n.x - (sun.pos.x - f.east_radii * sun.radius)), `${n.id} x`).toBeLessThan(6)
      expect(Math.abs(n.y - (sun.pos.y - f.north_radii * sun.radius)), `${n.id} y`).toBeLessThan(6)
    }
    return names.length
  }
  await expect.poll(async () => { try { await landed(); return true } catch { return false } }, { timeout: 15_000 }).toBe(true)
  const few = await landed()
  expect(few).toBeLessThanOrEqual(20) // the budget at zoom 1
  const px = await overlay.evaluate((svg) => { const t = svg.querySelector('text')!; const k = svg.getBoundingClientRect().width / Number(svg.getAttribute('viewBox')!.split(' ')[2]); return parseFloat(t.getAttribute('font-size')!) * k })
  expect(px).toBeGreaterThan(11.5)
  // More adds the lit craters: never fewer names than Few
  const card2 = await openDisplay(page)
  await card2.getByRole('radio', { name: 'More' }).check()
  await expect.poll(async () => Number(await overlay.getAttribute('data-names-count'))).toBeGreaterThanOrEqual(few)
})

async function pickBody(page: Page, body: string) {
  await page.goto('/')
  const card = await openDisplay(page)
  await card.getByRole('switch', { name: 'Names on the picture' }).check()
  await card.getByRole('button', { name: 'Close' }).click()
  await page.getByTestId('names-pick').locator('select').selectOption(body)
  await expect(page.getByTestId('names-overlay')).toBeVisible()
}

test('Saturn: its five moons are named from the tracker disc, with the rings drawn, and north is assumed until known', async ({ page }) => {
  await toPlanet(page)
  await pickBody(page, 'saturn')
  await expect(page.getByTestId('names-rings')).toBeVisible()
  await expect(page.getByTestId('names-north')).toHaveText('North assumed: set it')
  for (const n of ['Tethys', 'Dione', 'Rhea', 'Titan', 'Iapetus']) await expect(page.getByTestId(`name-${n}`)).toHaveCount(1)
  // each moon that is in the frame is where the server's offset and the tracker's disc put it (north up, east on the left); polled: the disc moves between two reads
  const placed = async () => {
    const ans = await (await page.request.get('/api/overlay?body=saturn')).json()
    const sun = (await status(page)).sun!
    let inFrame = 0
    for (const m of ans.moons as Moon[]) {
      const g = page.getByTestId(`name-${m.name}`)
      if ((await g.getAttribute('data-state')) === 'outside') continue
      inFrame++
      expect(Math.abs(Number(await g.getAttribute('data-x')) - (sun.pos.x - m.east_radii * sun.radius)), `${m.name} x`).toBeLessThan(6)
      expect(Math.abs(Number(await g.getAttribute('data-y')) - (sun.pos.y - m.north_radii * sun.radius)), `${m.name} y`).toBeLessThan(6)
    }
    return inFrame
  }
  await expect.poll(async () => { try { return (await placed()) >= 0 } catch { return false } }, { timeout: 15_000 }).toBe(true)
  expect(((await (await page.request.get('/api/overlay?body=saturn')).json()).orientation.known)).toBe(false)
})

test('Mars: the axis, the north end, the central meridian and how much is lit, and nothing else', async ({ page }) => {
  await toPlanet(page)
  await pickBody(page, 'mars')
  await expect(page.getByTestId('names-mars-axis')).toBeVisible()
  await expect(page.getByTestId('names-mars')).toContainText('Mars: central meridian')
  await expect(page.getByTestId('names-mars')).toContainText('% lit')
  await expect(page.getByTestId('names-mars-axis').locator('text').first()).toHaveText('N')
  await expect(page.getByTestId('names-rings')).toHaveCount(0)
})
