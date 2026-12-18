import { Status } from '../api'
import { FocusAssist } from './FocusAssist'
import { FocuserPanel } from './FocuserPanel'
import { Disclosure } from './ui'
import { StarSize, hasStars } from './StarSize'
import { DeviceCard } from './DeviceCard'
import { useDatasheet } from '../datasheet'
import { t } from '../i18n'

/**
 * Focusing, in one place: the focus assist (a score and its history, which works with or without a focuser, for focusing by hand) and, with a
 * focuser connected, the focuser's own controls. The picture stays on top, so the score and the buttons are used while looking at it.
 */
export function FocusTab({ status }: { status: Status | null }) {
  // the unit's own facts in the same card as the camera's and the mount's (model, firmware, position range, backlash, temperature)
  const sheet = useDatasheet('focuser', status, status?.focuser ? `${status.focuser.driver}/${status.focuser.id}` : null)
  return (
    <>
      <Disclosure tour="focus" open title={t('focustab.focus_assist')} summary={status?.focus?.enabled ? t('focustab.score_lucky', { lucky: status.focus.lucky?.toFixed(2) ?? '…' }) : undefined}>
        <FocusAssist status={status} />
      </Disclosure>
      <Disclosure tour="starsize" open={hasStars(status)} title={t('focustab.star_size')} summary={hasStars(status) ? undefined : t('focustab.star_size_needs_stars')}>
        <StarSize status={status} />
      </Disclosure>
      <Disclosure tour="focuser" open title={t('focustab.focuser')} summary={status?.focuser ? t('focustab.position_of_max_step', { position: status.focuser.position, max_step: status.focuser.max_step }) : t('focustab.none_connected')}>
        <FocuserPanel status={status} />
      </Disclosure>
      {status?.focuser && <DeviceCard kind="focuser" data={sheet} />}
    </>
  )
}
