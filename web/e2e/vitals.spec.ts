import { expect, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// ADR 0078, PR A: the vitals strip (five fixed cells) and the strip under the picture that is 58 px in every state.
test.beforeEach(async ({ page }) => { await resetSimulators(page) })
test.afterEach(async ({ page }) => { await stopCapture(page) })

test('the vitals strip has five cells, a cell that does not apply says why, and a tap opens the tab that fixes it', async ({ page }) => {
  await page.goto('/')
  const vitals = page.getByTestId('vitals')
  await expect(vitals).toBeVisible()
  await expect(vitals.locator('button')).toHaveCount(5)
  expect(await vitals.locator('button').evaluateAll((els) => els.map((e) => e.getAttribute('data-vital')))).toEqual(['guide', 'buffer', 'drops', 'free', 'flip'])
  // it is fixed: docked to the bottom edge of the picture, inside it
  const live = (await page.locator('.live').boundingBox())!
  const v = (await vitals.boundingBox())!
  expect(Math.abs(v.y + v.height - (live.y + live.height))).toBeLessThan(2)
  // no mount: Guide and Flip stay in place, greyed, and a tap says why
  await page.request.post('/api/mount/disconnect', { data: {} })
  const guide = vitals.locator('[data-vital="guide"]')
  await expect(guide).toHaveAttribute('aria-disabled', 'true')
  await guide.click({ force: true }) // greyed, not disabled: a tap says why (Playwright treats aria-disabled as disabled)
  await expect(vitals.getByRole('status')).toContainText('connect the mount first')
  await page.request.post('/api/mount/connect', { data: { driver: 'simulator' } })
  // a cell that applies opens its tab
  await vitals.locator('[data-vital="free"]').click()
  await expect(page.getByRole('tab', { name: /^Record/ })).toHaveAttribute('aria-selected', 'true')
})

test('the strip under the picture is 58 px in every state and the picture keeps its size', async ({ page }) => {
  await page.goto('/')
  const strip = page.locator('.strip')
  const live = page.locator('.live')
  await expect(page.getByRole('button', { name: /^Start/ })).toBeVisible()
  const h0 = (await strip.boundingBox())!.height
  const l0 = (await live.boundingBox())!
  expect(Math.round(h0)).toBe(58)
  const same = async (what: string) => {
    expect(Math.round((await strip.boundingBox())!.height), what).toBe(58)
    const l = (await live.boundingBox())!
    expect([Math.round(l.width), Math.round(l.height)], what).toEqual([Math.round(l0.width), Math.round(l0.height)])
  }
  await page.request.post('/api/capture/sequence', { data: { name: 'strip58', frames: 3000, format: 'ser' } })
  await expect(page.locator('.recbar')).toContainText('Recording')
  await same('recording')
  await page.getByRole('button', { name: 'Stop', exact: true }).click()
  await expect(page.getByRole('alertdialog', { name: 'Stop recording?' })).toContainText('No send home, no power off')
  await same('stop asked')
  await page.getByRole('button', { name: 'Keep recording' }).click()
  await page.getByRole('button', { name: 'Pause', exact: true }).click()
  await expect(page.locator('.recbar')).toContainText('Paused')
  await same('paused')
  // why it is paused is behind a tap on the text
  await page.locator('.recbar .t2-tap').click()
  await expect(page.locator('.rec-why')).toContainText('You paused this recording')
  await same('paused, reason open')
  await page.getByRole('button', { name: 'End recording' }).click()
})
