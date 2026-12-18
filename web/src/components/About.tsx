import { Status } from '../api'
import { t } from '../i18n'

/** skyview's version, written into the build from `vendor/skyview-manifest.json` (empty while the manifest holds placeholder pins). */
declare const __SKYVIEW_VERSION__: string

/**
 * More > About: the version and the acknowledgements. ToupTek's SDK has no licence text; ToupTek support (2026-12-14) allowed shipping libtoupcam if it is
 * acknowledged "in an appropriate section such as About or Acknowledgments" with its version (ADR 0043, addendum). The version is the library's own
 * (`Toupcam_Version()`) once it is loaded, else the one the package ships: the server fills `toupcam_sdk.version` either way. QHY's SDK has no licence text either and is
 * acknowledged the same way (ADR 0055): `qhy_sdk.version`. skyview (the sky map component, MIT) is acknowledged with its pinned version, `vendor/skyview-manifest.json`.
 */
export function About({ status }: { status: Status | null }) {
  const sdk = status?.toupcam_sdk
  const qhy = status?.qhy_sdk
  return (
    <div data-testid="about">
      <p className="hint-text" data-testid="about-version">{t('about.version', { version: status?.version ?? '' })}</p>
      <p className="hint-text" data-testid="about-formerly">{t('about.formerly')}</p>
      <h2 className="subhead">{t('about.acknowledgements')}</h2>
      <p className="hint-text" data-testid="about-touptek">
        {sdk?.version ? t('about.touptek_sdk', { version: sdk.version }) : t('about.touptek_sdk_no_version')}
      </p>
      <p className="hint-text" data-testid="about-qhy">
        {qhy?.version ? t('about.qhy_sdk', { version: qhy.version }) : t('about.qhy_sdk_no_version')}
      </p>
      <p className="hint-text" data-testid="about-skyview">
        {__SKYVIEW_VERSION__ ? t('about.skyview', { version: __SKYVIEW_VERSION__ }) : t('about.skyview_no_version')}
      </p>
      <p className="hint-text" data-testid="about-ephemeris">{t('about.ephemeris')}</p>
      <p className="hint-text">{t('about.notices')}</p>
    </div>
  )
}
