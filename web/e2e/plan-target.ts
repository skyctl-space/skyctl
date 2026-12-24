import { expect, Page } from '@playwright/test'

// The box's plans and the target of the deep-sky screen (U1, docs/project/deep-sky/plan-workspace.md): the helpers the browser specs share.
// The simulators have no sky pack, so an object here is one of the person's own (`user:`), which the server resolves like a catalogue one.

/** The box keeps 10 plan and object writes a second: a setup that writes fast asks again after a second, as the page does. */
export async function again<T extends { status(): number }>(f: () => Promise<T>): Promise<T> {
  let r = await f()
  for (let i = 0; i < 3 && r.status() === 429; i++) { await new Promise((ok) => setTimeout(ok, 1100)); r = await f() }
  return r
}

/**
 * The longitude where `raDeg` is on the meridian now. A test that needs its object above the horizon sets the site here: at a fixed longitude
 * the object is down for hours of every day, and the test fails only then.
 */
export function longitudeUnder(raDeg: number): number {
  const gmst = 280.46061837 + 360.98564736629 * (Date.now() / 86_400_000 - 10957.5)
  return (((raDeg - gmst + 180) % 360) + 360) % 360 - 180
}

/** Every plan of the box removed, and none active: the starting state of a test. */
export async function clearPlans(page: Page) {
  const list = await (await page.request.get('/api/plans')).json()
  if (!(list.plans ?? []).length && !list.active) return // no write: the box keeps only 10 a second, and the test's own setup needs them
  const remove = async () => {
    for (const p of (await (await page.request.get('/api/plans')).json()).plans ?? []) {
      const cur = await page.request.get(`/api/plans/${p.id}`)
      if (!cur.ok()) continue
      const rev = (await cur.json()).rev
      await again(() => page.request.delete(`/api/plans/${p.id}`, { headers: { 'If-Match': `"${rev}"` } }))
    }
    await page.request.put('/api/plans/active', { data: { id: null } })
  }
  // a run that was just stopped holds its plan a moment longer and the delete is refused: ask again until the plan is gone
  await expect.poll(async () => { await remove(); return ((await (await page.request.get('/api/plans')).json()).plans ?? []).length }, { timeout: 20_000, intervals: [200, 500, 1100] }).toBe(0)
}

/** An object of the person's own, named `name`, at the given place; returns its id. */
export async function makeObject(page: Page, name: string, raDeg = 10.7, decDeg = 41.3): Promise<string> {
  const rev = (await (await page.request.get('/api/sky/user-objects')).json()).rev
  const r = await again(() => page.request.post('/api/sky/user-objects', { data: { name, ra_deg: raDeg, dec_deg: decDeg, epoch: 'j2000', kind: 'galaxy' }, headers: { 'If-Match': `"${rev}"` } }))
  expect(r.status()).toBe(201)
  return (await r.json()).object.id
}

/** The active plan, as the box has it. */
export async function activePlan(page: Page) {
  const list = await (await page.request.get('/api/plans')).json()
  if (!list.active) return null
  return (await page.request.get(`/api/plans/${list.active}`)).json()
}

/** A plan whose only target is `name` (made with the routes, as the page's own *Use as target* would), active. */
export async function planWithTarget(page: Page, name: string): Promise<string> {
  const id = await makeObject(page, name)
  const made = await page.request.post('/api/plans', { data: { name: 'Plan 1', form: { targets: [{ object: { id } }] } } })
  expect(made.status()).toBe(201)
  await page.request.put('/api/plans/active', { data: { id: (await made.json()).id } })
  return id
}

/** Opens the Sky sheet's card on an object, answered by the test (no sky pack on the simulators). */
export async function cardFor(page: Page, id: string, name: string) {
  const NOW = Math.floor(Date.now() / 1000)
  const curve = Array.from({ length: 25 }, (_, i) => [NOW - 6 * 3600 + i * 1800, Math.round(60 * Math.sin((i / 24) * Math.PI) * 10) / 10])
  const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, curve, dark_windows: [{ start: NOW - 4 * 3600, end: NOW + 4 * 3600 }], now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
  const obj = { id, name, names: [name], kind: 'galaxy', group: 'dso', source: 'user', epoch: 'j2000', ra_hours: 0.7, dec_deg: 41.3 }
  await page.route(new RegExp(`/api/sky/objects/${encodeURIComponent(id).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`), (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ object: obj, visibility: vis }) }))
}

/** A plan of `names` (each an object of the person's own), active; returns the plan's id and the objects' ids. */
export async function planWithTargets(page: Page, names: string[], planName = 'Orion night'): Promise<{ plan: string; ids: string[] }> {
  const ids: string[] = []
  for (const [i, n] of names.entries()) ids.push(await makeObject(page, n, 10 + i * 20, 41 - i * 10))
  const made = await again(() => page.request.post('/api/plans', { data: { name: planName, form: { targets: ids.map((id) => ({ object: { id } })) } } }))
  expect(made.status()).toBe(201)
  const plan = (await made.json()).id as string
  await again(() => page.request.put('/api/plans/active', { data: { id: plan } }))
  return { plan, ids }
}
