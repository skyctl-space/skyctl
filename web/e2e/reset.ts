import { expect, Locator, Page, test } from '@playwright/test'
import { clearPlans } from './plan-target'

/**
 * One known starting state for every browser test. The tests share one server and one data folder, so a test that fails halfway must not
 * leave a recording, a profile or a region behind for the next one. Call it from `beforeEach`, and `stopCapture` from `afterEach`.
 */
export async function stopCapture(page: Page) {
  await page.request.post('/api/capture/stop', { data: {} })
  // a long SER takes a while to flush on a busy runner: wait for it rather than starting the next test on a busy recorder
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).capture.state, { timeout: 30_000 }).toBe('idle')
}

export async function resetSimulators(page: Page) {
  const post = (path: string, data: unknown = {}) => page.request.post(`/api${path}`, { data })
  const put = (path: string, data: unknown) => page.request.put(`/api${path}`, { data })
  // a pad button still held when the last test's page closed has a lease that runs out a second later and says so in the status bar ("the page stopped
  // answering"): stopping the mount cancels the lease, so that notice cannot arrive in the middle of this test
  await post('/mount/stop')
  for (const run of ['plan', 'autofocus', 'recentre']) await post(`/night/${run}/stop`) // a 409 says nothing was running
  await stopCapture(page)
  // the box's mode and its plans (a plan holds the dither) as a new box has them: a deep-sky spec sets its mode after this
  await put('/box', { mode: 'solar' })
  await clearPlans(page)
  // a calibration, guiding or a tracker left running by an earlier (possibly failed) test disturbs every test after it
  await post('/guiding/stop'); await post('/tracking/stop')
  await post('/notices/ack') // a notice an earlier test left (a pad lease that expired after it ended) would take the status bar from every test after it
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).guiding?.state, { timeout: 15_000 }).not.toBe('calibrating')
  await put('/storage/reserve', { gb: 2 }) // the test server records to its own disk: keep its reserve small (a CI runner has little free)
  await post('/rotator/close') // the rail button of a rotator left connected by an earlier test would change the rail for every test after it
  await post('/camera/close'); await post('/mount/disconnect')
  await post('/camera/open', { driver: 'simulator', id: 'sim0' })
  // the last plate solve and the finished autofocus, centring and filter plan stay on the box: an earlier spec's would be on this test's screen
  expect((await post('/debug/sim-reset')).ok()).toBe(true)
  await post('/mount/connect', { driver: 'simulator' })
  await put('/profile', { id: 'sun_ha' })
  await put('/sky/darkness', { level: 'unknown' }) // the site's sky darkness (box-level, kept with the site): a test that set one would change every later ranking line
  await put('/coronagraph', { enabled: false, scale: 1.03 }) // left on, the next test's first tap on Prominence switches it OFF
  // a camera keeps its exposure and the stretch between sessions: a test that set a long one (Still mode) must not slow every test after it
  await put('/camera/control', { id: 'exposure_us', value: 2000 }); await put('/preview', { stretch: false })
  await expect.poll(async () => (await (await page.request.get('/api/status')).json()).camera?.fps ?? 0, { timeout: 10_000 }).toBeGreaterThan(1)
  // what an earlier test left in the status bar (a notice nobody dismissed, "bursts are recorded as video" from a test that failed before its cleanup) must not
  // be this test's starting state: the status-bar tests look for their own message and for "Ready"
  await put('/capture/after-burst', { mode: 'video' })
  // what the Darks and flats line remembers (what fitted before) would show a "no longer fits" message after the next test changes a setting
  await put('/ui', { key: 'ui.theme', value: 'night' }) // kept on the box: a day theme left behind changes what a page shows (a QR code at once, not behind a button)
  await put('/ui', { key: 'calibration.ready', value: {} })
  // and the plan a test made with Choose or Skip (kept per camera and profile on the box): back to the profile's default
  for (const kind of ['dark', 'flat', 'flat_dark']) await put('/calibration/plan', { kind, choice: 'default' })
  // "Power off when done" armed by a test that failed before it switched it off would power the box off at the end of every later recording (a dry run on the test server, but a notice that takes the status bar)
  await put('/power-off-when-done', { enabled: false })
  await put('/power', { keep_awake: 'recording' }) // a spec that chose 'always' leaves the chip "Kept awake" on every later screen (it takes room from the picture)
  await put('/ui', { key: 'ui.show_simulators', value: true }) // the pickers hide simulators by default (one box setting); the tests use them, and the spec of the box turns it off again
  await put('/ui', { key: 'ui.more_open', value: '' }) // More remembers the row that was open: a test that opened one would make the next test's first tap close it
  await post('/notices/ack')
}

/** On a phone in portrait the rarely used rail items (Display, Overlays, Region, Widgets, Prominence, Solve and the devices) sit under one Tools button: open it when the item is not on the rail. */
export async function tool(page: Page, item: Locator): Promise<Locator> {
  if ((await item.count()) === 0) {
    const t = page.getByTestId('rail-tools')
    if ((await t.count()) && (await t.getAttribute('aria-expanded')) !== 'true') await t.click()
  }
  return item
}

/**
 * Opens a section of Settings through the gear (the way a person does it): the gear, then the section's row. Works on a phone (the sheet's list, then the
 * page) and on a desktop (the dialog's list). Returns the page's locator. A section that is already open is left as it is.
 */
export async function openSettings(page: Page, id: string): Promise<Locator> {
  const dlg = page.getByRole('dialog', { name: 'Settings', exact: true })
  if (!(await dlg.count())) await page.getByTestId('settings-gear').click() // by its test id: its name has a second sentence while the box has no password
  await expect(dlg).toBeVisible()
  const pg = page.getByTestId('settings-page')
  if ((await pg.count()) && (await pg.getAttribute('data-section')) === id) return pg
  const back = page.getByRole('button', { name: 'Back to the list of settings' })
  if (await back.count()) await back.click()
  await page.getByTestId(`settings-row-${id}`).click()
  await expect(pg).toHaveAttribute('data-section', id)
  return pg
}

/**
 * Skips the running test where the box does not offer a thing on this operating system (the server answers with a key `error.macos.*` or
 * `error.windows.*`, see `crates/server/src/unsupported.rs`): the CI runs Linux, where it always does, so a local run on a Mac or on Windows
 * skips these with the server's own words instead of failing. `enable` is the call that would turn the thing on.
 */
export async function skipWhereUnsupported(page: Page, enable: () => ReturnType<Page['request']['put']>) {
  const r = await enable()
  if (r.ok()) return
  const body = (await r.json().catch(() => ({}))) as { key?: string; error?: string }
  test.skip(/^error\.(macos|windows)\./.test(body.key ?? ''), `the box refuses on this operating system: ${body.error ?? body.key}`)
}

/**
 * The page sees a box that runs on Linux, whatever the machine under the test server is (the status says `platform`, from the status route and from every frame of
 * the page's socket). For a spec that is about the Raspberry Pi's or the mini PC's own page: on a Mac or on Windows the page shows that system's note instead, and the
 * CI always runs Linux. A spec about the Mac or Windows page is `windows.spec.ts`, which does the same the other way round.
 */
export async function asLinuxBox(page: Page) {
  await page.routeWebSocket(/\/api\/ws/, (ws) => {
    const server = ws.connectToServer()
    server.onMessage((m) => {
      const s = JSON.parse(String(m))
      if (s && typeof s === 'object' && 'capture' in s) Object.assign(s, { platform: 'linux' })
      ws.send(JSON.stringify(s))
    })
  })
  await page.route('**/api/status', async (route) => {
    const r = await route.fetch()
    await route.fulfill({ response: r, json: { ...(await r.json()), platform: 'linux' } })
  })
}

/**
 * Skips the running test on a Mac or Windows app: the box there does not offer what the test drives (the Wi-Fi, the 12 V ports, a Raspberry Pi's own settings; the list
 * is `crates/server/src/unsupported.rs`, the pages say so). The CI runs Linux. `what` names it in the skip message.
 */
export async function skipOnDesktopApp(page: Page, what: string) {
  const platform = ((await (await page.request.get('/api/status')).json()) as { platform?: string }).platform
  test.skip(platform === 'macos' || platform === 'windows', `${what} is not offered by the ${platform === 'macos' ? 'Mac' : 'Windows'} app, which refuses it (crates/server/src/unsupported.rs)`)
}
