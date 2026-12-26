import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import { ColourDownload } from '../../sky/ColourDownload'
import type { StepProps } from '../types'

/**
 * The colour sky picture, on a Mac or a Windows computer that does not have it yet (there is no installer question on a Mac): the control of
 * Settings > Sky, nothing downloads until the person presses it, and the setup goes on either way (the download runs on the server).
 */
export function ColourStep({ status, save, go, progress }: StepProps) {
  const act = useAction()
  const finish = () => act.run(async () => { await save({}, 'done'); go('done') })
  return (
    <>
      <div className="modal-body" data-testid="setup-colour">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.step_colour')}</h3>
        <p className="hint-text">{t('setup.colour_lead')}</p>
        <ColourDownload recording={status.capture.state !== 'idle'} />
        <ErrorLine error={act.err} />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" onClick={() => go('phone')}>{t('setup.back')}</button>
          <span className="grow" />
          <button type="button" className="quiet" data-tour="setup-skip" disabled={act.busy} onClick={finish}>{t('setup.skip')}</button>
          <button type="button" className="primary" data-tour="setup-next" disabled={act.busy} onClick={finish}>{t('setup.next')}</button>
        </div>
      </div>
    </>
  )
}
