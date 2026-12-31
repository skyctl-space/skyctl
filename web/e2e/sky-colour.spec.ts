import { expect, test } from '@playwright/test'
import { asLinuxBox } from './reset'
import { needArtifact, serveArtifact } from './skyview'

// The colour sky picture is a package of its own (ADR 0089): a box without it is a normal box. The setup route says which state it is in (`colour`), Settings > Sky says it in
// one calm line, and the map asks for the colour tiles only when the package is there, under the picture's own version (not the map component's).

const setup = (colour: unknown) => ({ pack: { state: 'ready', version: '2026.12.1' }, colour })

test.describe('the colour sky picture package', () => {
  test.afterEach(async ({ page }) => { await page.unrouteAll({ behavior: 'ignoreErrors' }) })

  test('Settings > Sky says, in one calm line, that the colour picture is not installed and what installs it', async ({ page }) => {
    await asLinuxBox(page) // the line is the Linux box's: a Mac or Windows app offers the download instead (ColourDownload)
    await page.route('**/api/sky/setup', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(setup({ state: 'missing' })) }))
    const asked: string[] = []
    page.on('request', (r) => { if (r.url().includes('/sky/colour/')) asked.push(r.url()) })
    await page.goto('/#settings/sky')
    await expect(page.getByTestId('sky-colour-missing')).toHaveText('The colour sky picture is not installed. On Linux: sudo apt install skyctl-sky-colour. On Mac and Windows, reinstall SkyCtl.')
    await expect(page.getByTestId('sky-colour-ready')).toHaveCount(0)
    // an absent package is not a failure: no error is raised and nothing is asked of the box for it
    await expect(page.locator('.toast, [role="alert"]')).toHaveCount(0)
    expect(asked).toEqual([])
  })

  test('Settings > Sky names the version of the colour picture when the package is installed, and says nothing about installing it', async ({ page }) => {
    await asLinuxBox(page) // the line is the Linux box's: a Mac or Windows app offers the download instead (ColourDownload)
    await page.route('**/api/sky/setup', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(setup({ state: 'ready', version: '0.1.0-beta.5' })) }))
    await page.goto('/#settings/sky')
    await expect(page.getByTestId('sky-colour-ready')).toHaveText('The colour sky picture is installed (version 0.1.0-beta.5).')
    await expect(page.getByTestId('sky-colour-missing')).toHaveCount(0)
  })

  test('the real box (no colour package on the simulators) reports the state, a plain one', async ({ page }) => {
    const r = await page.request.get('/api/sky/setup')
    const j = await r.json()
    expect(['ready', 'missing']).toContain(j.colour.state)
  })

  test('the map asks for the colour tiles under the picture\'s own version, and not at all without the package', async ({ page }) => {
    needArtifact()
    test.setTimeout(120_000)
    await serveArtifact(page)
    const asked: string[] = []
    page.on('request', (r) => { if (r.url().includes('/sky/colour/')) asked.push(new URL(r.url()).pathname) })
    // without the package: the map is drawn and nothing is asked for
    await page.route('**/api/sky/setup', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(setup({ state: 'missing' })) }))
    await page.goto('/#sky')
    await expect.poll(() => page.getByTestId('sky-map').getAttribute('data-state'), { timeout: 60_000 }).toBe('ready')
    expect(asked).toEqual([])
    // with it: the manifest of that version is read (a version that is not the map component's)
    await page.route('**/api/sky/setup', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(setup({ state: 'ready', version: '7.7.7-beta.1' })) }))
    await page.route('**/sky/colour/7.7.7-beta.1/manifest.json', (r) => r.fulfill({ status: 404, body: '' }))
    await page.reload()
    await expect.poll(() => page.getByTestId('sky-map').getAttribute('data-state'), { timeout: 60_000 }).toBe('ready')
    await expect.poll(() => asked).toContain('/sky/colour/7.7.7-beta.1/manifest.json')
  })
})
