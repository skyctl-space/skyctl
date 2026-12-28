import { Status } from '../api'
import { FocusAssist } from './FocusAssist'
import { FocuserPanel } from './FocuserPanel'
import { FocusOps, fineRange } from './FocusOps'
import { AutofocusSetup, RefocusSetup } from './FocusSetup'
import { Disclosure } from './ui'
import { StarSize, hasStars } from './StarSize'
import { DeviceCard } from './DeviceCard'
import { CollimationRow } from './Collimation'
import { useDatasheet } from '../datasheet'
import { t } from '../i18n'

/**
 * Focusing, in one place. With a focuser: where it is and whether it is in focus, the pad, the score, Find focus and Refocus (ADR 0078: what you do
 * while looking at the picture first), then the Setup rows, closed. Without one: the focus assist (a score and its history, for focusing by hand)
 * and one closed row that says there is none and connects one.
 */
export function FocusTab({ status, openFlip }: { status: Status | null; /** opens Aim, Meridian flip (where Focus after the flip is set) */ openFlip?: () => void }) {
  // the unit's own facts in the same card as the camera's and the mount's (model, firmware, position range, backlash, temperature)
  const sheet = useDatasheet('focuser', status, status?.focuser ? `${status.focuser.driver}/${status.focuser.id}` : null)
  const f = status?.focuser ?? null
  // while it runs, collimation leads the tab (what the person does now); idle it is a closed row under the focus controls
  const running = !!status?.collimation
  const coll = <CollimationRow status={status} />
  const stars = (
    <Disclosure tour="starsize" open={hasStars(status)} title={t('focustab.star_size')} summary={hasStars(status) ? undefined : t('focustab.star_size_needs_stars')}>
      <StarSize status={status} />
    </Disclosure>
  )
  if (f && status) {
    const r = f.ranges
    return (
      <>
        {running && coll}
        <FocusOps status={status} />
        {!running && coll}
        <h3 className="grp" data-tour="focus-setup">{t('focustab.setup')}</h3>
        <Disclosure title={t('focustab.autofocus_row')} summary={r ? t('focustab.autofocus_row_sum', { find: r.find, fine: fineRange(r.find), refocus: r.refocus }) : undefined}>
          <AutofocusSetup status={status} openFlip={openFlip} />
        </Disclosure>
        {f.refocus && (
          <Disclosure title={t('focustab.rf_row')} summary={!f.refocus.enabled ? t('focustab.rf_row_off') : f.refocus.trigger === 'softer' ? t('focustab.rf_row_softer', { pct: f.refocus.softer_pct }) : t('focustab.rf_row_interval', { min: f.refocus.interval_min })}>
            <RefocusSetup status={status} />
          </Disclosure>
        )}
        <Disclosure title={t('focustab.saved_position')} summary={f.setup ? (f.setup_position != null ? t('focustab.saved_sum', { setup: f.setup, position: f.setup_position }) : t('focustab.saved_none', { setup: f.setup })) : t('focustab.saved_no_setup')}>
          <FocuserPanel status={status} part="saved" />
        </Disclosure>
        <Disclosure title={t('focustab.focuser')} summary={t('focuserpanel.maximum_max_step_backlash_backlash', { max_step: f.max_step, backlash: f.backlash, reverse: f.reverse ? t('focuserpanel.reversed') : '', beep: f.beep ? '' : t('focuserpanel.quiet') })}>
          <FocuserPanel status={status} part="device" />
          <DeviceCard kind="focuser" data={sheet} />
        </Disclosure>
        {stars}
      </>
    )
  }
  return (
    <>
      {running && coll}
      <Disclosure tour="focus" open title={t('focustab.focus_assist')} summary={status?.focus?.enabled ? t('focustab.score_lucky', { lucky: status.focus.lucky?.toFixed(2) ?? '…' }) : undefined}>
        <FocusAssist status={status} />
      </Disclosure>
      {stars}
      {!running && coll}
      <Disclosure tour="focuser" title={t('focustab.focuser')} summary={t('focustab.none_connected')}>
        <FocuserPanel status={status} />
      </Disclosure>
    </>
  )
}
