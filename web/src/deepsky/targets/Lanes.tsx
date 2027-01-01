import { t } from '../../i18n'
import { TargetDisc, targetColour } from '../TargetDisc'
import { clock, kindWord } from '../../sky/skyCard'
import type { ObjectAnswer, TonightRow } from '../../sky/skyApi'
import type { Night } from '../plan/Tonight'
import type { CheckDoc, PlanDoc } from '../plan/api'
import { longest, overlap, spansAbove, type Span } from './data'
import { hours } from './words'
import { openSettings } from '../../boxsettings/route'
import { altAz, stretchName, type Point } from '../limits/horizon'
import { useSite } from '../limits/site'
import { OtherLanes } from '../../fleet/OtherLanes'
import type { ScopeNight } from '../../fleet/nights'
import type { Box } from '../../fleet/store'
import '../limits/limits.css'

/** The list of Targets: tonight on one time axis. Your night with its free time, the Moon, then the candidates, each drawn as its hours above the lowest altitude. */
export interface Candidate { id: string; name: string; kind: string; row?: TonightRow }

export interface Axis { a: number; b: number }
const pct = (x: number, ax: Axis) => Math.min(Math.max((x - ax.a) / (ax.b - ax.a), 0), 1) * 100
const box = (s: Span, ax: Axis) => ({ left: `${pct(s.a, ax).toFixed(2)}%`, width: `${Math.max(0, pct(s.b, ax) - pct(s.a, ax)).toFixed(2)}%` })
const moonBright = (n: Night) => n.moon.illuminated > 0.5
export const moonSpans = (n: Night): Span[] => n.moon.up.map((m) => ({ a: m.start.t, b: m.end.t }))

/** Hour marks on whole hours of the box's clock, every two hours; a mark too near an end is left out so labels never overlap. */
function Ticks({ ax, tz }: { ax: Axis; tz?: string }) {
  const step = 7200
  const out: number[] = []
  const span = ax.b - ax.a
  for (let x = Math.ceil(ax.a / 3600) * 3600; x <= ax.b; x += 3600) {
    if (out.length === 0 ? (x - ax.a) / span > 0.04 : x - out[out.length - 1] >= step) if ((ax.b - x) / span > 0.04) out.push(x)
  }
  return <div className="tl-ticks" aria-hidden="true">{out.map((x) => <span key={x} style={{ left: `${pct(x, ax)}%` }}>{clock(x, tz)}</span>)}</div>
}

function Ground({ ax, dark, now }: { ax: Axis; dark: Span[]; now: number | null }) {
  return <>
    {dark.map((d, i) => <i key={i} className="tl-dark" style={box(d, ax)} />)}
    {now != null && now > ax.a && now < ax.b && <i className="tl-now" style={{ left: `${pct(now, ax)}%` }} />}
  </>
}

export function Lanes({ sky, ax, night, dark, now, tz, doc, check, free, list, cards, minAlt, selected, onPick, horizon, scope, others }: {
  /** the sky the ranking used ("suburb"), null when the site's darkness is not set */
  sky?: string | null
  ax: Axis; night: Night | null; dark: Span[]; now: number | null; tz?: string; doc: PlanDoc | null; check: CheckDoc | null; free: Span[]
  list: Candidate[]; cards: Map<string, ObjectAnswer>; minAlt: number | null; selected: string | null; onPick: (id: string) => void; horizon: Point[]
  /** several scopes (ADR 0093): this night's scope, and each other one's night on the same axis */
  scope: string | null; others: { box: Box; night: ScopeNight | undefined }[]
}) {
  const site = useSite()
  const named = [...new Set(horizon.map((p) => p.name).filter(Boolean))].join(', ')
  const placed = (check?.targets ?? []).filter((c) => c.start && c.end)
  const gap = longest(free)
  const nameOf = (id: string) => doc?.form.targets.find((x) => x.id === id)?.object.name ?? ''
  const up = night ? moonSpans(night) : []
  return (
    <div className="tl" data-testid="targets-lanes">
      {horizon.length > 0 && (
        <p className="tl-key" data-testid="targets-key">
          <span><i className="tl-usable" style={{ background: 'var(--muted)' }} />{t('limits.key_above', { alt: String(Math.round(minAlt ?? 30)) })}</span>
          <span><i className="tl-hz" />{t('limits.key_horizon')}</span>
          <span><i className="tl-washed" />{t('limits.key_moon')}</span>
          <span className="tl-key-at">{named ? t('limits.key_named', { list: named }) : t('limits.key_yours')} <button type="button" className="linklike" onClick={() => openSettings('site')}>{t('limits.settings_word')}</button></span>
        </p>
      )}
      <div className="tl-row tl-head"><span /><Ticks ax={ax} tz={tz} /><span /></div>
      <div className="tl-row" data-testid="targets-your-night">
        <span className="tl-name"><b>{scope ? t('fleet.night_of', { name: scope }) : t('targets.your_night')}</b><small>{doc?.name ?? t('plan.bar.no_plan')}</small></span>
        <span className="tl-track">
          <Ground ax={ax} dark={dark} now={now} />
          {placed.map((c) => <b key={c.id} className="tl-bar tl-target" data-colour={targetColour(c.number)} style={box({ a: c.start!.t, b: c.end!.t }, ax)} title={nameOf(c.id)}>{`${c.number} ${nameOf(c.id)}`}</b>)}
          {free.map((s, i) => <span key={i} className="tl-bar tl-free" data-testid="targets-free" style={box(s, ax)}>{t('targets.free_word')}</span>)}
        </span>
        <span className="tl-score" data-testid="targets-free-time">{gap ? t('targets.free', { time: hours(gap.b - gap.a) }) : dark.length ? t('targets.full') : ''}</span>
      </div>
      <OtherLanes ax={ax} dark={dark} now={now} others={others} />
      {night && (
        <div className="tl-row">
          <span className="tl-name"><b>{t('targets.moon')}</b><small>{t('targets.moon_lit', { pct: String(Math.round(night.moon.illuminated * 100)) })}</small></span>
          <span className="tl-track"><Ground ax={ax} dark={dark} now={now} />{up.map((s, i) => <i key={i} className="tl-bar tl-moon" style={box(s, ax)} />)}</span>
          <span className="tl-score" />
        </div>
      )}
      <ul className="tl-list" data-testid="targets-rows">
        {list.map((c) => {
          const a = cards.get(c.id)
          const v = a?.visibility ?? null
          const limit = minAlt ?? v?.limit_deg ?? 30
          const above = spansAbove(v?.curve, limit)
          const inDark = overlap(above, dark)
          // what the ground takes of the hours above the lowest altitude: in the dark, above without the horizon and not with it
          const bare = spansAbove(v?.curve?.map(([at, alt]) => [at, alt] as [number, number]), limit)
          const hidden = horizon.length ? overlap(bare, dark).flatMap((s) => above.reduce((left, a) => left.flatMap((f) => (a.b <= f.a || a.a >= f.b ? [f] : [{ a: f.a, b: a.a }, { a: a.b, b: f.b }].filter((q) => q.b > q.a))), [s])).filter((s) => s.b - s.a >= 600) : []
          const stretch = (at: number) => {
            const ra = a?.object.ra_hours, dec = a?.object.dec_deg
            return (site && typeof ra === 'number' && typeof dec === 'number' ? stretchName(horizon, altAz(ra, dec, site.latitude, site.longitude, at).az) : null) ?? t('limits.horizon_word')
          }
          const sep = v?.moon.separation_deg ?? c.row?.moon_separation_deg ?? null
          const near = !!night && moonBright(night) && sep != null && sep < 40
          const fits = gap ? longest(overlap(above, [gap])) : null
          const end = longest(inDark)
          const lastDark = dark.length ? dark[dark.length - 1].b : null
          const before = end ? hidden.find((s) => s.b <= end.a + 60) : null
          const after = end ? hidden.find((s) => s.a >= end.b - 60) : null
          // a row the sky pushed down says so, in amber (#1391): the Moon's own words come first
          const faint = !!sky && (c.row?.sky_penalty ?? 0) > 0.5
          const score = !v ? '' : fits && fits.b - fits.a >= 1800 && !near && !faint ? t('targets.fits', { time: hours(fits.b - fits.a) })
            : near ? t('targets.moon_sep', { sep: String(Math.round(sep!)) })
              : faint ? t('targets.faint_sky', { sky: sky! })
              : before ? t('limits.score_until', { stretch: stretch(before.a), time: clock(before.b, tz) })
              : after ? t('limits.score_at', { stretch: stretch(after.a), time: clock(after.a, tz) })
              : !end ? t('targets.not_tonight')
                : lastDark != null && end.b < lastDark - 1800 ? t('targets.ends', { time: clock(end.b, tz) }) : hours(end.b - end.a)
          const tone = score && fits && fits.b - fits.a >= 1800 && !near && !faint ? 'ok' : near || faint ? 'warn' : ''
          const n = doc ? doc.form.targets.findIndex((x) => x.object.id === c.id) + 1 : 0
          return (
            <li key={c.id}>
              <button type="button" className="tl-row tl-pick" aria-pressed={selected === c.id} data-testid="targets-row" data-id={c.id} onClick={() => onPick(c.id)}>
                <span className="tl-name"><b>{n > 0 && <TargetDisc n={n} hidden />}{c.name}</b><small>{kindWord(c.kind)}</small></span>
                <span className="tl-track">
                  <Ground ax={ax} dark={dark} now={now} />
                  {above.map((s, i) => <i key={i} className="tl-bar tl-up" style={box(s, ax)} />)}
                  {inDark.map((s, i) => <i key={i} className="tl-bar tl-usable" style={box(s, ax)} />)}
                  {hidden.map((s, i) => <i key={`h${i}`} className="tl-bar tl-hz" data-testid="targets-hidden" style={box(s, ax)} />)}
                  {near && overlap(inDark, up).map((s, i) => <i key={i} className="tl-bar tl-washed" style={box(s, ax)} />)}
                </span>
                <span className={`tl-score${tone ? ` ${tone}` : ''}`} data-testid="targets-score">{score}</span>
              </button>
            </li>
          )
        })}
      </ul>
    </div>
  )
}
