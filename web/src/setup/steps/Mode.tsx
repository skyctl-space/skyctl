import { useState } from 'react'
import { ErrorLine, Segmented, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { api } from '../../api'
import { isSun, profileOf } from '../../profile'
import type { StepProps } from '../types'

/** The project page that lists every release: where a person finds out that Deep sky has arrived (no account, nothing collected). */
export const RELEASES_URL = 'https://github.com/skyctl-space/skyctl/releases'

/** S2: what you image. Two cards where the box offers Deep sky; else Deep sky is shown, greyed, with its reason (ADR 0021, 0061). */
export function Mode({ status, box, save, go, progress }: StepProps) {
  const [mode, setMode] = useState(box?.mode ?? 'solar')
  const { err, busy, run } = useAction()
  return (
    <>
      <div className="modal-body" data-testid="setup-mode">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.mode_title')}</h3>
        <p className="hint-text">{t('setup.mode_lead')}</p>
        {status.deepsky ? (
          <>
            <div role="radiogroup" aria-label={t('setup.mode_title')} className="mode-cards">
              {([['solar', 'settings.mode_solar', 'setup.mode_solar_card'], ['deepsky', 'setup.mode_deepsky', 'setup.mode_deepsky_card']] as const).map(([id, name, what]) => (
                <button key={id} type="button" role="radio" aria-checked={mode === id} className={mode === id ? 'mode-card on' : 'mode-card'} onClick={() => setMode(id)}>
                  <b>{t(name)}</b><span>{t(what)}</span>
                </button>
              ))}
            </div>
            <p className="hint-text">{t('setup.mode_later')}</p>
          </>
        ) : (
          <>
            <Segmented value={mode} onChange={setMode} label={t('setup.mode_title')}
              options={[
                { id: 'solar', label: t('settings.mode_solar') },
                { id: 'deepsky', label: t('setup.mode_deepsky'), off: t('setup.mode_deepsky_off') },
              ]} />
            <p>{t('setup.mode_solar_what')}</p>
            <p className="hint-text">{t('setup.mode_deepsky_what')}</p>
            <h4 className="wiz-sub">{t('setup.mode_when')}</h4>
            <p className="hint-text">{t('setup.mode_when_hint')}</p>
            <a className="wiz-link" href={RELEASES_URL} target="_blank" rel="noopener noreferrer">{t('setup.mode_project_page')}</a>
            <p className="hint-text">{t('setup.mode_later')}</p>
          </>
        )}
        <ErrorLine error={err} />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" onClick={() => go('name')}>{t('setup.back')}</button>
          <span className="grow" />
          <button type="button" className="primary" data-tour="setup-next" disabled={busy} onClick={() => run(async () => { await save({ mode }, 'location')
            // the person chose Deep sky here: that is their own choice of what they image (ADR 0087), so a box still on a Sun profile takes the Deep sky profile; a Moon, Planet or Other profile they chose is left alone
            if (mode === 'deepsky' && status.deepsky && isSun(profileOf(status))) await api('PUT', '/profile', { id: 'deep_sky' })
            go('location') })}>{t('setup.next')}</button>
        </div>
      </div>
    </>
  )
}
