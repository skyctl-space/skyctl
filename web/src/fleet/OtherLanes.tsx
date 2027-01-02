// Targets' "your nights" (mockup 12-one-targets): every other scope's night as a lane on the same time axis, with its free time.
import { t } from '../i18n'
import { targetColour } from '../deepsky/TargetDisc'
import { freeOf, longest, type Span } from '../deepsky/targets/data'
import { hours } from '../deepsky/targets/words'
import { scopeOf, stateWord } from './Card'
import { barsOf, darkOf, idOf, type ScopeNight } from './nights'
import type { Box } from './store'

export function OtherLanes({ ax, dark, now, others }: { ax: { a: number; b: number }; dark: Span[]; now: number | null; others: { box: Box; night: ScopeNight | undefined }[] }) {
  const pct = (x: number) => Math.min(Math.max((x - ax.a) / (ax.b - ax.a), 0), 1) * 100
  const at = (s: Span) => ({ left: `${pct(s.a).toFixed(2)}%`, width: `${Math.max(0, pct(s.b) - pct(s.a)).toFixed(2)}%` })
  return <>
    {others.map(({ box, night }) => {
      const theirs = darkOf(night)
      // a plan made for another night has no place on this axis
      const tonight = !theirs || (theirs.a < ax.b && theirs.b > ax.a)
      const bars = tonight ? barsOf(night) : []
      // counted over ITS OWN dark hours (its check's, from its own site: the computers may be in different places), else this night's
      const own: Span[] = theirs ? [theirs] : dark
      const free = tonight && night?.plan ? freeOf(own, bars) : []
      const gap = longest(free)
      const score = box.problem ? stateWord(box) : !night ? t('sky.loading') : !night.plan ? '' : !tonight ? t('fleet.lane_other_night') : gap ? t('targets.free', { time: hours(gap.b - gap.a) }) : own.length ? t('targets.full') : ''
      return (
        <div className="tl-row" key={idOf(box)} data-testid="targets-other-night" data-box={idOf(box)}>
          <span className="tl-name"><b>{t('fleet.night_of', { name: scopeOf(box) })}</b><small>{box.peer ? (box.glance?.name ?? box.peer.name) : t('fleet.pane_here')}{' · '}{night?.plan?.name ?? t('plan.bar.no_plan')}</small></span>
          <span className="tl-track">
            {own.map((d, i) => <i key={i} className="tl-dark" style={at(d)} />)}
            {now != null && now > ax.a && now < ax.b && <i className="tl-now" style={{ left: `${pct(now)}%` }} />}
            {bars.map((x) => <b key={`${x.n}-${x.a}`} className="tl-bar tl-target" data-colour={targetColour(x.n)} style={at(x)} title={x.name}>{`${x.n} ${x.name}`}</b>)}
            {free.map((s, i) => <span key={i} className="tl-bar tl-free" style={at(s)}>{t('targets.free_word')}</span>)}
          </span>
          <span className="tl-score">{score}</span>
        </div>
      )
    })}
  </>
}
