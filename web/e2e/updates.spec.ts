import { expect, test, Page } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'
import { overflowing } from './overflow'

/**
 * Settings > Updates (ADR 0098), the page of the first slice: the versions this box ran, the release notes, a note on each and Marked good.
 * One test reads the real server (it lists the running version; it writes a note and Marked good and clears them again, so the next test finds nothing);
 * the others answer `/api/updates` in the browser with a small stand-in, one per state of the page (each page has its own, so the phone and the desktop
 * run never meet).
 */
interface V { version: string; running: boolean; good: boolean; note: string; first_seen: string | null; left: string | null; hours: number; starts: number; in_short: string; before: string }
const ver = (version: string, over: Partial<V> = {}): V => ({ version, running: false, good: false, note: '', first_seen: '2027-01-02T10:00:00Z', left: null, hours: 0, starts: 1, in_short: '', before: '', ...over })

async function fake(page: Page, info: { version: string; local_build?: boolean; versions: V[] }) {
  const puts: { version: string; body: Record<string, unknown> }[] = []
  const state = { ...info, local_build: info.local_build ?? false, platform: 'linux', floor: '1.0.0-beta5' }
  await page.route('**/api/updates', (r) => r.fulfill({ json: state }))
  await page.route('**/api/updates/versions/*', async (r) => {
    const version = decodeURIComponent(r.request().url().split('/').pop() ?? '')
    const body = r.request().postDataJSON() as Record<string, unknown>
    puts.push({ version, body })
    const v = state.versions.find((x) => x.version === version)
    if (!v) return r.fulfill({ status: 404, json: { error: 'this version is not in the list of versions on this box', key: 'error.updates.unknown_version', params: {} } })
    if (typeof body.note === 'string') v.note = body.note
    if (typeof body.good === 'boolean') v.good = body.good
    return r.fulfill({ json: state })
  })
  return { puts, state }
}

const open = async (page: Page) => {
  await page.goto('/')
  await openSettings(page, 'updates')
  await expect(page.getByTestId('updates-page')).toHaveAttribute('data-state', /running|local/)
}

test('the status bar version is a button that opens Settings > Updates', async ({ page }) => {
  await fake(page, { version: '1.0.1', versions: [ver('1.0.1', { running: true })] })
  await resetSimulators(page) // on a narrow phone a status message takes the bar and the version waits: no notice from an earlier test
  await page.goto('/')
  await expect(page.getByTestId('sbar-version')).toBeAttached()
  // below 480 px a status message takes the bar and the version waits (styles.css, #283): whatever notice a runner has at hand, the button is then hidden and
  // the page is reached from Settings; only the idle bar offers the button
  const narrow = (page.viewportSize()?.width ?? 0) <= 480
  if (narrow && (await page.locator('.sbar.has-msg').count()) > 0) {
    await expect(page.getByTestId('sbar-version')).toBeHidden()
    return
  }
  await page.getByTestId('sbar-version').click()
  await expect(page.getByTestId('settings-page')).toHaveAttribute('data-section', 'updates')
  await expect(page).toHaveURL(/#settings\/updates/)
})

test('Updates is a section of Settings and lists the running version first, with the notes of each', async ({ page }) => {
  await fake(page, {
    version: '1.0.1',
    versions: [
      ver('1.0.1', { running: true, good: true, note: 'Flip fine on the 12 Jan Sun', hours: 19.2, in_short: 'The flip waits for the focuser.\nOne fix to the guide graph.', before: 'Back up your settings first.' }),
      ver('1.0.0', { left: '2027-01-10T21:40:00Z', hours: 31, starts: 6, note: 'worked well' }),
    ],
  })
  await page.goto('/')
  await page.getByTestId('settings-gear').click()
  await expect(page.getByTestId('settings-row-updates')).toContainText('Updates')
  await expect(page.getByTestId('settings-sum-updates')).toContainText('· running')
  await open(page)
  await expect(page.getByTestId('updates-state')).toContainText('SkyCtl 1.0.1 is running')
  const rows = page.getByTestId('updates-versions')
  await expect(rows.getByTestId('updates-row-1.0.1')).toContainText('Running')
  await expect(rows.getByTestId('updates-row-1.0.1')).toContainText('Good')
  await expect(rows.getByTestId('updates-row-1.0.1')).toContainText('Flip fine on the 12 Jan Sun')
  await expect(page.getByTestId('updates-release-notes')).toContainText('The flip waits for the focuser.')
  await expect(page.getByTestId('updates-release-notes')).toContainText('Back up your settings first.')
  await expect(page.getByTestId('updates-older')).toContainText('1.0.0-beta5')
  // selecting another row moves the editor to it
  await rows.getByTestId('updates-row-1.0.0').click()
  await expect(page.getByTestId('updates-note')).toHaveValue('worked well')
  await expect(page.getByTestId('updates-release-notes')).toHaveCount(0)
  expect((await overflowing(page)).filter((o) => !o.clippedBy)).toEqual([])
})

test('a note is saved on the box, and Marked good is a switch', async ({ page }) => {
  const f = await fake(page, { version: '1.0.1', versions: [ver('1.0.1', { running: true }), ver('1.0.0')] })
  await open(page)
  const save = page.getByTestId('updates-note-save')
  await expect(save).toBeDisabled()
  await page.getByTestId('updates-note').fill('  great on the 29 December session ')
  await save.click()
  await expect.poll(() => f.puts.length).toBe(1)
  expect(f.puts[0]).toEqual({ version: '1.0.1', body: { note: 'great on the 29 December session' } })
  await expect(page.getByTestId('updates-row-1.0.1')).toContainText('great on the 29 December session')
  await expect(save).toBeDisabled()
  await page.getByRole('switch', { name: /Marked good/ }).click()
  await expect(page.getByTestId('updates-row-1.0.1')).toContainText('Good')
  expect(f.puts[1].body).toEqual({ good: true })
})

test('a refused note says why and keeps the text', async ({ page }) => {
  await page.route('**/api/updates', (r) => r.fulfill({ json: { version: '1.0.1', local_build: false, platform: 'linux', floor: '1.0.0-beta5', versions: [ver('1.0.1', { running: true })] } }))
  await page.route('**/api/updates/versions/*', (r) => r.fulfill({ status: 400, json: { error: 'the update setting note is not valid', key: 'error.updates.invalid', params: { field: 'note' } } }))
  await open(page)
  await page.getByTestId('updates-note').fill('x')
  await page.getByTestId('updates-note-save').click()
  await expect(page.getByTestId('updates-error')).toContainText('the update setting note is not valid')
  await expect(page.getByTestId('updates-note')).toHaveValue('x')
})

test('a local build says it was not installed from the repository', async ({ page }) => {
  await fake(page, { version: '1.0.1 (local 3f9c2a1)', local_build: true, versions: [] })
  await open(page)
  await expect(page.getByTestId('updates-state')).toContainText('Not installed from the repository')
  await expect(page.getByTestId('updates-none')).toBeVisible()
})

test('the real box lists its running version; a note and Marked good are kept and cleared', async ({ page }) => {
  await open(page)
  const running = page.getByTestId('updates-versions').locator('[data-testid^="updates-row-"]').first()
  await expect(running).toContainText('Running')
  await page.getByTestId('updates-note').fill('kept by the box')
  await page.getByTestId('updates-note-save').click()
  await expect(running).toContainText('kept by the box')
  await page.reload()
  await openSettings(page, 'updates')
  await expect(page.getByTestId('updates-versions').locator('[data-testid^="updates-row-"]').first()).toContainText('kept by the box')
  // leave nothing behind for the next test
  await page.getByTestId('updates-note').fill('')
  await page.getByTestId('updates-note-save').click()
  await expect(page.getByTestId('updates-versions').locator('[data-testid^="updates-row-"]').first()).not.toContainText('kept by the box')
})
