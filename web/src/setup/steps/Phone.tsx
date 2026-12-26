import { useState } from 'react'
import { isIphone, onPhone, useAuth } from '../../access/auth'
import { PairPanel } from '../../access/PairPanel'
import { Segmented, useAction, ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { PhoneBlocked } from '../../components/PhoneBlocked'
import { isLoopback, onDesktop } from '../../platform'
import type { StepProps } from '../types'

/**
 * Wizard step 5 of 5, "Put it on your phone" (S5, A4, D2). Setup on a phone: this phone is connected, here is how to add the page to the Home Screen
 * (three steps for each of iPhone and Android) and a way to connect another phone. Setup on a computer: the pairing code and QR code at once, with the
 * Home Screen steps beside them. The words of the steps follow the current Safari and Chrome and are checked by the owner on real phones.
 */
export function PhoneStep({ status, box, save, go, progress, offerColour }: StepProps) {
  const { me, open } = useAuth()
  const phone = onPhone()
  const [kind, setKind] = useState<'iphone' | 'android'>(isIphone() ? 'iphone' : 'android')
  const [another, setAnother] = useState(false)
  const act = useAction()
  const boxName = status.box?.name ?? ''
  // the Windows app's window is `localhost`, which a phone cannot open: its number on the network instead
  const phoneHost = onDesktop(status) && isLoopback(window.location.hostname) && box?.addresses[0] ? new URL(box.addresses[0]).host : window.location.host
  const steps = kind === 'iphone'
    ? [t('access.home_iphone_1'), t('access.home_iphone_2'), t('access.home_iphone_3')]
    : [t('access.home_android_1'), t('access.home_android_2'), t('access.home_android_3')]
  // the box says done at the last step: the colour picture's, where this computer offers it
  const finish = () => (offerColour ? go('colour') : act.run(async () => { await save({}, 'done'); go('done') }))
  return (
    <>
      <div className="modal-body" data-testid="setup-phone">
        {progress}
        <h3 className="wiz-h" tabIndex={-1} data-wiz-heading>{t('access.phone_title')}</h3>
        {phone && (
          <p className="setup-result" role="status" data-testid="phone-connected">
            {t('access.phone_connected', { box_name: boxName })}{me && !open ? ` · ${me.role === 'admin' ? t('access.role_admin') : t('access.role_device')}` : ''}
          </p>
        )}
        <PhoneBlocked blocked={status.phone_blocked} />
        <h4 className="wiz-sub">{t('access.home_title')}</h4>
        <Segmented label={t('access.home_which')} value={kind} onChange={setKind} options={[{ id: 'iphone', label: t('access.home_iphone') }, { id: 'android', label: t('access.home_android') }]} />
        <ol className="home-steps" data-testid="home-steps">{steps.map((s) => <li key={s}>{s}</li>)}</ol>
        {kind === 'iphone' && <p className="hint-text">{t('access.home_safari_hint', { host: phoneHost })}</p>}
        {phone && !another && <button type="button" className="wide" data-testid="connect-another" onClick={() => setAnother(true)}>{t('access.pair_another_phone')}</button>}
        {(!phone || another) && <PairPanel status={status} large={!phone} onSetPassword={() => go('password')} />}
        <ErrorLine error={act.err} />
      </div>
      <div className="modal-foot">
        <div className="btnrow">
          <button type="button" onClick={() => go('password')}>{t('setup.back')}</button>
          <span className="grow" />
          {!phone && <button type="button" className="quiet" data-tour="setup-skip" disabled={act.busy} onClick={finish}>{t('access.skip_later')}</button>}
          <button type="button" className="primary" data-tour="setup-next" disabled={act.busy} onClick={finish}>{offerColour ? t('setup.next') : t('access.finish')}</button>
        </div>
      </div>
    </>
  )
}
