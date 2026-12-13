import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture, tool } from './reset'

// The rotator (ZWO CAA; here the simulated one, 90 degrees a second): the rail button exists only while one is connected, the connection is on the
// Camera tab, the dial is a floating card, and nothing about it moves the picture (ADR 0022, ADR 0045).
const post = (page: Page, path: string, body: unknown = {}) => page.request.post(`/api${path}`, { data: body })
const status = async (page: Page) => (await page.request.get('/api/status')).json()
const railButton = (page: Page) => page.getByTestId('rotator-open')
// the simulated rotator starts at 0 every time it is opened, but its offset, direction and name are kept (per serial number): start from nothing
const openSim = async (page: Page) => {
  expect((await post(page, '/rotator/open', { driver: 'simulator', id: '0' })).ok()).toBe(true)
  await page.request.put('/api/rotator/settings', { data: { reverse: false, label: '' } })
  expect((await post(page, '/rotator/sync', { sky: 0 })).ok()).toBe(true)
}
const liveBox = async (page: Page) => (await page.locator('.live').boundingBox())!
// the page settles for a moment after it loads (the first frame, the set-up strip): measure when two reads 300 ms apart agree
const settledLiveBox = async (page: Page) => {
  let last = await liveBox(page)
  for (let i = 0; i < 20; i++) {
    await page.waitForTimeout(300)
    const now = await liveBox(page)
    if (now.width === last.width && now.height === last.height) return now
    last = now
  }
  return last
}

test.beforeEach(async ({ page }) => { await resetSimulators(page); await post(page, '/rotator/close') })
test.afterEach(async ({ page }) => { await stopCapture(page); await post(page, '/rotator/close') })

test('the rail has no Rotator button until one is connected, the Camera tab connects it, and the picture keeps its size', async ({ page }) => {
  await page.goto('/')
  await expect(page.locator('.rail')).toBeVisible()
  await expect(railButton(page)).toHaveCount(0) // absent, not greyed
  await expect(page.getByRole('button', { name: 'Rotator', exact: true })).toHaveCount(0)
  await page.getByRole('tab', { name: /^Camera/ }).click() // the tab the picture is measured on (which tab opens first depends on the set-up state earlier tests left)
  await expect(page.getByRole('img', { name: 'live view' })).toBeVisible() // measured once the picture is there
  const before = await settledLiveBox(page)
  const rail = (await page.locator('.rail').boundingBox())!

  await page.getByRole('tab', { name: /^Camera/ }).click()
  await page.locator('.disc', { hasText: 'Rotator' }).locator('summary').click()
  await expect(page.getByLabel('Rotator', { exact: true })).toBeVisible()
  await expect(page.getByRole('option', { name: /Simulated rotator/ })).toHaveCount(1)
  await page.getByRole('button', { name: 'Connect rotator' }).click()
  await expect(page.getByLabel('Name')).toBeVisible()

  // the rail button appears; the rail and the picture did not change size
  await expect(await tool(page, railButton(page))).toBeVisible()
  const after = await settledLiveBox(page)
  expect([after.width, after.height]).toEqual([before.width, before.height])
  expect((await page.locator('.rail').boundingBox())!.width).toBe(rail.width)
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)

  // disconnecting takes the button away again
  await page.getByRole('button', { name: 'Disconnect', exact: true }).click()
  await expect(railButton(page)).toHaveCount(0)
  expect((await settledLiveBox(page)).width).toBe(before.width)
})

test('the dial card turns the rotator by steps and to an angle, halts it, reverses it and sets the sky angle', async ({ page }) => {
  await openSim(page)
  await page.goto('/')
  await (await tool(page, railButton(page))).click()
  const card = page.getByRole('dialog', { name: 'Rotator' })
  await expect(card).toBeVisible()
  const angle = card.getByTestId('rotator-angle')
  await expect(angle).toContainText('0.0° sky angle')
  // the steps below zero are greyed: it has an end stop and cannot go through it
  await expect(card.getByRole('button', { name: 'Turn by -10 degrees' })).toBeDisabled()
  await card.getByRole('button', { name: 'Turn by 10 degrees' }).click()
  await expect(angle).toContainText('10.0° sky angle')
  await card.getByRole('button', { name: 'Turn by 90 degrees' }).click()
  await expect(angle).toContainText('100.0° sky angle')
  await expect(card.getByRole('button', { name: 'Turn by -1 degrees' })).toBeEnabled()
  // Go to angle
  await card.getByLabel('Angle (degrees)').fill('250')
  await card.getByRole('button', { name: 'Go to angle' }).click()
  await expect(card.getByRole('button', { name: 'Halt', exact: true })).toBeEnabled() // it is turning (1.7 s)
  await card.getByRole('button', { name: 'Halt', exact: true }).click()
  await expect.poll(async () => (await status(page)).rotator?.moving).toBe(false)
  const stopped = (await status(page)).rotator.angle_deg
  expect(stopped).toBeGreaterThan(100)
  expect(stopped).toBeLessThan(250)
  // the direction is a switch that is saved in the rotator
  await card.getByRole('switch', { name: /Reverse direction/ }).click()
  await expect.poll(async () => (await status(page)).rotator?.reverse).toBe(true)
  // sky angle: say the picture is at 30 degrees now; the dial and the status follow, and nothing moved
  await card.getByText('Set sky angle…').click()
  await card.getByLabel('Sky angle now (degrees)').fill('30')
  await card.getByRole('button', { name: 'Set sky angle' }).click()
  await expect.poll(async () => (await status(page)).rotator?.sky_pa_deg).toBeCloseTo(30, 1)
  expect((await status(page)).rotator.angle_deg).toBeCloseTo(stopped, 1)
  await expect(angle).toContainText('30.0° sky angle')
  // an angle outside what it can reach is refused with the reason
  const r = await post(page, '/rotator/move', { to: 400 })
  expect(r.status()).toBe(400)
  expect(await r.text()).toContain('outside the range')
  // closing the card keeps the rotator; the button toggles it
  await card.getByRole('button', { name: 'Close' }).click()
  await expect(card).toHaveCount(0)
  await expect(await tool(page, railButton(page))).toBeVisible()
  // losing the rotator takes the button and the card away
  await (await tool(page, railButton(page))).click()
  await expect(card).toBeVisible()
  await post(page, '/rotator/close')
  await expect(card).toHaveCount(0)
  await expect(railButton(page)).toHaveCount(0)
})

test('the rotator does not turn during a recording and says why, but Halt stays', async ({ page }) => {
  await openSim(page)
  await page.goto('/')
  expect((await post(page, '/capture/sequence', { frames: 400, format: 'ser' })).ok()).toBe(true)
  await expect.poll(async () => (await status(page)).capture.state).not.toBe('idle')
  await (await tool(page, railButton(page))).click()
  const card = page.getByRole('dialog', { name: 'Rotator' })
  await expect(card.getByRole('button', { name: 'Turn by 10 degrees' })).toBeDisabled()
  await expect(card.getByText('The rotator does not turn while a recording runs')).toBeVisible()
  await expect(card.getByRole('button', { name: 'Go to angle' })).toBeDisabled()
  const r = await post(page, '/rotator/move', { by: 10 })
  expect(r.status()).toBe(400)
  expect(await r.text()).toContain('rotator does not turn while a recording runs')
  expect((await post(page, '/rotator/halt')).ok()).toBe(true)
  await stopCapture(page)
  await expect(card.getByRole('button', { name: 'Turn by 10 degrees' })).toBeEnabled()
})

// The narrow phone fixes (#326, #334, #348): the card fits the screen and the room between the header and the tab bar; its content scrolls inside it.
for (const [w, h] of [[320, 556], [360, 640], [412, 780]] as const) {
  test.describe(`${w} x ${h} portrait phone`, () => {
    test.use({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true })
    test.beforeEach(async ({}, info) => { test.skip(info.project.name !== 'phone', 'the phone layout only') })

    test('the rotator card fits the screen, its handle is at its left edge, and its controls are reachable', async ({ page }) => {
      await openSim(page)
      await page.goto('/')
      await expect(await tool(page, railButton(page))).toBeVisible()
      const rail = (await page.locator('.rail').boundingBox())!
      if (w <= 360) expect(rail.width).toBeLessThanOrEqual(56)
      await (await tool(page, railButton(page))).click()
      const card = page.getByRole('dialog', { name: 'Rotator' })
      await expect(card).toBeVisible()
      const c = (await card.boundingBox())!
      const top = (await page.locator('.top').boundingBox())!
      const tabs = (await page.locator('.tabs').boundingBox())!
      expect(c.x).toBeGreaterThanOrEqual(0)
      expect(c.x + c.width).toBeLessThanOrEqual(w)
      expect(c.y).toBeGreaterThanOrEqual(top.y + top.height - 1)
      expect(c.y + c.height).toBeLessThanOrEqual(tabs.y + 1) // never over the tab bar
      const strip = (await card.locator('.card-strip').boundingBox())!
      expect(Math.abs(strip.x - c.x)).toBeLessThan(2) // the title and Close are at the card's left edge
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
      // the controls that matter are all reachable on the card: the title, a step button and Go to angle (the card scrolls inside if it is tall)
      await expect(card.getByRole('button', { name: 'Turn by 10 degrees' })).toBeVisible()
      await card.getByRole('button', { name: 'Go to angle' }).scrollIntoViewIfNeeded()
      await expect(card.getByRole('button', { name: 'Go to angle' })).toBeVisible()
      // the steps are touch sized
      const step = (await card.getByRole('button', { name: 'Turn by 10 degrees' }).boundingBox())!
      expect(step.height).toBeGreaterThanOrEqual(43)
      await card.getByRole('button', { name: 'Close' }).click()
      await expect(card).toHaveCount(0)
    })
  })
}
