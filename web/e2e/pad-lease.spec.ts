import { expect, Page, Request, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// Issue #446: a held pad move is leased. The page sends the press with lease_ms and renews it while the button is held; the server stops the
// axis when the renewals stop (a lost release, a page that froze, a tunnel that dropped). Against the simulators.
const slewBody = (r: Request) => { try { return r.postDataJSON() } catch { return null } }
const isSlew = (r: Request) => r.method() === 'POST' && r.url().endsWith('/api/mount/slew')
const leaseNotices = async (page: Page) => ((await (await page.request.get('/api/status')).json()).notices as { text: string }[]).filter((n) => n.text.includes('the page stopped answering')).length

test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await page.mouse.up(); await page.request.post('/api/mount/stop', { data: {} }); await page.waitForTimeout(1500) /* a lease still running expires (1 s) before the ack, or its notice lands on the tests after this one */; await page.request.post('/api/notices/ack', { data: {} }); await stopCapture(page) }) // the lease notice would stay on the status bar for the tests after this one

async function openPad(page: Page) {
  await page.goto('/')
  await page.getByRole('button', { name: 'Slew pad', exact: true }).click()
  await expect(page.getByRole('dialog', { name: 'Slew pad' })).toBeVisible()
  return page.getByRole('button', { name: 'East: hold to move' })
}

async function hold(page: Page, east: ReturnType<Page['getByRole']>) {
  const b = (await east.boundingBox())!
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2)
  await page.mouse.down()
}

test('holding a button asks for a lease, renews it, and a release stops it at once with no notice @webkit', async ({ page }) => {
  const east = await openPad(page)
  const bodies: { speed: number; lease_ms?: number; renew?: boolean }[] = []
  page.on('request', (r) => { if (isSlew(r)) bodies.push(slewBody(r)) })
  const before = await leaseNotices(page)
  await hold(page, east)
  await expect.poll(() => bodies.length, { timeout: 5000 }).toBeGreaterThanOrEqual(4) // the press and renewals every 300 ms
  expect(bodies[0].lease_ms).toBe(1000)
  expect(bodies[0].renew).toBeUndefined() // the press is a start
  expect(bodies.every((b) => b.speed === bodies[0].speed && b.lease_ms === 1000)).toBe(true)
  expect(bodies.slice(1).every((b) => b.renew === true)).toBe(true) // the repeated requests only renew
  await page.waitForTimeout(1500) // longer than the lease: still held, so no expiry
  expect(await leaseNotices(page)).toBe(before)
  await page.mouse.up()
  await expect.poll(() => bodies.at(-1)?.speed, { timeout: 3000 }).toBe(0)
  expect(bodies.at(-1)!.lease_ms).toBeUndefined()
  const n = bodies.length
  await page.waitForTimeout(1500)
  expect(bodies.length).toBe(n) // no renewals after the release
  expect(await leaseNotices(page)).toBe(before)
})

test('a blur while a button is held stops the move and the renewals', async ({ page }) => {
  const east = await openPad(page)
  const bodies: { speed: number }[] = []
  page.on('request', (r) => { if (isSlew(r)) bodies.push(slewBody(r)) })
  await hold(page, east)
  await expect.poll(() => bodies.length, { timeout: 5000 }).toBeGreaterThanOrEqual(2)
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await expect.poll(() => bodies.at(-1)?.speed, { timeout: 3000 }).toBe(0)
  const n = bodies.length
  await page.waitForTimeout(1000)
  expect(bodies.length).toBe(n)
  await page.mouse.up()
})

test('renewals that never arrive make the server stop the axis by itself, with a notice', async ({ page }) => {
  const east = await openPad(page)
  const before = await leaseNotices(page)
  let first = true
  // the press gets through; every renewal is lost (the tunnel dropped), and so is the release
  await page.route('**/api/mount/slew', (route) => { if (first) { first = false; route.continue() } else route.abort() })
  await hold(page, east)
  await expect.poll(async () => leaseNotices(page), { timeout: 4000, intervals: [200] }).toBe(before + 1)
  const ev = await (await page.request.get('/api/debug/events?n=50')).text()
  expect(ev).toContain('pad_lease_expired')
  await page.unroute('**/api/mount/slew')
  await page.mouse.up()
})
