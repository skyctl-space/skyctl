import { expect, test } from '@playwright/test'
import { openSettings, resetSimulators } from './reset'

// Settings, Help and records, Version and acknowledgements: the version and the acknowledgement of ToupTek's SDK that ToupTek support asked for when it allowed us to ship libtoupcam (ADR 0043,
// addendum, 2026-12-14): the name of the SDK, its version and who it belongs to. On the test server nothing is loaded, so the version is the packaged one
// from vendor/sdk-manifest.json.

test.beforeEach(async ({ page }) => { await resetSimulators(page) })

test('About acknowledges the ToupTek SDK with its version', async ({ page }) => {
  await page.goto('/')
  await openSettings(page, 'help')
  const d = page.getByTestId('help-about')
  await expect(d).toBeVisible()
  const status = await (await page.request.get('/api/status')).json()
  expect(status.toupcam_sdk.version, 'the status names the SDK version').toMatch(/^60\.\d+\.\d{8}$/)
  await expect(d.getByTestId('about-version')).toContainText(`SkyCtl ${status.version}`)
  // the old name, for one release (ADR 0059)
  await expect(d.getByTestId('about-formerly')).toHaveText('SkyCtl was called RustFlare up to version 0.24 (the same program under a new name).') // rustflare-legacy
  await expect(d.getByTestId('about-touptek')).toHaveText(`ToupTek SDK (libtoupcam), version ${status.toupcam_sdk.version}, © ToupTek, used to drive ToupTek and compatible cameras.`)
  // QHY's SDK (ADR 0055): the same, with the version of the manifest
  expect(status.qhy_sdk.version, 'the status names the QHY SDK version').toMatch(/^\d{2}\.\d{2}\.\d{2}$/)
  await expect(d.getByTestId('about-qhy')).toHaveText(`QHY SDK (libqhyccd), version ${status.qhy_sdk.version}, © QHYCCD, used to drive QHY cameras (not yet tried on a real QHY camera).`)
  // skyview (MIT) is acknowledged, with its pinned version once the manifest has one, and the data licences stay named
  await expect(d.getByTestId('about-skyview')).toHaveText(/^skyview( \d+\.\d+\.\d+(-[0-9A-Za-z.]+)?)?, the sky map, © The SkyCtl contributors, MIT licence\. .*CC BY-NC 3\.0 IGO.*OpenNGC \(CC BY-SA 4\.0\).*IAU/)
  // the Sun and Moon tables of the eclipse support are credited to their authors and to IMCCE
  await expect(d.getByTestId('about-ephemeris')).toHaveText('Sun and Moon positions: VSOP87 (Bretagnon and Francou 1988) and ELP2000-82B (Chapront-Touzé and Chapront 1983), numeric tables from IMCCE, Observatoire de Paris.')
  await expect(d).toContainText('Acknowledgements')
})
