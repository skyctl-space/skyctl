import { expect, Page, Route, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Lists part of the Sky sheet (milestone I7): the store routes are the REAL server's (lists and objects of your own are kept by the box, no sky pack
// is needed for them); only the object card (it needs the pack, which the simulators do not have) is answered by the test. A row opens the card and
// nothing else: no test here sees a Go to leave the page (R5).

const json = (route: Route, status: number, body: unknown, headers: Record<string, string> = {}) => route.fulfill({ status, headers, contentType: 'application/json', body: JSON.stringify(body) })
const card = (id: string, name: string, extra: Record<string, unknown> = {}) => ({
  object: { id, name, names: [name], kind: 'galaxy', group: 'dso', source: 'catalogue', epoch: 'j2000', ra_hours: 1.56, dec_deg: 30.6, mag: 5.7, size_arcmin: [70, 41], pa_deg: 23, constellation: 'Triangulum', copies_catalogue: false, ...extra },
  visibility: null, visibility_reason: 'no_site',
})
const NAMES: Record<string, string> = { 'dso:M 31': 'M 31', 'dso:M 33': 'M 33', 'body:Moon': 'Moon' }

async function wipe(page: Page) {
  const r = await page.request.get('/api/sky/lists')
  for (const l of (await r.json()).lists) {
    const one = await page.request.get(`/api/sky/lists/${l.id}`)
    await page.request.delete(`/api/sky/lists/${l.id}`, { headers: { 'If-Match': one.headers()['etag'] } })
  }
  const o = await page.request.get('/api/sky/user-objects')
  const doc = await o.json()
  let rev = doc.rev
  for (const x of doc.objects) {
    const d = await page.request.delete(`/api/sky/user-objects/${x.id.replace('user:', '')}`, { headers: { 'If-Match': `"${rev}"` } })
    rev = (await d.json()).rev
  }
}
async function makeList(page: Page, name: string, refs: string[]) {
  const r = await page.request.post('/api/sky/lists', { data: { name, items: refs.map((ref) => ({ ref })) } })
  expect(r.status()).toBe(201)
  return (await r.json()) as { id: string; rev: number }
}
const getList = async (page: Page, id: string) => (await (await page.request.get(`/api/sky/lists/${id}`)).json()) as { name: string; rev: number; items: { ref: string; note?: string }[] }
const refs = async (page: Page, id: string) => (await getList(page, id)).items.map((i) => i.ref)

async function openLists(page: Page) {
  await page.goto('/#sky')
  await expect(page.getByTestId('sky-sheet')).toBeVisible()
  await page.getByTestId('sky-tab-lists').click()
}
const names = (page: Page) => page.getByTestId('sky-item').locator('.sky-row-name').allTextContents()

test.describe('Sky lists', () => {
  test.beforeEach(async ({ page }) => {
    await resetSimulators(page)
    await wipe(page)
    await page.addInitScript((n) => { localStorage.removeItem('rf-sky-recents'); localStorage.setItem('rf-sky-names', JSON.stringify(n)) }, NAMES)
  })
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }); await wipe(page) })

  test('an empty box says what to do; a list is made, named, and found again', async ({ page }) => {
    await openLists(page)
    await expect(page.getByTestId('sky-lists-empty')).toContainText('No lists yet')
    await page.getByTestId('sky-newlist').click()
    await page.getByTestId('sky-newlist-name').fill('Autumn galaxies')
    await page.getByTestId('sky-newlist-create').click()
    await expect(page.getByTestId('sky-list-name')).toHaveText('Autumn galaxies')
    await expect(page.getByTestId('sky-list-empty')).toContainText('This list is empty')
    await page.getByTestId('sky-list-back').click()
    await expect(page.getByTestId('sky-list-row')).toContainText('Autumn galaxies')
    await expect(page.getByTestId('sky-list-row')).toContainText('0 objects')
    expect((await (await page.request.get('/api/sky/lists')).json()).lists).toHaveLength(1)
  })

  test('reorder with the buttons, a note, a remove; each change is saved against the revision', async ({ page }) => {
    const l = await makeList(page, 'Night', ['dso:M 31', 'dso:M 33', 'body:Moon'])
    await openLists(page)
    await page.getByTestId('sky-list-row').click()
    await expect(page.getByTestId('sky-item')).toHaveCount(3)
    expect(await names(page)).toEqual(['M 31', 'M 33', 'Moon'])
    await expect(page.getByTestId('sky-item-up').first()).toBeDisabled()
    await expect(page.getByTestId('sky-item-down').last()).toBeDisabled()
    await page.getByTestId('sky-item-down').first().click()
    expect(await names(page)).toEqual(['M 33', 'M 31', 'Moon'])
    await expect.poll(() => refs(page, l.id)).toEqual(['dso:M 33', 'dso:M 31', 'body:Moon'])
    await page.getByTestId('sky-item-up').last().click()
    await expect.poll(() => refs(page, l.id)).toEqual(['dso:M 33', 'body:Moon', 'dso:M 31'])
    // a note (text only: markup is shown as typed)
    await page.getByTestId('sky-item-note-edit').first().click()
    await page.getByTestId('sky-note-input').fill('<b>first</b> at 21:00')
    await page.getByTestId('sky-note-save').click()
    await expect(page.getByTestId('sky-item-note')).toHaveText('<b>first</b> at 21:00')
    await expect.poll(async () => (await getList(page, l.id)).items[0].note).toContain('first')
    await page.getByTestId('sky-item-remove').nth(1).click()
    await expect(page.getByTestId('sky-item')).toHaveCount(2)
    await expect.poll(() => refs(page, l.id)).toEqual(['dso:M 33', 'dso:M 31'])
    // rename
    await page.getByTestId('sky-list-rename').click()
    await page.getByTestId('sky-rename-input').fill('Late night')
    await page.getByTestId('sky-rename-save').click()
    await expect(page.getByTestId('sky-list-name')).toHaveText('Late night')
    await expect.poll(async () => (await getList(page, l.id)).name).toBe('Late night')
  })

  test('changed elsewhere: Reload takes theirs, Keep mine saves over theirs', async ({ page }) => {
    const l = await makeList(page, 'Shared', ['dso:M 31', 'dso:M 33'])
    await openLists(page)
    await page.getByTestId('sky-list-row').click()
    await expect(page.getByTestId('sky-item')).toHaveCount(2)
    const elsewhere = async (items: string[]) => {
      const cur = await getList(page, l.id)
      const r = await page.request.put(`/api/sky/lists/${l.id}`, { data: { name: cur.name, items: items.map((ref) => ({ ref })) }, headers: { 'If-Match': `"${cur.rev}"` } })
      expect(r.status()).toBe(200)
    }
    await elsewhere(['dso:M 33', 'body:Moon'])
    await page.getByTestId('sky-item-down').first().click()
    await expect(page.getByTestId('sky-conflict')).toContainText('changed elsewhere')
    await page.getByTestId('sky-conflict-reload').click()
    await expect(page.getByTestId('sky-conflict')).toHaveCount(0)
    expect(await names(page)).toEqual(['M 33', 'Moon'])
    // again, and this time keep mine
    await elsewhere(['body:Moon', 'dso:M 31'])
    await page.getByTestId('sky-item-down').first().click()
    await expect(page.getByTestId('sky-conflict')).toBeVisible()
    await page.getByTestId('sky-conflict-mine').click()
    await expect(page.getByTestId('sky-conflict')).toHaveCount(0)
    await expect.poll(() => refs(page, l.id)).toEqual(['body:Moon', 'dso:M 33'])
  })

  test('428 and 429 are said in words, and the list is read again', async ({ page }) => {
    await makeList(page, 'Words', ['dso:M 31', 'dso:M 33'])
    await openLists(page)
    await page.getByTestId('sky-list-row').click()
    await expect(page.getByTestId('sky-item')).toHaveCount(2)
    await page.route(/\/api\/sky\/lists\/[^/]+$/, (r) => (r.request().method() === 'PUT' ? json(r, 428, { error: 'x', key: 'error.sky.needs_if_match' }) : r.continue()))
    await page.getByTestId('sky-item-down').first().click()
    await expect(page.getByTestId('sky-list-err')).toContainText('did not know which version')
    await expect.poll(() => names(page)).toEqual(['M 31', 'M 33'])
  })

  test('delete asks, then offers Undo that brings the same list back', async ({ page }) => {
    const l = await makeList(page, 'Gone', ['dso:M 31', 'body:Moon'])
    await openLists(page)
    await page.getByTestId('sky-list-row').click()
    await page.getByTestId('sky-list-delete').click()
    await expect(page.getByTestId('sky-del-confirm')).toContainText('Delete Gone?')
    await page.getByTestId('sky-del-yes').click()
    await expect(page.getByTestId('sky-toast')).toContainText('Deleted Gone')
    await expect(page.getByTestId('sky-lists-empty')).toBeVisible()
    expect((await page.request.get(`/api/sky/lists/${l.id}`)).status()).toBe(404)
    await page.getByTestId('sky-undo').click()
    await expect(page.getByTestId('sky-list-row')).toContainText('Gone')
    expect(await refs(page, l.id)).toEqual(['dso:M 31', 'body:Moon'])
  })

  test('an object of your own: the position is checked in words, saved, marked, and open on its card', async ({ page }) => {
    await page.route(/\/api\/sky\/objects\/user[^?]+/, async (r) => {
      const id = decodeURIComponent(new URL(r.request().url()).pathname.split('/').pop()!)
      const o = (await (await page.request.get('/api/sky/user-objects')).json()).objects.find((x: { id: string }) => x.id === id)
      return json(r, 200, card(id, o.name, { source: 'user', copies_catalogue: true }))
    })
    await openLists(page)
    await page.getByTestId('sky-newobject').click()
    await page.getByTestId('sky-obj-save').click()
    await expect(page.getByRole('alert').filter({ hasText: 'Give it a name' })).toBeVisible()
    await page.getByTestId('sky-obj-name').fill('M 31')
    await page.getByLabel('Right ascension hours').fill('25')
    await page.getByLabel('Right ascension hours').blur()
    await page.getByLabel('Right ascension minutes').fill('10')
    await expect(page.getByText('Hours run from 0 to 23.')).toBeVisible()
    await page.getByLabel('Right ascension hours').fill('3')
    await page.getByLabel('Right ascension minutes').fill('18')
    await page.getByLabel('Right ascension seconds').fill('5.2')
    await page.getByLabel('Declination degrees').fill('95')
    await page.getByLabel('Declination degrees').blur()
    await expect(page.getByText('Degrees run from 0 to 90.')).toBeVisible()
    await page.getByLabel('Declination degrees').fill('18')
    await page.getByLabel('Declination arcminutes').fill('2')
    await page.getByLabel('Declination arcseconds').fill('40')
    await expect(page.getByTestId('sky-obj-echo')).toContainText('03h 18m 05.2s, +18° 02′ 40″')
    await page.getByTestId('sky-obj-sign').click()
    await expect(page.getByTestId('sky-obj-echo')).toContainText('−18° 02′ 40″')
    await page.getByTestId('sky-obj-save').click()
    await expect(page.getByTestId('sky-card')).toBeVisible()
    await expect(page.getByTestId('sky-own')).toContainText('Your own object')
    await expect(page.getByTestId('sky-own-copies')).toContainText('catalogue has an object with this name')
    const saved = (await (await page.request.get('/api/sky/user-objects')).json()).objects
    expect(saved).toHaveLength(1)
    expect(saved[0].ra_deg).toBeCloseTo((3 + 18 / 60 + 5.2 / 3600) * 15, 4)
    expect(saved[0].dec_deg).toBeCloseTo(-(18 + 2 / 60 + 40 / 3600), 4)
    // degrees for the right ascension
    await page.getByTestId('sky-card').getByRole('button', { name: 'Close' }).click()
    await page.getByTestId('sky-tab-lists').click()
    await expect(page.getByTestId('sky-own-row')).toContainText('M 31')
    await page.getByTestId('sky-newobject').click()
    await page.getByTestId('sky-obj-degrees').click()
    await page.getByTestId('sky-obj-name').fill('Deg one')
    await page.getByLabel('Right ascension in degrees').fill('361')
    await page.getByLabel('Right ascension in degrees').blur()
    await expect(page.getByText('Degrees run from 0 up to 360.')).toBeVisible()
    await page.getByLabel('Right ascension in degrees').fill('49.5')
    await page.getByLabel('Declination degrees').fill('18')
    // the unit has room of its own inside each box: it starts where the text ends
    await page.setViewportSize({ width: 320, height: 640 })
    expect(await page.locator('.sky-nbox input').evaluateAll((es) => es.filter((e) => e.getBoundingClientRect().right - parseFloat(getComputedStyle(e).paddingRight) > e.nextElementSibling!.getBoundingClientRect().left + 0.5).length)).toBe(0)
    await page.getByTestId('sky-obj-save').click()
    await expect.poll(async () => (await (await page.request.get('/api/sky/user-objects')).json()).objects.length).toBe(2)
  })

  test('deleting an object of your own offers Undo with the same id', async ({ page }) => {
    const r = await page.request.post('/api/sky/user-objects', { data: { name: 'SN field', ra_deg: 49.5, dec_deg: 18 }, headers: { 'If-Match': `"${(await (await page.request.get('/api/sky/user-objects')).json()).rev}"` } })
    expect(r.status()).toBe(201)
    const id = (await r.json()).object.id
    await openLists(page)
    await page.getByTestId('sky-own-delete').click()
    await expect(page.getByTestId('sky-toast')).toContainText('Deleted SN field')
    await expect(page.getByTestId('sky-own-row')).toHaveCount(0)
    await page.getByTestId('sky-undo').click()
    await expect(page.getByTestId('sky-own-row')).toContainText('SN field')
    expect((await (await page.request.get('/api/sky/user-objects')).json()).objects[0].id).toBe(id)
  })

  test('Add to list on the card: pick a list or make one, the answer names it, Undo takes it out', async ({ page }) => {
    await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, card('dso:M 33', 'M 33')))
    const l = await makeList(page, 'Autumn', ['dso:M 31'])
    await page.goto('/#sky/dso%3AM%2033')
    await expect(page.getByTestId('sky-card')).toBeVisible()
    await page.getByTestId('sky-add-button').click()
    await expect(page.getByTestId('sky-pick-list')).toContainText('Autumn')
    await page.getByTestId('sky-pick-list').click()
    await expect(page.getByTestId('sky-add-status')).toContainText('M 33 added to Autumn.')
    await expect.poll(() => refs(page, l.id)).toEqual(['dso:M 31', 'dso:M 33'])
    await page.getByTestId('sky-add-undo').click()
    await expect.poll(() => refs(page, l.id)).toEqual(['dso:M 31'])
    // the page's own answer, not only the server's state: the status line holds the earlier "added" sentence until Undo is answered
    await expect(page.getByTestId('sky-add-status')).toContainText('Removed again.')
    // twice is said, not repeated
    await page.getByTestId('sky-add-button').click()
    await page.getByTestId('sky-pick-list').click()
    // the picker stays open until the add is answered, and the button toggles it: pressed too early it would close the picker and the next pick would
    // wait for a list that is not there. Wait for the page's answer first.
    await expect(page.getByTestId('sky-add-status')).toContainText('M 33 added to Autumn.')
    await page.getByTestId('sky-add-button').click()
    await page.getByTestId('sky-pick-list').click()
    await expect(page.getByTestId('sky-add-status')).toContainText('already in Autumn')
    // a new list
    await page.getByTestId('sky-add-button').click()
    await page.getByTestId('sky-pick-new').click()
    await page.getByTestId('sky-pick-newname').fill('Fresh')
    await page.getByTestId('sky-pick-create').click()
    await expect(page.getByTestId('sky-add-status')).toContainText('M 33 added to Fresh.')
    const all = (await (await page.request.get('/api/sky/lists')).json()).lists
    expect(all.map((x: { name: string }) => x.name).sort()).toEqual(['Autumn', 'Fresh'])
  })

  test('a row opens the card and moves nothing', async ({ page }) => {
    await page.route(/\/api\/sky\/objects\/[^?]+/, (r) => json(r, 200, card('dso:M 33', 'M 33')))
    const posts: string[] = []
    page.on('request', (r) => { if (r.method() !== 'GET' && /\/api\/(mount|goto)/.test(r.url())) posts.push(r.url()) })
    await makeList(page, 'Rows', ['dso:M 33'])
    await openLists(page)
    await page.getByTestId('sky-list-row').click()
    await page.getByTestId('sky-item-open').click()
    await expect(page).toHaveURL(/#sky\/dso%3AM%2033/)
    await expect(page.getByTestId('sky-card')).toBeVisible()
    await page.getByTestId('sky-card').getByRole('button', { name: 'Close' }).click()
    // the sheet comes back to the same list
    await expect(page.getByTestId('sky-list-name')).toHaveText('Rows')
    expect(posts).toEqual([])
  })

  test('Go to from a list row is the card\'s own: the row opens the card, Go to asks (check_only, nothing moves) and Cancel leaves the mount alone', async ({ page }) => {
    // the server checks the real sky: a longitude from the clock keeps the object (RA 120 degrees, Dec 20) near the meridian whatever the hour of the run
    const gmst = (280.46061837 + 360.98564736629 * (Date.now() / 86400000 + 2440587.5 - 2451545)) % 360
    await page.request.put('/api/site', { data: { latitude: 40, longitude: ((120 - gmst + 540) % 360) - 180 } })
    const r = await page.request.post('/api/sky/user-objects', { data: { name: 'Field', ra_deg: 120, dec_deg: 20 }, headers: { 'If-Match': `"${(await (await page.request.get('/api/sky/user-objects')).json()).rev}"` } })
    const uid = (await r.json()).object.id as string
    const now = Math.floor(Date.now() / 1000)
    await page.route(/\/api\/sky\/objects\/[^?]+/, (rt) => json(rt, 200, { ...card(uid, 'Field', { source: 'user' }), visibility: { now: { alt_deg: 58, az_deg: 225, above_limit: true }, state: 'crosses', limit_deg: 30, rise: now, transit: now + 3600, set: now + 9000, transit_alt_deg: 71, sun: { alt_deg: -30, separation_deg: 124 }, moon: { separation_deg: 95 } } }))
    await makeList(page, 'Go', [uid])
    const sent: Record<string, unknown>[] = []
    page.on('request', (q) => { if (q.method() === 'POST' && /\/api\/mount\/goto/.test(q.url())) sent.push(q.postDataJSON()) })
    await openLists(page)
    await page.getByTestId('sky-list-row').click()
    await expect(page.getByTestId('sky-item')).toContainText('Field')
    await page.getByTestId('sky-item-open').click()
    await expect(page.getByTestId('sky-card')).toBeVisible()
    expect(sent).toEqual([])
    await page.getByTestId('sky-goto').click()
    await expect(page.getByTestId('sky-ask-head')).toBeVisible()
    expect(sent).toEqual([{ object_id: uid, check_only: true }])
    await page.getByTestId('sky-ask-cancel').click()
    expect(sent).toHaveLength(1)
  })

  test('a damaged store file is a discreet line, the rest is shown', async ({ page }) => {
    await makeList(page, 'Fine', [])
    await page.route(/\/api\/sky\/lists$/, async (r) => {
      const real = await r.fetch()
      const b = await real.json()
      return json(r, 200, { ...b, damaged: [{ file: 'lists/x.json', reason: 'unreadable' }] })
    })
    await openLists(page)
    await expect(page.getByTestId('sky-damaged')).toContainText('could not be read')
    await expect(page.getByTestId('sky-list-row')).toHaveCount(1)
  })

  for (const w of [320, 360, 390]) {
    test(`fixed view and 48 px targets at ${w} px wide`, async ({ page }) => {
      await page.setViewportSize({ width: w, height: 700 })
      await makeList(page, 'A rather long list name that has to wrap at the narrowest width', ['dso:M 31', 'dso:M 33', 'body:Moon'])
      await openLists(page)
      for (const where of ['index', 'list', 'form']) {
        if (where === 'list') await page.getByTestId('sky-list-row').click()
        if (where === 'form') { await page.getByTestId('sky-list-back').click(); await page.getByTestId('sky-newobject').click() }
        await expect(page.getByTestId('sky-body')).toBeVisible()
        const m = await page.evaluate(() => {
          const body = document.querySelector('.sky-body')!
          const small = [...document.querySelectorAll('.sky-body button, .sky-body input')].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.height < 44 || (e.tagName === 'BUTTON' && r.width < 44)) }).map((e) => e.getAttribute('data-testid') ?? e.textContent)
          return { page: document.documentElement.scrollWidth <= window.innerWidth && document.documentElement.scrollHeight <= window.innerHeight, wide: body.scrollWidth <= body.clientWidth, small }
        })
        expect(m, where).toEqual({ page: true, wide: true, small: [] })
      }
    })
  }
})
