import { expect, test } from '@playwright/test'
import { resetSimulators } from './reset'

// The Calibrate step says how far apart the two axes came out, with a tone icon and a word (not the colour alone) and an i. The simulator's mount is
// a clean one: its axes are at about 90 degrees. The tones themselves are tested without a browser in web/unit/calquality-unit.test.ts.
test('a finished calibration shows the angle between the axes, in words, with its explanation @one-viewport', async ({ page }) => {
  test.setTimeout(150_000)
  await resetSimulators(page)
  await page.request.post('/api/mount/tracking', { data: { enabled: true } })
  await page.request.post('/api/tracking/start', { data: { mode: 'limb' } })
  const r = await page.request.post('/api/guiding/calibrate')
  if (!r.ok()) test.skip(true, 'the simulator would not calibrate here')
  const cal = async () => ((await (await page.request.get('/api/status')).json()) as { guiding: { calibration: unknown } }).guiding.calibration
  await expect.poll(cal, { timeout: 100_000 }).not.toBeNull()
  await page.goto('/')
  await page.getByRole('tab', { name: /^Track/ }).click()
  const line = page.getByTestId('cal-quality')
  await expect(line).toContainText(/Axes \d+\.\d° apart: (good|poorer|not trustworthy)/)
  await expect(line).toHaveAttribute('data-tone', /ok|warn|bad/)
  await line.getByRole('button').click()
  await expect(page.getByText(/at right angles/)).toBeVisible()
})
