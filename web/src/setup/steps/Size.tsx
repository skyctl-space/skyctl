import { SizePicker } from '../../components/SizePicker'
import { t } from '../../i18n'
import type { StepProps } from '../types'

/** S1 (device only): how big the controls are on THIS device. Automatic is preselected; the whole sheet changes size as soon as a choice is made (size.ts). */
export function SizeStep({ go, progress }: StepProps) {
  return (
    <>
      <div className="modal-body" data-testid="setup-size">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('setup.size_title')}</h3>
        <p className="hint-text">{t('setup.size_lead')}</p>
        <SizePicker preview />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" onClick={() => go('welcome')}>{t('setup.back')}</button>
          <span className="grow" />
          <button type="button" className="primary" onClick={() => go('name')}>{t('setup.next')}</button>
        </div>
      </div>
    </>
  )
}
