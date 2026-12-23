import type { PanelCtx } from '../../shell/types'
import { useBoxNow, useNightPlan } from '../monitor/data'
import { NightStrip, useNight } from '../plan/Tonight'
import '../plan/timeline.css'
import '../target.css'

/** The night strip on the phone's Glance (the same one strip as Plan, Sequence and Monitor; approved `cohesion/15-phone.html`): read only, drawn once the plan has targets the night places. */
export function PhoneNight({ c }: { c: PanelCtx }) {
  const { doc, check, recording } = useNightPlan(c)
  const [read] = useNight(doc?.night ?? null, recording)
  const now = useBoxNow(c.status)
  if (read.kind !== 'night' || !check?.targets.some((x) => x.start && x.end)) return null
  return <div className="tn ps-night" data-testid="ps-night"><NightStrip n={read.night} check={check} doc={doc} now={now} names still /></div>
}
