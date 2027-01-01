import { t } from '../i18n'
import { BetaBadge } from '../fleet/Beta'
import type { Status } from '../api'

/** The Beta notice of Deep sky was already accepted on this computer (`status.box.deepsky_beta_ack`, kept by the computer so that no other phone or tablet asks again). */
export const betaAsked = (status: Status | null) => !!status?.box?.deepsky_beta_ack

/**
 * The one question before the FIRST switch of a computer to Deep sky (owner, 2026-12-31): Deep sky is Beta, tested on simulators only. The inline `.confirm`
 * of the guidelines (never a native dialog): OK goes on and sends `deepsky_beta_ack: true` with the mode, Cancel keeps what the computer was.
 */
export function DeepSkyBetaAsk({ busy, onOk, onCancel }: { busy?: boolean; onOk: () => void; onCancel: () => void }) {
  return (
    <div className="confirm" role="alertdialog" aria-label={t('deepsky_beta.title')} data-testid="deepsky-beta-ask">
      <p><BetaBadge /> {t('deepsky_beta.ask')}</p>
      <div className="btnrow end">
        <button type="button" data-testid="deepsky-beta-cancel" onClick={onCancel}>{t('shell.cancel')}</button>
        <button type="button" className="primary" data-testid="deepsky-beta-ok" disabled={busy} onClick={onOk}>{t('deepsky_beta.ok')}</button>
      </div>
    </div>
  )
}
