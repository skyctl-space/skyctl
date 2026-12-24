import type { LaneCalibration, Status } from '../api'
import { APPLIED, msText } from '../laneDarks'
import { t } from '../i18n'

/** What the latest stack of each lane got from the library: one row per lane. */
export function LaneStacks({ status }: { status: Status }) {
  const lanes = status.calibration?.lanes ?? []
  if (!lanes.length) return null
  return (
    <div data-testid="lane-stacks">
      <h3 className="cell-group-title">{t('lanedarks.stacks')}</h3>
      <ul className="lane-darks">
        {lanes.map((l) => {
          const bad = !!(l.dark.problem || l.flat.problem)
          return (
            <li key={l.lane ?? ''} data-state={bad ? 'warn' : 'ok'}>
              <span className="lane-name">{l.lane ?? t('lanedarks.recording')}</span>
              <span className={`lane-val${bad ? ' warn' : ''}`}>{got(l)}</span>
              {l.dark.match === 'short' && l.dark.exposure_us != null && <span className="lane-why">{t('lanedarks.why_short', { used: msText(l.dark.exposure_us), wanted: msText(l.exposure_us ?? 0) })}</span>}
            </li>
          )
        })}
      </ul>
    </div>
  )
}

const got = (l: LaneCalibration): string => {
  const dark = APPLIED.includes(l.dark.match), flat = APPLIED.includes(l.flat.match)
  return t(dark && flat ? 'lanedarks.got_both' : dark ? 'lanedarks.got_dark' : flat ? 'lanedarks.got_flat' : 'lanedarks.got_none')
}
