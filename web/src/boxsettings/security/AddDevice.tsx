import { PairPanel } from '../../access/PairPanel'
import { PhoneBlocked } from '../../components/PhoneBlocked'
import { t } from '../../i18n'
import type { Status } from '../../api'
import type { Nav } from '../registry'

/**
 * Settings > Security > Add a device (`#settings/security/add-device`): the six digits first, the QR code behind "Show code (bright)" at night, the
 * countdown and New code (ADR 0065). A paired device is always a `device`: there is nothing to choose before the code. The person scanning does not
 * have to type the password; the code works once, for five minutes.
 */
export function AddDevicePage({ nav, admin, status }: { nav: Nav; admin: boolean; status: Status | null }) {
  const why = !admin ? t('access.only_admin') : undefined
  return (
    <div data-testid="add-device-page" data-tour="settings-add-device-page">
      <h2 className="subhead">{t('access.add_a_device')}</h2>
      <p className="hint-text">{t('access.add_a_device_what')}</p>
      <fieldset className="settings-fieldset" disabled={!admin} aria-describedby={why ? 'add-why' : undefined}>
        <PhoneBlocked blocked={status?.phone_blocked} />
        {admin && <PairPanel status={status} onSetPassword={() => nav.go()} />}
      </fieldset>
      {why && <p className="hint-text gate-why" id="add-why" role="note">{why}</p>}
      <button type="button" className="wide" onClick={() => nav.go()}>{t('access.done')}</button>
    </div>
  )
}
