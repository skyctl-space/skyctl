import { useState } from 'react'
import type { Status } from '../../api'
import { isIphone, onPhone, useAuth } from '../../access/auth'
import { PairPanel } from '../../access/PairPanel'
import { Segmented } from '../../components/ui'
import { t } from '../../i18n'
import type { StepProps } from './Password'

/**
 * Wizard step 5 of 5, "Put it on your phone" (S5, A4, D2). Setup on a phone: this phone is connected, here is how to add the page to the Home Screen
 * (three steps for each of iPhone and Android) and a way to connect another phone. Setup on a computer: the pairing code and QR code at once, with the
 * Home Screen steps beside them. The words of the steps follow the current Safari and Chrome and are checked by the owner on real phones.
 */
export function PhoneStep({ onNext, onBack, status, boxName }: StepProps & { status?: Status | null; boxName: string }) {
  const { me, open } = useAuth()
  const phone = onPhone()
  const [kind, setKind] = useState<'iphone' | 'android'>(isIphone() ? 'iphone' : 'android')
  const [another, setAnother] = useState(false)
  const steps = kind === 'iphone'
    ? [t('access.home_iphone_1'), t('access.home_iphone_2'), t('access.home_iphone_3')]
    : [t('access.home_android_1'), t('access.home_android_2'), t('access.home_android_3')]
  return (
    <div data-testid="setup-phone" data-tour="setup-phone">
      <h2>{t('access.phone_title')}</h2>
      {phone && (
        <p className="setup-result" role="status" data-testid="phone-connected">
          {t('access.phone_connected', { box_name: boxName })}{me && !open ? ` · ${me.role === 'admin' ? t('access.role_admin') : t('access.role_device')}` : ''}
        </p>
      )}
      <h3 className="modal-sub">{t('access.home_title')}</h3>
      <Segmented label={t('access.home_which')} value={kind} onChange={setKind} options={[{ id: 'iphone', label: t('access.home_iphone') }, { id: 'android', label: t('access.home_android') }]} />
      <ol className="home-steps" data-testid="home-steps">{steps.map((s) => <li key={s}>{s}</li>)}</ol>
      {kind === 'iphone' && <p className="hint-text">{t('access.home_safari_hint', { host: window.location.host })}</p>}
      {phone && !another && <button type="button" className="wide" data-testid="connect-another" onClick={() => setAnother(true)}>{t('access.pair_another_phone')}</button>}
      {(!phone || another) && <PairPanel status={status} large={!phone} onSetPassword={onBack} />}
      <div className="btnrow end">
        <button type="button" onClick={onBack}>{t('access.back')}</button>
        <span className="btnrow tight">
          {!phone && <button type="button" data-tour="setup-skip" onClick={onNext}>{t('access.skip_later')}</button>}
          <button type="button" className="primary" data-tour="setup-next" onClick={onNext}>{t('access.finish')}</button>
        </span>
      </div>
    </div>
  )
}
