import { expect, Page, test } from '@playwright/test'
import { resetSimulators, stopCapture } from './reset'

// The Focus tab: the focus assist (for focusing by hand) and, with a focuser connected, the focuser's controls. A simulated focuser stands in.

const status = async (page: Page) => (await (await page.request.get('/api/status')).json()) as { focuser: { position: number; moving: boolean; beep: boolean; setup: string | null; setup_position: number | null; moving: boolean } | null; capture: { state: string } }

test.describe('the Focus tab', () => {
  test.beforeEach(async ({ page }) => { await resetSimulators(page); await page.request.post('/api/focuser/close') })
  test.afterEach(async ({ page }) => {
    await stopCapture(page)
    await page.request.post('/api/focuser/close')
    await page.request.delete('/api/optics/setups/Focus%20test')
  })
  const open = async (page: Page) => {
    await page.goto('/')
    await page.getByRole('tab', { name: /^Focus/ }).click()
  }

  test('Refocus during a recording: a line that keeps its place, off by default, set in Setup', async ({ page }) => {
    const reset = { enabled: false, trigger: 'interval', interval_min: 60, softer_pct: 15 }
    await page.request.put('/api/focuser/autofocus/during-recording', { data: reset })
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    try {
      await open(page)
      const line = page.getByTestId('refocus-line')
      await expect(line).toContainText('Refocus during a recording: off')
      const before = await line.boundingBox()
      await page.getByText('Refocus during a recording', { exact: true }).click()
      await page.getByRole('switch', { name: 'Refocus while I record' }).click()
      await expect(line).toContainText('Every 60 min, from the next recording')
      await page.getByRole('radio', { name: '90 min' }).click()
      await expect(line).toContainText('Every 90 min')
      await page.getByRole('radio', { name: 'When the picture gets softer' }).click()
      await page.getByRole('radio', { name: '25 %' }).click()
      await expect(line).toContainText('softer by 25 %')
      const st = async () => ((await (await page.request.get('/api/status')).json()) as { focuser: { refocus: { enabled: boolean; trigger: string; interval_min: number; softer_pct: number; state: string } } }).focuser.refocus
      await expect.poll(async () => (await st()).softer_pct).toBe(25)
      expect(await st()).toMatchObject({ enabled: true, trigger: 'softer', interval_min: 90, state: 'idle' })
      // the screen does not move: the line takes the same space in every state
      const after = await line.boundingBox()
      expect(after!.height).toBeCloseTo(before!.height, 0)
      // off again: the quiet line says so
      await page.getByRole('switch', { name: 'Refocus while I record' }).click()
      await expect(line).toContainText('Refocus during a recording: off')
    } finally {
      await page.request.put('/api/focuser/autofocus/during-recording', { data: reset })
    }
  })

  test('with no focuser the focus assist is there and the focuser section says so', async ({ page }) => {
    await open(page)
    await expect(page.getByRole('switch', { name: 'Show the score' })).toBeVisible()
    // one closed row says there is none; opening it lists what was found
    await expect(page.getByText('none connected')).toBeVisible()
    await page.getByText('Focuser', { exact: true }).click()
    await expect(page.getByText('No focuser is connected.')).toBeVisible()
    // the focusers found are listed like the cameras: a list, Rescan and one button to connect
    await page.getByRole('button', { name: 'Rescan' }).click()
    await page.getByLabel('Available focusers', { exact: true }).selectOption({ label: 'Simulated focuser [simulator]' })
    await page.getByRole('button', { name: 'Connect focuser' }).click()
    await expect(page.getByRole('group', { name: 'Focuser position' })).toContainText('4000 of 8000')
    // the way out is a quiet Disconnect in the Focuser row of Setup
    await page.getByText('Focuser', { exact: true }).click()
    const bye = page.getByRole('button', { name: 'Disconnect', exact: true })
    await expect(bye).toBeVisible()
    await bye.click()
    await expect(page.getByText('none connected')).toBeVisible()
  })

  test('small moves, a position to go to, stop, and the beep setting', async ({ page }) => {
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await open(page)
    await page.getByRole('button', { name: 'Move 50 steps up' }).click()
    await expect.poll(async () => (await status(page)).focuser?.position, { timeout: 10_000 }).toBe(4050)
    await page.getByLabel('Step size').selectOption('200')
    await page.getByRole('button', { name: 'Move 200 steps down' }).click()
    await expect.poll(async () => (await status(page)).focuser?.position, { timeout: 10_000 }).toBe(3850)
    // the saved position, Go to and the settings are Setup rows, closed
    await page.getByText('Saved position', { exact: true }).click()
    await page.getByLabel('Go to position').fill('4100')
    await page.getByRole('button', { name: 'Go', exact: true }).click()
    await expect.poll(async () => (await status(page)).focuser?.position, { timeout: 10_000 }).toBe(4100)
    // beyond the maximum is not offered
    await page.getByLabel('Go to position').fill('9000')
    await expect(page.getByRole('button', { name: 'Go', exact: true })).toBeDisabled()
    // the pad's stop names its object
    await expect(page.getByRole('button', { name: 'Stop focuser' })).toBeVisible()
    // the beep setting
    await page.getByText('Focuser', { exact: true }).click()
    const beep = page.getByRole('switch', { name: 'Beep when it moves' })
    await expect(beep).not.toBeChecked()
    await beep.click()
    await expect.poll(async () => (await status(page)).focuser?.beep).toBe(true)
    // zero is asked inline, not in a popup: Cancel leaves the position, Set as zero takes it
    let popup = false
    page.on('dialog', (d) => { popup = true; void d.dismiss() })
    await page.getByRole('button', { name: /^Set the present position as zero/ }).click()
    const ask = page.getByRole('group', { name: 'Set the present position as zero' })
    await expect(ask).toBeVisible()
    await ask.getByRole('button', { name: 'Cancel' }).click()
    await expect(ask).toBeHidden()
    await page.getByRole('button', { name: /^Set the present position as zero/ }).click()
    await ask.getByRole('button', { name: 'Set as zero' }).click()
    await expect.poll(async () => (await status(page)).focuser?.position).toBe(0)
    expect(popup).toBe(false)
  })

  test('the position is remembered for the optical setup, and never applied by itself', async ({ page }) => {
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await open(page)
    await page.getByText('Saved position', { exact: true }).click()
    // no setup is active: saving says what to do
    await expect(page.getByText('No optical setup is active')).toBeVisible()
    await expect(page.getByRole('button', { name: 'Save position for this setup' })).toBeDisabled()
    // a setup
    expect((await page.request.put('/api/optics/setups/Focus%20test', { data: {} })).ok()).toBe(true)
    await expect(page.getByText(/Optical setup Focus test: no focus position saved yet/)).toBeVisible()
    await page.getByRole('button', { name: 'Move 50 steps up' }).click()
    await expect.poll(async () => (await status(page)).focuser?.position).toBe(4050)
    await page.getByRole('button', { name: 'Save position for this setup' }).click()
    await expect.poll(async () => (await status(page)).focuser?.setup_position).toBe(4050)
    // away from it: the note says so and the button goes back, only when pressed
    await page.getByLabel('Step size').selectOption('200')
    await page.getByRole('button', { name: 'Move 200 steps up' }).click()
    await expect.poll(async () => (await status(page)).focuser?.position).toBe(4250)
    await expect(page.getByText(/in focus at 4050, the focuser is at 4250/)).toBeVisible()
    await page.getByRole('button', { name: 'Go to 4050' }).click()
    await expect.poll(async () => (await status(page)).focuser?.position, { timeout: 10_000 }).toBe(4050)
  })

  //: a real-time sweep of nine positions, 6 minutes when the machine is slow
  // The sweep runs on the wall clock (1.2 s to settle and two bursts of 2.5 s at each point, 9 points: a minute and a half on a quiet machine, minutes on a busy
  // runner). So the screen's own start is checked up to the first points and stopped, and the result (the curve, the best position, the finer pass) is checked on
  // a short sweep started through the API: 5 points, one burst each.
  test('autofocus starts from the screen, refuses a hand move meanwhile and stops', async ({ page }) => {
    await page.request.post('/api/mount/tracking', { data: { enabled: true } })
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await page.request.post('/api/focuser/move', { data: { to: 4250 } })
    await expect.poll(async () => (await status(page)).focuser?.moving, { timeout: 10_000 }).toBe(false)
    await open(page)
    await page.getByTestId('find-focus').click()
    await expect(page.getByText(/Finding focus · wide pass, point \d of 9/)).toBeVisible()
    await expect(page.getByText('Stop puts the focuser back at 4250, where it started.')).toBeVisible()
    // a running sweep is named on the picture and in the status bar, on every tab
    await expect(page.getByText(/Autofocus · wide \d+\/9/)).toBeVisible()
    await expect(page.getByText(/Focusing: wide pass, point \d+ of 9/)).toBeVisible()
    await expect(page.getByRole('button', { name: 'Stop autofocus' })).toBeVisible()
    // moving by hand is refused meanwhile
    expect((await page.request.post('/api/focuser/move', { data: { by: 50 } })).status()).toBe(400)
    await page.getByRole('button', { name: 'Stop autofocus' }).click()
    await expect(page.getByTestId('af-result').getByText('Autofocus stopped')).toBeVisible({ timeout: 30_000 })
    await expect(page.getByTestId('find-focus')).toBeVisible()
    // Stop puts the focuser back where the run began
    await expect.poll(async () => (await status(page)).focuser?.position, { timeout: 30_000 }).toBe(4250)
  })

  test('autofocus sweeps, shows the curve and goes to the sharpest position @one-viewport', async ({ page }) => {
    test.setTimeout(150_000)
    await page.request.post('/api/mount/tracking', { data: { enabled: true } }) // untracked, the simulated Sun drifts out of the scoring window
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await page.request.post('/api/focuser/move', { data: { to: 4250 } }) // the simulated telescope is in focus at 4300
    await expect.poll(async () => (await status(page)).focuser?.moving, { timeout: 10_000 }).toBe(false)
    await open(page)
    expect((await page.request.post('/api/focuser/autofocus', { data: { span: 200, points: 5, bursts: 1 } })).ok()).toBe(true)
    await expect(page.getByText(/Autofocus · point \d of 5/)).toBeVisible()
    await expect(page.getByTestId('af-result').getByText(/Focus at \d+ \(score/)).toBeVisible({ timeout: 120_000 })
    await expect(page.getByRole('img', { name: /Sharpness score at 5 focuser positions, best at/ })).toBeVisible()
    // after a result: Save for the setup is offered with Undo back to where it started
    await expect(page.getByTestId('af-undo')).toBeVisible()
    await expect.poll(async () => Math.abs(((await status(page)).focuser?.position ?? 0) - 4300), { timeout: 10_000 }).toBeLessThanOrEqual(70)
  })

  test('Setup > Autofocus shows the two ranges and Focus after the flip, read-only, with the way to Aim', async ({ page }) => {
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await open(page)
    await page.getByText('Autofocus', { exact: true }).click()
    await expect(page.getByText('Focus after the flip: on', { exact: false })).toBeVisible()
    // no points or bursts on the screen: they are for the API
    await expect(page.locator('.focus-autofocus-setup').getByText(/bursts/i)).toHaveCount(0)
    await page.getByLabel('Find focus: steps either side').fill('300')
    await page.getByLabel('Refocus: steps either side').fill('80')
    await page.getByRole('button', { name: 'Apply the ranges' }).click()
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { focuser: { ranges: { find: number; refocus: number } } }).focuser.ranges).toMatchObject({ find: 300, refocus: 80 })
    await expect(page.getByText(/Find ±300 then ±75 · Refocus ±80/)).toBeVisible()
    await page.getByRole('button', { name: 'Back to automatic' }).click()
    await expect.poll(async () => ((await (await page.request.get('/api/status')).json()) as { focuser: { ranges: { find_set: boolean } } }).focuser.ranges.find_set).toBe(false)
    await page.getByRole('button', { name: 'Change it in Aim, Meridian flip' }).click()
    await expect(page.getByTestId('flip-autofocus')).toBeVisible()
  })

  test('the focuser does not move while a recording runs, and the screen says why', async ({ page }) => {
    await page.request.post('/api/focuser/open', { data: { driver: 'simulator', id: 'sim_eaf' } })
    await open(page)
    expect((await page.request.post('/api/capture/sequence', { data: { name: 'focusrec', frames: 400, format: 'ser' } })).ok()).toBe(true)
    await expect.poll(async () => (await status(page)).capture.state, { timeout: 10_000 }).not.toBe('idle')
    await expect(page.getByText(/does not move while a recording runs/)).toBeVisible()
    await expect(page.getByRole('button', { name: 'Move 50 steps up' })).toBeDisabled()
    // the engine refuses too, not only the screen
    const r = await page.request.post('/api/focuser/move', { data: { by: 50 } })
    expect(r.status()).toBe(400)
    expect(await r.text()).toContain('while a recording runs')
    expect((await status(page)).focuser?.position).toBe(4000)
  })
})
