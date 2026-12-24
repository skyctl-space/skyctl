// Two nights side by side (mockup 13-one-night): the selected scope's Night, which is the one that is edited, and each other scope's night beside it
// as its own box keeps it. To change the other one, its pane's button makes it the page's scope.
import { t } from '../i18n'
import type { PanelCtx } from '../shell/types'
import { serverTime } from '../timeofday'
import { TargetDisc, targetColour } from '../deepsky/TargetDisc'
import { Night } from '../deepsky/sequence/Night'
import { FilterBadge } from '../deepsky/sequence/TargetPane'
import { endLine, nightLine, startLine } from '../deepsky/sequence/words'
import { hm } from '../deepsky/sequence/model'
import { checkIssues, checkTarget, usePlans } from '../deepsky/plan/api'
import { Issues } from '../deepsky/plan/PlanTargets'
import '../deepsky/sequence/sequence.css'
import '../deepsky/target.css'
import { useFleet, type Box } from './store'
import { scopeOf } from './Card'
import { scopeName } from './scopeName'
import { managed, scopeHref } from './managed'
import { barsOf, darkOf, idOf, isHere, useNights, useOtherScopes, type ScopeNight } from './nights'
import './fleet.css'

function OtherNight({ box, night }: { box: Box; night: ScopeNight | undefined }) {
  const name = scopeOf(box)
  const plan = night?.plan ?? null
  const check = night?.check ?? null
  const dark = darkOf(night)
  const bars = barsOf(night)
  const tot = check?.totals
  const at = (x: number) => (dark ? Math.min(100, Math.max(0, ((x - dark.a) / (dark.b - dark.a)) * 100)) : 0)
  const step = (title: string, line: string) => <div className="night-card night-step scope-step"><b>{title}</b><span>{line}</span></div>
  return (
    <section className="pf scope-night" data-testid="scope-night" data-box={idOf(box)} aria-label={t('fleet.night_of', { name })}>
      <div className="pf-head">
        <h2>{t('fleet.night_of', { name })}</h2>
        <small>{box.peer ? (box.glance?.name ?? box.peer.name) : t('fleet.pane_here')}</small>
      </div>
      <div className="pf-body night">
        {!night ? <p className="hint-text" role="status">{t('sky.loading')}</p> : !plan ? <p className="hint-text">{t('plan.bar.no_plan')}</p> : (
          <>
            <p className="hint-text">{plan.name}{tot ? ` · ${t('seq.night.totals', { count: tot.targets, frames: tot.frames, ...hm(tot.exposure_s) })}` : ''}</p>
            {dark && bars.length > 0 && (
              <div className="fleet-axis scope-strip" aria-hidden="true">
                {bars.map((x) => <b key={`${x.n}-${x.a}`} className="scope-bar" data-colour={targetColour(x.n)} style={{ left: `${at(x.a)}%`, width: `${at(x.b) - at(x.a)}%` }}>{`${x.n} ${x.name}`}</b>)}
              </div>
            )}
            {step(t('seq.tree.start'), startLine(plan, check))}
            {plan.form.targets.map((x, i) => {
              const ct = checkTarget(check, x.id)
              return (
                <div key={x.id} className="night-card night-target" data-off={x.enabled === false ? '' : undefined} data-testid="scope-night-target">
                  <div className="night-target-head">
                    <TargetDisc n={i + 1} /><b className="night-name">{x.object.name}</b>
                    {ct?.start && ct.end && <span className="night-window">{t('plan.list.window', { start: serverTime(ct.start.t_local), end: serverTime(ct.end.t_local) })}</span>}
                  </div>
                  <ul className="night-rows">{(x.blocks ?? []).filter((b) => b.enabled !== false).map((b) => (
                    <li key={b.id} className="scope-row"><FilterBadge name={b.filter ?? ''} /><span>{t('fleet.night_row', { count: String(b.count * (x.rounds ?? 1)), seconds: String(b.exposure_s) })}</span><span className="night-goal">{x.goal_h?.[b.filter] ? t('seq.night.goal', { hours: String(x.goal_h[b.filter]) }) : ''}</span></li>
                  ))}</ul>
                  <Issues issues={checkIssues(check, x.id)} testid="scope-night-issues" />
                </div>
              )
            })}
            {!plan.form.targets.length && <p className="hint-text">{t('seq.tree.no_targets')}</p>}
            {step(t('seq.tree.end'), endLine(plan, check))}
            {step(t('seq.tree.triggers'), nightLine(plan, null))}
          </>
        )}
        <a className="fleet-open" data-testid="scope-night-change" href={scopeHref(box.peer?.box_id ?? null, '#/sequence')}>{t('fleet.change_night', { name })}</a>
      </div>
    </section>
  )
}

export function NightPair({ c }: { c: PanelCtx }) {
  const others = useOtherScopes(true)
  const here = useFleet(true).find(isHere)
  const nights = useNights(others)
  const name = scopeName() ?? (here ? scopeOf(here) : '')
  const plan = usePlans().doc?.name
  return (
    <div className="scope-nights" data-testid="scope-nights">
      <section className="pf scope-night here" data-testid="scope-night-here" aria-label={t('fleet.night_of', { name })}>
        <div className="pf-head"><h2>{t('fleet.night_of', { name })}</h2><small>{managed ? managed.name : t('fleet.pane_here')}{plan ? ` · ${plan}` : ''}</small></div>
        <div className="pf-body"><Night c={c} overlay /></div>
      </section>
      {others.map((b) => <OtherNight key={idOf(b)} box={b} night={nights.get(idOf(b))} />)}
    </div>
  )
}
