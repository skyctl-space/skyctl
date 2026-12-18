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
  const f = status?.focuser ?? null
  const assist = (
    <Disclosure tour="focus" open title={t('focustab.focus_assist')} summary={status?.focus?.enabled ? t('focustab.score_lucky', { lucky: status.focus.lucky?.toFixed(2) ?? '…' }) : undefined}>
      <FocusAssist status={status} />
    </Disclosure>
  )
  const stars = (
    <Disclosure tour="starsize" open={hasStars(status)} title={t('focustab.star_size')} summary={hasStars(status) ? undefined : t('focustab.star_size_needs_stars')}>
      <StarSize status={status} />
    </Disclosure>
  )
  // with a focuser: where it is and its pad first (you turn it while watching the picture, so the rail's Focus card keeps its own pad), then the score,
  // then autofocus, the saved position, go to and the settings; without one: the score, and one closed row that says there is none
  if (f) {
    return (
      <>
        <Disclosure tour="focuser" open title={t('focustab.focuser')} summary={t('focustab.position_of_max_step', { position: f.position, max_step: f.max_step })}>
          <FocuserPanel status={status} part="pad" />
        </Disclosure>
        {assist}
        {stars}
        <Disclosure open title={t('focustab.autofocus_and_position')}>
          <FocuserPanel status={status} part="rest" />
        </Disclosure>
        <DeviceCard kind="focuser" data={sheet} />
      </>
    )
  }
  return (
    <>
      {assist}
      {stars}
      <Disclosure tour="focuser" title={t('focustab.focuser')} summary={t('focustab.none_connected')}>
        <FocuserPanel status={status} />
      </Disclosure>
    </>
  )
}
