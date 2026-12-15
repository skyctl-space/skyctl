import { t } from '../../i18n'
import type { StepProps } from '../types'

/** S6: what was set, and one next step. Hints only: no tracked steps, no chip (owner's decision of 2026-12-14). */
export function Done({ status, onFinish }: StepProps & { onFinish: (to: 'tour' | 'camera') => void }) {
  const name = status.box?.name ?? ''
  const site = status.site
  return (
    <>
      <div className="modal-body" data-testid="setup-done">
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.done_title', { box_name: name })}</h3>
        <dl className="settings-facts">
          <div><dt>{t('setup.done_mode')}</dt><dd>{status.box?.mode === 'solar' || !status.box ? t('settings.mode_solar') : status.box.mode}</dd></div>
          <div><dt>{t('access.password')}</dt><dd>{status.access?.mode === 'password' ? t('access.summary_password') : t('access.summary_open')}</dd></div>
          <div><dt>{t('setup.done_site')}</dt><dd>{site ? t('setup.site_now', { latitude: site.latitude.toFixed(4), longitude: site.longitude.toFixed(4) }) : t('setup.done_site_not_set')}</dd></div>
        </dl>
        <p>{t('setup.done_next')}</p>
        <ul className="wiz-list-plain">
          <li>{t('setup.done_hint_camera')}</li>
          <li>{t('setup.done_hint_mount')}</li>
          <li>{t('setup.done_hint_optics')}</li>
          {!site && <li>{t('setup.done_hint_site')}</li>}
        </ul>
        <div className="more-note">
          <p><b>{t('setup.tour_title')}</b></p>
          <p className="hint-text">{t('setup.tour_hint')}</p>
        </div>
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" data-tour="setup-camera" onClick={() => onFinish('camera')}>{t('setup.open_camera')}</button>
          <span className="grow" />
          <button type="button" className="primary" data-tour="setup-next" onClick={() => onFinish('tour')}>{t('setup.show_me_around')}</button>
        </div>
      </div>
    </>
  )
}
