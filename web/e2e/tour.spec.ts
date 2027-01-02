import { expect, Page, test } from '@playwright/test'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { resetSimulators, stopCapture } from './reset'
import { fitInRoom, placeTourPanel } from '../src/tourPlace'

const tour = JSON.parse(readFileSync(path.resolve('src/content/tour.json'), 'utf8'))
const glossary = JSON.parse(readFileSync(path.resolve('src/content/glossary.json'), 'utf8')) as { id: string }[]

const put = (page: Page, path: string, body: unknown) => page.request.put(`/api${path}`, { data: body })
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await put(page, '/ui', { key: 'ui.tour_seen', value: true }); await stopCapture(page) })

const openGuides = async (page: Page) => {
  await page.goto('/')
  await page.getByRole('button', { name: /^Guides/ }).click()
  await expect(page.getByRole('dialog', { name: 'Guides' })).toBeVisible()
}

// steps whose control only exists in some states of the simulators: the tour then leaves its caption in the middle
// Calibrate, Guiding and the guiding settings appear once tracking runs
const BEFORE: Record<string, (page: Page) => Promise<unknown>> = { calibrate: (page) => page.request.post('/api/tracking/start', { data: { mode: 'limb' } }), solve: (page) => page.request.put('/api/profile', { data: { id: 'moon' } }) }
const MAY_BE_MISSING: Record<string, string> = { connect: 'the Connect button is not there once the mount is connected', time: 'the time slider is drawn once the map runs, and this box has no sky data' }

for (const wide of [false, true]) test(`every step of every guide points at a control that is on the screen${wide ? ' (wide fonts)' : ''}`, async ({ page }) => {
  test.setTimeout(240_000)
  if (wide) await page.addInitScript(() => { const st = document.createElement('style'); st.textContent = '* { font-family: Verdana, "DejaVu Sans", sans-serif !important; letter-spacing: .02em !important }'; document.addEventListener('DOMContentLoaded', () => document.head.appendChild(st)) })
  const levels = tour.levels as { id: string; title: string; steps: { id: string; target?: string; title: string }[] }[]
  for (const level of levels) {
    await openGuides(page)
    await page.getByRole('dialog', { name: 'Guides' }).getByRole('button', { name: new RegExp(level.title) }).click()
    for (const [i, step] of level.steps.entries()) {
      if (BEFORE[step.id]) await BEFORE[step.id](page)
      const card = page.locator('.tour-card')
      await expect(card.getByRole('heading', { name: step.title })).toBeVisible()
      if (step.target && !MAY_BE_MISSING[step.id]) {
        await expect(page.locator('.tour-hole'), `${level.id}/${step.id}: ${step.target} is not on the screen`).toBeVisible({ timeout: 5000 })
      }
      // a step that points at a collapsed section opens it
      if (step.target && !MAY_BE_MISSING[step.id]) {
        const isSection = await page.locator(step.target).first().evaluate((el) => el instanceof HTMLDetailsElement).catch(() => false)
        if (isSection) await expect.poll(() => page.locator(step.target!).first().evaluate((el) => (el as HTMLDetailsElement).open), { message: `${level.id}/${step.id}: ${step.target} is a section and should be open`, timeout: 5000 }).toBe(true)
      }
      await page.locator('.tour-btns .primary').click({ timeout: 8000 }).catch((e) => { throw new Error(`${level.id}/${step.id}: ${String(e).split('\n').slice(0, 6).join(' | ')}`) })
      if (i === level.steps.length - 1) await expect(page.locator('.tour')).toHaveCount(0)
    }
  }
})

test('the first run asks what you want to do and does not come back', async ({ page }) => {
  await put(page, '/ui', { key: 'ui.tour_seen', value: false })
  await page.goto('/')
  const welcome = page.getByRole('dialog', { name: 'Welcome to SkyCtl' })
  await expect(welcome).toBeVisible()
  await welcome.getByRole('button', { name: 'Just record a video' }).click()
  await expect(page.locator('.tour-head')).toContainText('Capture a video')
  await page.keyboard.press('Escape')
  await expect(page.locator('.tour')).toHaveCount(0)
  await page.reload()
  await expect(page.getByRole('dialog', { name: 'Welcome to SkyCtl' })).toHaveCount(0)
})

test('on a box whose setup is not done the wizard comes first; after Not now the tour question waits for a later visit, never two pop-ups at once', async ({ page }) => {
  await put(page, '/ui', { key: 'ui.tour_seen', value: false })
  await page.request.post('/api/debug/sim-box-setup', { data: { step: 'name' } })
  try {
    await page.goto('/')
    await expect(page.getByRole('dialog', { name: 'Set up SkyCtl', exact: true })).toBeVisible()
    await expect(page.getByRole('dialog', { name: 'Welcome to SkyCtl', exact: true })).toHaveCount(0)
    await page.getByRole('button', { name: 'Not now' }).click()
    await expect(page.getByRole('dialog', { name: 'Set up SkyCtl', exact: true })).toHaveCount(0)
    // one pop-up on a first visit: the tour is not offered straight after the wizard was put away
    await expect(page.getByRole('dialog', { name: 'Welcome to SkyCtl', exact: true })).toHaveCount(0)
    // a later visit (the phone remembers its Not now): the tour is offered
    await page.reload()
    await expect(page.getByRole('dialog', { name: 'Welcome to SkyCtl', exact: true })).toBeVisible()
  } finally {
    await page.evaluate(() => localStorage.removeItem('sk-setup-dismissed'))
    await page.request.post('/api/debug/sim-box-setup', { data: { step: 'done' } })
    await put(page, '/ui', { key: 'ui.tour_seen', value: true })
  }
})

test('a jargon word opens its meaning and the glossary finds it', async ({ page }) => {
  await openGuides(page)
  await page.getByRole('dialog', { name: 'Guides' }).getByRole('button', { name: /Capture a video/ }).click()
  await page.locator('.tour-btns .primary').click() // the brightness step has exposure, histogram, clipping and gain in it
  await page.getByRole('button', { name: 'What is Clipping?' }).click()
  const bubble = page.getByRole('dialog', { name: 'Clipping' })
  await expect(bubble).toContainText('pure white')
  const card = (await page.locator('.tour-card').boundingBox())!
  await page.mouse.click(card.x + card.width - 6, card.y + 6) // a tap elsewhere closes it (the title may be under the bubble)
  await expect(bubble).toHaveCount(0)
  await page.keyboard.press('Escape')
  await openGuides(page)
  await page.getByRole('dialog', { name: 'Guides' }).getByRole('button', { name: 'Glossary of terms' }).click()
  await page.getByLabel('Find a term').fill('dead band')
  await expect(page.locator('.glossary dt')).toHaveText(['Dead band'])
})

test('the guides open from the ? in the header, and More has no row for them', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('tab', { name: /^More/ }).click()
  await expect(page.getByText('Guides and glossary', { exact: true })).toHaveCount(0)
  await openGuides(page)
  await expect(page.getByRole('dialog', { name: 'Guides' })).toBeVisible()
})

test('every [[term]] in the tour is in the glossary', async () => {
  const ids = new Set(glossary.map((g) => g.id))
  const used = JSON.stringify(tour).match(/\[\[([a-z0-9-]+)/g)!.map((m) => m.slice(2))
  for (const id of used) expect(ids.has(id), `[[${id}]] has no glossary entry`).toBe(true)
})

// ---- the explanation panel floats: it is dragged, closed, and kept away from what it explains ----

type B = { x: number; y: number; width: number; height: number }
const panelBox = async (page: Page) => (await page.locator('.tour-card').boundingBox())!
const startCapture = async (page: Page) => {
  await openGuides(page)
  await page.getByRole('dialog', { name: 'Guides' }).getByRole('button', { name: /Capture a video/ }).click()
  await expect(page.locator('.tour-card')).toBeVisible()
  await expect(page.locator('.tour-hole')).toBeVisible()
}
const intersects = (a: B, b: B) => Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x) > 1 && Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y) > 1
const insideViewport = (page: Page, b: B) => {
  const v = page.viewportSize()!
  expect(b.x).toBeGreaterThanOrEqual(0); expect(b.y).toBeGreaterThanOrEqual(0)
  expect(b.x + b.width).toBeLessThanOrEqual(v.width + 0.5); expect(b.y + b.height).toBeLessThanOrEqual(v.height + 0.5)
}

test.describe('where the panel goes (geometry)', () => {
  const room = { l: 0, t: 0, r: 400, b: 600 }, size = { w: 300, h: 200 }
  const hits = (p: { x: number; y: number }, t: { l: number; t: number; r: number; b: number }) => p.x < t.r && p.x + size.w > t.l && p.y < t.b && p.y + size.h > t.t
  test('a target in the lower half puts the panel above it, one in the upper half below it', () => {
    const low = { l: 100, t: 450, r: 300, b: 520 }, up = { l: 100, t: 50, r: 300, b: 120 }
    const a = placeTourPanel(low, size, room), b = placeTourPanel(up, size, room)
    expect(hits(a, low)).toBe(false); expect(a.y).toBeLessThan(low.t)
    expect(hits(b, up)).toBe(false); expect(b.y).toBeGreaterThan(up.b)
  })
  test('a target the default place would cover moves the panel away from it', () => {
    const t = { l: 20, t: 380, r: 380, b: 590 } // in the bottom strip, where a panel with no target goes
    expect(hits(placeTourPanel(null, size, room), t)).toBe(true)
    expect(hits(placeTourPanel(t, size, room), t)).toBe(false)
  })
  test('a tall target leaves the side with room: beside it when above and below are too small', () => {
    const wide = { l: 150, t: 20, r: 390, b: 590 }
    const p = placeTourPanel(wide, { w: 140, h: 200 }, room)
    expect(p.x + 140).toBeLessThanOrEqual(wide.l)
  })
  test('with no room at all it covers the least of the target and stays inside the room', () => {
    const p = placeTourPanel({ l: 0, t: 0, r: 400, b: 600 }, size, room)
    expect(p.x).toBeGreaterThanOrEqual(room.l); expect(p.y).toBeGreaterThanOrEqual(room.t)
    expect(p.x + size.w).toBeLessThanOrEqual(room.r); expect(p.y + size.h).toBeLessThanOrEqual(room.b)
  })
  test('the panel is never placed outside the room, and a place the user chose is only clamped', () => {
    expect(fitInRoom({ x: -50, y: 900 }, size, room, 10)).toEqual({ x: 10, y: 390 })
    expect(fitInRoom({ x: 50, y: 60 }, size, room, 10)).toEqual({ x: 50, y: 60 })
    expect(placeTourPanel(null, size, room, 10, 'middle')).toEqual({ x: 50, y: 200 })
    expect(placeTourPanel(null, size, room)).toEqual({ x: 50, y: 390 })
  })
})

test('the panel can be dragged by its handle, stays inside the screen, and Next still works after a drag', async ({ page }) => {
  await startCapture(page)
  const handle = page.getByRole('button', { name: 'Move this guide panel' })
  const hb = (await handle.boundingBox())!
  expect(hb.height).toBeGreaterThanOrEqual(44)
  const before = await panelBox(page)
  const v = page.viewportSize()!
  await page.mouse.move(hb.x + hb.width / 2, hb.y + hb.height / 2)
  await page.mouse.down()
  await page.mouse.move(hb.x + hb.width / 2 - 40, hb.y + hb.height / 2 - 120, { steps: 5 })
  await page.mouse.up()
  const moved = await panelBox(page)
  expect(Math.abs(moved.y - before.y) + Math.abs(moved.x - before.x)).toBeGreaterThan(20)
  insideViewport(page, moved)
  // dragged far off the screen: held inside it
  const hb2 = (await handle.boundingBox())!
  await page.mouse.move(hb2.x + hb2.width / 2, hb2.y + hb2.height / 2)
  await page.mouse.down()
  await page.mouse.move(v.width + 300, -300, { steps: 5 })
  await page.mouse.up()
  const edge = await panelBox(page)
  insideViewport(page, edge)
  // the place is kept when the step changes
  const title = await page.locator('.tour-card h2').textContent()
  await page.locator('.tour-btns .primary').click()
  await expect(page.locator('.tour-card h2')).not.toHaveText(title!)
  await expect.poll(async () => { const a = await panelBox(page); return Math.abs(a.x - edge.x) < 2 && Math.abs(a.y - edge.y) < 2 ? 'kept' : `moved: edge ${JSON.stringify(edge)} after ${JSON.stringify(a)}` }, { message: 'the dragged place is kept when the step changes (once the panel has settled)' }).toBe('kept')
  await page.getByRole('button', { name: 'Back' }).click()
  await expect(page.locator('.tour-card h2')).toHaveText(title!)
})

test('the handle moves the panel with the arrow keys and a double click puts it back; Next keeps working', async ({ page }) => {
  await startCapture(page)
  const home = await panelBox(page)
  const handle = page.getByRole('button', { name: 'Move this guide panel' })
  await handle.focus()
  const title = await page.locator('.tour-card h2').textContent()
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('ArrowUp')
  const up = await panelBox(page)
  expect(up.y).toBeLessThan(home.y - 20)
  await expect(page.locator('.tour-card h2')).toHaveText(title!) // the arrow keys on the handle do not change the step
  await page.waitForTimeout(500)
  await handle.click()
  await handle.click()
  const back = await panelBox(page)
  expect(Math.abs(back.y - home.y)).toBeLessThan(2)
  await page.locator('.tour-btns .primary').click()
  await expect(page.locator('.tour-card h2')).not.toHaveText(title!)
})

test('the panel does not cover the control it lights, on every step of the first guide', async ({ page }) => {
  await startCapture(page)
  const n = (tour.levels as { steps: unknown[] }[])[0].steps.length
  let checked = 0
  for (let i = 0; i < n; i++) {
    if (await page.locator('.tour-hole').isVisible()) {
      // the lit box and the panel settle (the dialog of a Settings step draws, the panel is placed again): polled, until they are clear of each other
      await expect.poll(async () => {
        const h = await page.locator('.tour-hole').boundingBox()
        if (!h) return 'no hole'
        const pb = await panelBox(page)
        const v = page.viewportSize()!
        // a lit control that fills the screen (a section of Settings on a phone) leaves no free place for the panel, above, below or beside it: the panel then
        // covers the least it can, and the person may drag it (the test above); the rule is checked wherever a free place exists
        const noFreePlace = h.height + pb.height + 20 > v.height && h.width + pb.width + 20 > v.width
        return noFreePlace || !intersects(pb, h) ? 'clear' : `step ${i}: the panel covers the lit control: panel ${JSON.stringify(pb)}, lit ${JSON.stringify(h)}`
      }, { timeout: 10_000 }).toBe('clear')
      checked++
    }
    if (i < n - 1) await page.locator('.tour-btns .primary').click()
  }
  expect(checked).toBeGreaterThan(0)
})

test('the panel closes with its Close button and the tour ends', async ({ page }) => {
  await startCapture(page)
  await page.getByRole('button', { name: 'Close the guide' }).click()
  await expect(page.locator('.tour')).toHaveCount(0)
})

test('Escape still ends the tour, the panel is a dialog and Next has the focus', async ({ page }) => {
  await startCapture(page)
  await expect(page.getByRole('dialog', { name: /Capture a video/ })).toBeVisible()
  await expect(page.locator('.tour-btns .primary')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(page.locator('.tour')).toHaveCount(0)
})

for (const [w, h] of [[320, 556], [360, 740], [412, 915]]) test(`on a ${w} px wide phone the panel stays clear of the tab bar and the status line, and a finger drags it`, async ({ page }, info) => {
  test.skip(info.project.name !== 'phone', 'phone widths only')
  await page.setViewportSize({ width: w, height: h })
  await startCapture(page)
  const check = async () => {
    const c = await panelBox(page)
    insideViewport(page, c)
    for (const sel of ['.tabs', '.sbar']) {
      const b = await page.locator(sel).first().boundingBox()
      if (b) expect(intersects(c, b), `the panel covers ${sel}`).toBe(false)
    }
    return c
  }
  await check()
  const hb = (await page.getByRole('button', { name: 'Move this guide panel' }).boundingBox())!
  expect(hb.height).toBeGreaterThanOrEqual(44)
  const before = await panelBox(page)
  const cx = hb.x + hb.width / 2, cy = hb.y + hb.height / 2
  const cdp = await page.context().newCDPSession(page)
  const tabs = (await page.locator('.tabs').first().boundingBox())!, sbar = await page.locator('.sbar').first().boundingBox()
  const floor = Math.min(tabs.y, sbar?.y ?? h)
  const slackUp = before.y, slackDown = floor - (before.y + before.height)
  const dir = slackUp > slackDown ? -1 : 1 // a 320 x 556 phone leaves a tall panel little room: drag towards the larger gap
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: cx, y: cy }] })
  for (let s = 1; s <= 6; s++) await cdp.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: cx, y: cy + dir * s * 25 }] })
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  const after = await check()
  if (Math.max(slackUp, slackDown) > 60) expect(Math.abs(after.y - before.y)).toBeGreaterThan(20) // otherwise the panel fills the room and has nowhere to go
  await page.getByRole('button', { name: 'Close the guide' }).click()
  await expect(page.locator('.tour')).toHaveCount(0)
})
