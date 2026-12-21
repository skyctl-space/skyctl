import { expect, Page } from '@playwright/test'

// The box's plans and the target of the deep-sky screen (U1, docs/project/deep-sky/plan-workspace.md): the helpers the browser specs share.
// The simulators have no sky pack, so an object here is one of the person's own (`user:`), which the server resolves like a catalogue one.

/** Every plan of the box removed, and none active: the starting state of a test. */
export async function clearPlans(page: Page) {
  const list = await (await page.request.get('/api/plans')).json()
  for (const p of list.plans ?? []) {
    const cur = await page.request.get(`/api/plans/${p.id}`)
    const rev = (await cur.json()).rev
    await page.request.delete(`/api/plans/${p.id}`, { headers: { 'If-Match': `"${rev}"` } })
  }
  await page.request.put('/api/plans/active', { data: { id: null } })
  await expect.poll(async () => ((await (await page.request.get('/api/plans')).json()).plans ?? []).length).toBe(0)
}

/** An object of the person's own, named `name`, at the given place; returns its id. */
export async function makeObject(page: Page, name: string, raDeg = 10.7, decDeg = 41.3): Promise<string> {
  const rev = (await (await page.request.get('/api/sky/user-objects')).json()).rev
  const r = await page.request.post('/api/sky/user-objects', { data: { name, ra_deg: raDeg, dec_deg: decDeg, epoch: 'j2000', kind: 'galaxy' }, headers: { 'If-Match': `"${rev}"` } })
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
  const vis = { site: { lat_deg: 40, lon_deg: -105 }, t: NOW, limit_deg: 30, now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', rise: NOW + 3600, transit: NOW + 7200, set: NOW + 20000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } }
  const obj = { id, name, names: [name], kind: 'galaxy', group: 'dso', source: 'user', epoch: 'j2000', ra_hours: 0.7, dec_deg: 41.3 }
  await page.route(new RegExp(`/api/sky/objects/${encodeURIComponent(id).replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`), (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ object: obj, visibility: vis }) }))
}
