import { t } from '../../i18n'
import { hostToShare } from '../../platform'
import type { StepProps } from '../types'

/** S0: a calm first sight. You are in the right place and it takes two minutes. */
export function Welcome({ box, go, onClose }: StepProps) {
  const host = hostToShare(box?.addresses?.[0])
  return (
    <>
      <div className="modal-body" data-testid="setup-welcome">
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.welcome_title')}</h3>
        <p>{t('setup.welcome_lead')}</p>
        <ul className="wiz-list-plain">
          <li>{t('setup.welcome_name')}</li>
          <li>{t('setup.welcome_mode')}</li>
          <li>{t('setup.welcome_place')}</li>
        </ul>
        <p className="hint-text">{t('setup.connected_to')}</p>
        <p className="wiz-host" data-testid="setup-host">{host}</p>
        {box?.addresses?.[0] && !box.addresses[0].includes(host) && <p className="hint-text">{t('setup.or_address', { address: box.addresses[0] })}</p>}
        <p className="hint-text" role="note">{t('setup.open_until_password')}</p>
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" className="quiet" data-tour="setup-skip" onClick={onClose}>{t('tour.not_now')}</button>
          <span className="grow" />
          <button type="button" className="primary" data-tour="setup-next" onClick={() => go('size')}>{t('setup.start')}</button>
        </div>
      </div>
    </>
  )
}
