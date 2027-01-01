import { useState } from 'react'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { api } from '../../api'
import { isSun, profileOf } from '../../profile'
import { BetaBadge } from '../../fleet/Beta'
import { betaAsked, DeepSkyBetaAsk } from '../../boxsettings/DeepSkyBetaAsk'
import type { StepProps } from '../types'

/** S2: what you image. Two cards; Deep sky is Beta, and the first time it is chosen on a computer it is asked once (the answer stays on the computer). */
export function Mode({ status, box, save, go, progress }: StepProps) {
  const [mode, setMode] = useState(box?.mode ?? 'solar')
  const [ask, setAsk] = useState(false)
  const { err, busy, run } = useAction()
  // a computer that is already on Deep sky (or has accepted the notice) is not asked again
  const asked = betaAsked(status) || !!box?.deepsky_beta_ack || box?.mode === 'deepsky'
  const next = (ack: boolean) => run(async () => {
    await save(ack ? { mode, deepsky_beta_ack: true } : { mode }, 'location')
    // the person chose Deep sky here: that is their own choice of what they image (ADR 0087), so a box still on a Sun profile takes the Deep sky profile; a Moon, Planet or Other profile they chose is left alone
    if (mode === 'deepsky' && isSun(profileOf(status))) await api('PUT', '/profile', { id: 'deep_sky' })
    go('location')
  })
  return (
    <>
      <div className="modal-body" data-testid="setup-mode">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.mode_title')}</h3>
        <p className="hint-text">{t('setup.mode_lead')}</p>
        <div role="radiogroup" aria-label={t('setup.mode_title')} className="mode-cards">
          {([['solar', 'settings.mode_solar', 'setup.mode_solar_card'], ['deepsky', 'setup.mode_deepsky', 'setup.mode_deepsky_card']] as const).map(([id, name, what]) => (
            <button key={id} type="button" role="radio" aria-checked={mode === id} className={mode === id ? 'mode-card on' : 'mode-card'} onClick={() => { setMode(id); setAsk(false) }}>
              <b>{t(name)}{id === 'deepsky' && <> <BetaBadge /></>}</b><span>{t(what)}</span>
            </button>
          ))}
        </div>
        <p className="hint-text">{t('setup.mode_later')}</p>
        {ask && <DeepSkyBetaAsk busy={busy} onOk={() => { void next(true) }} onCancel={() => { setAsk(false); setMode('solar') }} />}
        <ErrorLine error={err} />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" onClick={() => go('name')}>{t('setup.back')}</button>
          <span className="grow" />
          <button type="button" className="primary" data-tour="setup-next" disabled={busy || ask} onClick={() => { if (mode === 'deepsky' && !asked) setAsk(true); else void next(false) }}>{t('setup.next')}</button>
        </div>
      </div>
    </>
  )
}
