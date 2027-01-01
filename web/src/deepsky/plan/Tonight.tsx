import { panelParts } from '../mosaic/model'
import { useCallback, useEffect, useState } from 'react'
import { t, tr } from '../../i18n'
import { TargetDisc, targetColour } from '../TargetDisc'
import { setSelection, useSelection } from '../../shell/selection'
import type { PanelCtx } from '../../shell/types'
import { serverTime } from '../../timeofday'
import { selectTarget, startPlans, useCheck, usePlans, type CheckDoc, type PlanDoc } from './api'
import { toneGradient, type Samples, type Tone } from '../../sky/stripModel'
import '../../sky/skystrip.css'
import './timeline.css'

/**
 * `ds.tonight`, the Tonight timeline (docs/project/deep-sky/panels.md): the night on one horizontal axis, from the sunset to the sunrise: the twilights and the dark,
 * the Moon, and the plan's targets as the dry run placed them, with the flip. It is read only and moves nothing. The sky's part (the twilights, the dark, the Moon)
 * is `GET /api/sky/night`; the targets and the flip are the plan's check (`GET /api/plans/{id}/check`, `plannight.rs`), so the dry run and this timeline are one
 * model night and never two. A row of a target selects it (the map's Target tab shows it, as the Plan list's rows do).
 */
interface At { t: number; t_local: string }
interface Span { start: At; end: At }
interface Limit { state: 'crosses' | 'always_above' | 'never_rises'; dusk: At | null; dawn: At | null }
export interface Night {
  date: string; window: Span
  twilight: { sunset: Limit; civil: Limit; nautical: Limit; astronomical: Limit }
  dark: Span[]
  moon: { illuminated: number; phase: string; waxing: boolean; up: Span[] }
  /** the Sun's, the Moon's (and a target's) altitude every ten minutes from the date's local noon */
  samples?: Samples
}
const SKY: Record<Tone, string> = { day: 'var(--sky-day)', civil: 'var(--sky-civil)', nautical: 'var(--sky-naut)', astro: 'var(--sky-astro)', dark: 'var(--sky-dark)' }
export interface Gap { from: number; to: number; label: string }
type Read = { kind: 'loading' } | { kind: 'night'; night: Night } | { kind: 'nosite' } | { kind: 'failed'; text: string }

/** The night of `date` (`null`: tonight), read again when the date or `recording` changes (a recording lets only an answer the box already has through). */
export function useNight(date: string | null, recording: boolean): [Read, () => void] {
  const [read, setRead] = useState<Read>({ kind: 'loading' })
  const [again, setAgain] = useState(0)
  useEffect(() => {
    let live = true
    setRead((r) => (r.kind === 'night' ? r : { kind: 'loading' }))
    void (async () => {
      let r: Response
      try { r = await fetch('/api/sky/night' + (date ? `?date=${encodeURIComponent(date)}` : '')) } catch { if (live) setRead({ kind: 'failed', text: t('plan.tonight.failed') }); return }
      const j = (await r.json().catch(() => ({}))) as Record<string, unknown>
      if (!live) return
      if (r.ok && j.site === null) setRead({ kind: 'nosite' })
      else if (r.ok) setRead({ kind: 'night', night: j as unknown as Night })
      else setRead({ kind: 'failed', text: tr(typeof j.key === 'string' ? j.key : '', (j.params as Record<string, string> | undefined) ?? null, typeof j.error === 'string' ? j.error : t('plan.tonight.failed')) })
    })()
    return () => { live = false }
  }, [date, recording, again])
  return [read, useCallback(() => setAgain((n) => n + 1), [])]
}

const pct = (x: number, a: number, b: number) => `${(Math.min(Math.max((x - a) / (b - a), 0), 1) * 100).toFixed(2)}%`
const minutesOf = (hhmm: string) => { const [h, m] = hhmm.split(':').map(Number); return h * 60 + m }

/** The axis: from a quarter hour before the sunset to a quarter hour after the sunrise (the whole 24 hours where the Sun does not set or rise). */
export function axisOf(n: Night): [number, number] {
  const s = n.twilight.sunset
  const a = s.dusk ? s.dusk.t - 900 : n.window.start.t
  const b = s.dawn ? s.dawn.t + 900 : n.window.end.t
  return [a, Math.max(b, a + 3600)]
}

/** The hour marks, every three hours of the box's local clock, from the one pair (instant, local time) the server gave. */
function ticks(n: Night, a: number, b: number): { t: number; text: string; midnight: boolean }[] {
  const ref = n.window.start
  const local = (x: number) => (((minutesOf(ref.t_local) + (x - ref.t) / 60) % 1440) + 1440) % 1440
  const out: { t: number; text: string; midnight: boolean }[] = []
  for (let x = Math.ceil(a / 600) * 600; x <= b; x += 600) {
    const m = Math.round(local(x))
    if (m % 180 === 0) out.push({ t: x, text: serverTime(`${String(Math.floor(m / 60)).padStart(2, '0')}:00`), midnight: m === 0 })
  }
  return out
}

function Axis({ n, check, doc, a, b, now }: { n: Night; check: CheckDoc | null; doc: PlanDoc | null; a: number; b: number; now: number }) {
  const [sel] = useSelection('plan')
  const x = (s: number) => pct(s, a, b)
  const levels = (['sunset', 'civil', 'nautical', 'astronomical'] as const).map((k) => [k, n.twilight[k]] as const)
  const placed = (check?.targets ?? []).filter((c) => c.start && c.end)
  const flips = (check?.timeline ?? []).filter((l) => l.kind === 'flip')
  const name = (id: string) => doc?.form.targets.find((x2) => x2.id === id)?.object.name ?? ''
  const pick = (id: string) => { selectTarget(id); const o = doc?.form.targets.find((x2) => x2.id === id)?.object.id; if (o) setSelection('plan', o) }
  return (
    <div className="tn-axis" data-testid="tn-axis" role="img" aria-label={t('plan.tonight.axis')}>
      <div className="tn-row tn-sky" data-testid="tn-sky">
        {levels.map(([k, l]) => {
          // the Sun is below this limit from its dusk to its dawn; where it never rises that is the whole axis, where it never sets there is none
          if (l.state === 'always_above') return null
          const from = l.state === 'never_rises' ? a : l.dusk?.t ?? a, to = l.state === 'never_rises' ? b : l.dawn?.t ?? b
          return <span key={k} className={`tn-tw tn-tw-${k}`} data-level={k} style={{ left: x(from), width: `calc(${x(to)} - ${x(from)})` }} />
        })}
        {n.dark.map((d, i) => <span key={i} className="tn-dark" data-testid="tn-dark" style={{ left: x(d.start.t), width: `calc(${x(d.end.t)} - ${x(d.start.t)})` }} />)}
      </div>
      <div className="tn-row tn-moon" data-testid="tn-moon">
        {n.moon.up.map((m, i) => <span key={i} className="tn-moon-up" style={{ left: x(m.start.t), width: `calc(${x(m.end.t)} - ${x(m.start.t)})`, opacity: 0.35 + 0.65 * n.moon.illuminated }} />)}
      </div>
      {placed.map((c) => (
        <div key={c.id} className="tn-row tn-lane" data-testid="tn-lane" data-target={c.id}>
          <button type="button" className="tn-bar" data-colour={targetColour(c.number)} aria-current={sel !== null && doc?.form.targets.find((x2) => x2.id === c.id)?.object.id === sel ? 'true' : undefined}
            aria-label={t('plan.tonight.bar', { n: String(c.number), target: name(c.id), start: serverTime(c.start!.t_local), end: serverTime(c.end!.t_local) })}
            style={{ left: x(c.start!.t), width: `calc(${x(c.end!.t)} - ${x(c.start!.t)})` }} onClick={() => pick(c.id)}>{c.number}</button>
          {flips.filter((l) => l.target_id === c.id).map((l, i) => <span key={i} className="tn-flip" data-testid="tn-flip" style={{ left: x(l.t) }} />)}
        </div>
      ))}
      {now >= a && now <= b && <span className="tn-now" data-testid="tn-now" style={{ left: x(now) }} />}
      <div className="tn-ticks" aria-hidden="true">
        {ticks(n, a, b).map((k) => <span key={k.t} style={{ left: x(k.t) }}>{k.text}</span>)}
      </div>
    </div>
  )
}

/**
 * The night strip (one component, approved visual design of 2026-12-22): dark to dawn as a gradient, the targets as numbered bars in their colours, the flip as a
 * dotted amber mark, the Moon as a thin line, a white line for now, the autofocus runs as ticks, and the hours at the ends and at midnight. Used by the Monitor's
 * Tonight card, the Plan tab and the Night.
 */
export function NightStrip({ n, check, doc, now, names, still, gaps }: { n: Night; check: CheckDoc | null; doc: PlanDoc | null; now: number; /** the bars name their target (the Monitor's card); the Plan's short strip has the numbers only */ names?: boolean; /** nothing on it can be pressed (the phone, which only reads) */ still?: boolean; /** the Night's waits, drawn as dashed gaps with their reason */ gaps?: Gap[] }) {
  const Bar = still ? 'span' : 'button'
  const [sel] = useSelection('plan')
  const [a, b] = axisOf(n)
  const x = (s: number) => pct(s, a, b)
  const width = (from: number, to: number) => `calc(${x(to)} - ${x(from)})`
  const placed = (check?.targets ?? []).filter((c) => c.start && c.end)
  const lines = check?.timeline ?? []
  const object = (id: string) => doc?.form.targets.find((t2) => t2.id === id)?.object
  const pick = (id: string) => { selectTarget(id); const o = object(id)?.id; if (o) setSelection('plan', o) }
  // the hours as drawn: where the axis starts, midnight, where it ends (the box's clock, from the one pair of instant and local time it gave)
  const hhmm = (at: number) => { const m = (((minutesOf(n.window.start.t_local) + Math.round((at - n.window.start.t) / 60)) % 1440) + 1440) % 1440; return serverTime(`${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`) }
  const midnight = ticks(n, a, b).find((k) => k.midnight)
  // midnight is left out where it would run into an end's label
  const inner = midnight && (midnight.t - a) / (b - a) > 0.12 && (b - midnight.t) / (b - a) > 0.12 ? midnight : null
  const hours = [{ t: a, text: hhmm(a) }, ...(inner ? [inner] : []), { t: b, text: hhmm(b) }]
  return (
    <div className="tn-axis tn-night" data-testid="tn-axis" data-tones={n.samples ? '' : undefined} role="img" aria-label={t('plan.tonight.axis')} style={n.samples ? { backgroundImage: toneGradient(n.samples, a, b, (k) => SKY[k]) } : undefined}>
      {!n.samples && n.dark.map((d, i) => <span key={i} className="tn-night-dark" data-testid="tn-dark" style={{ left: x(d.start.t), width: width(d.start.t, d.end.t) }} />)}
      {gaps?.map((g) => <span key={g.from} className="tn-gap" data-testid="tn-gap" title={g.label} style={{ left: x(g.from), width: width(g.from, g.to) }}>{g.label}</span>)}
      <div className="tn-lane-one tn-night-bars" data-testid="tn-lane-one">
        {placed.flatMap((c) => {
          // a mosaic's bar is cut into its panels, in the order the night takes them; the first carries the target's number (and name)
          const parts = panelParts(c, doc)
            ?.map((q, i) => ({ key: `${c.id}-${i}`, from: q.from, to: q.to, text: `${i === 0 ? `${c.number} ` : ''}${q.label}`, cut: i === 0 ? 'first' : 'next' }))
            ?? [{ key: c.id, from: c.start!, to: c.end!, text: names ? `${c.number} ${object(c.id)?.name ?? ''}` : String(c.number), cut: undefined }]
          return parts.map((q, i) => (
            <Bar key={q.key} type={still ? undefined : 'button'} className="tn-bar" data-colour={targetColour(c.number)} data-target={c.id} data-cut={q.cut && i === parts.length - 1 ? 'last' : q.cut} aria-current={!still && sel !== null && object(c.id)?.id === sel ? 'true' : undefined}
              aria-label={t('plan.tonight.bar', { n: String(c.number), target: object(c.id)?.name ?? '', start: serverTime(q.from.t_local), end: serverTime(q.to.t_local) })}
              style={{ left: x(q.from.t), width: width(q.from.t, q.to.t) }} onClick={still ? undefined : () => pick(c.id)}>{q.text}</Bar>
          ))
        })}
      </div>
      {lines.filter((l) => l.kind === 'autofocus').map((l, i) => <span key={i} className="tn-af" data-testid="tn-af" style={{ left: x(l.t) }} />)}
      {lines.filter((l) => l.kind === 'flip').map((l, i) => <span key={i} className="tn-flip" data-testid="tn-flip" style={{ left: x(l.t) }} />)}
      <div className="tn-night-moon" data-testid="tn-moon">
        {n.moon.up.map((m, i) => <span key={i} style={{ left: x(m.start.t), width: width(m.start.t, m.end.t), opacity: 0.35 + 0.65 * n.moon.illuminated }} />)}
      </div>
      {now >= a && now <= b && <span className="tn-night-now" data-testid="tn-now" style={{ left: x(now) }} />}
      <div className="tn-night-hours" aria-hidden="true">{hours.map((k) => <span key={k.t} style={{ left: x(k.t) }}>{k.text}</span>)}</div>
    </div>
  )
}

function Row({ time, text, testid, kind }: { time: string; text: string; testid: string; kind?: string }) {
  return <li data-testid={testid} data-kind={kind}><time className="dry-time">{serverTime(time)}</time><span className="dry-text">{text}</span></li>
}

function SkyRows({ n }: { n: Night }) {
  const s = n.twilight.sunset
  const dark = n.dark[0], last = n.dark[n.dark.length - 1]
  const rows: { at: number; el: React.ReactNode }[] = []
  if (s.dusk) rows.push({ at: s.dusk.t, el: <Row key="set" testid="tn-sunset" kind="sunset" time={s.dusk.t_local} text={t('plan.tonight.sunset')} /> })
  if (dark) rows.push({ at: dark.start.t, el: <Row key="d0" testid="tn-dark-start" kind="dark" time={dark.start.t_local} text={t('plan.tonight.dark_start')} /> })
  if (last) rows.push({ at: last.end.t, el: <Row key="d1" testid="tn-dark-end" kind="dark" time={last.end.t_local} text={t('plan.tonight.dark_end')} /> })
  if (s.dawn) rows.push({ at: s.dawn.t, el: <Row key="rise" testid="tn-sunrise" kind="sunrise" time={s.dawn.t_local} text={t('plan.tonight.sunrise')} /> })
  n.moon.up.forEach((m, i) => {
    if (m.start.t > n.window.start.t) rows.push({ at: m.start.t, el: <Row key={`mr${i}`} testid="tn-moonrise" kind="moon" time={m.start.t_local} text={t('plan.tonight.moonrise')} /> })
    if (m.end.t < n.window.end.t) rows.push({ at: m.end.t, el: <Row key={`ms${i}`} testid="tn-moonset" kind="moon" time={m.end.t_local} text={t('plan.tonight.moonset')} /> })
  })
  rows.sort((p, q) => p.at - q.at)
  return <>{rows.map((r) => r.el)}</>
}

function Notes({ n }: { n: Night }) {
  const s = n.twilight.sunset
  const up = n.moon.up
  const whole = up.length === 1 && up[0].start.t <= n.window.start.t && up[0].end.t >= n.window.end.t
  return (
    <>
      {n.dark.length === 0 && <p className="hint-text" data-testid="tn-no-dark">{t('plan.tonight.no_dark')}</p>}
      {s.state === 'always_above' && <p className="hint-text" data-testid="tn-no-set">{t('plan.tonight.no_set')}</p>}
      {s.state === 'never_rises' && <p className="hint-text" data-testid="tn-no-rise">{t('plan.tonight.no_rise')}</p>}
      <p className="tn-moon-line" data-testid="tn-moon-line">{t(up.length === 0 ? 'plan.tonight.moon_lit_down' : whole ? 'plan.tonight.moon_lit_up' : 'plan.tonight.moon_lit', { percent: String(Math.round(n.moon.illuminated * 100)) })}</p>
    </>
  )
}

function Targets({ check, doc }: { check: CheckDoc | null; doc: PlanDoc | null }) {
  const [sel] = useSelection('plan')
  if (!doc) return <p className="hint-text" data-testid="tn-no-plan">{t('plan.tonight.no_plan')}</p>
  const lines = (check?.timeline ?? []).filter((l) => l.kind === 'flip')
  const rows = check?.targets ?? []
  if (!check || !check.sky_checked) {
    return <p className="hint-text" data-testid="tn-no-check">{check?.sky_note ? tr(check.sky_note.key, check.sky_note.params ?? null, check.sky_note.text) : t('plan.tonight.loading')}</p>
  }
  if (rows.length === 0) return <p className="hint-text" data-testid="tn-no-targets">{t('plan.tonight.no_targets')}</p>
  const byId = new Map(doc.form.targets.map((x) => [x.id, x]))
  return (
    <>
      <ol className="tn-targets" data-testid="tn-targets">
        {rows.map((c) => {
          const x = byId.get(c.id)
          if (!x) return null
          const placed = c.start && c.end
          const text = c.status === 'off' ? t('plan.tonight.off') : c.status === 'skipped' ? t(`plan.tonight.skipped_${c.reason?.startsWith('moon') ? 'moon' : c.reason === 'low' || c.reason === 'high' || c.reason === 'horizon' ? (c.reason === 'low' ? 'low' : 'window') : 'window'}`) : placed ? t('plan.tonight.range', { start: serverTime(c.start!.t_local), end: serverTime(c.end!.t_local) }) : ''
          return (
            <li key={c.id} data-testid="tn-target" data-status={c.status}>
              <button type="button" aria-current={sel === x.object.id ? 'true' : undefined} onClick={() => { selectTarget(c.id); setSelection('plan', x.object.id) }}>
                <TargetDisc n={c.number} />
                <span className="tn-name">{x.object.name}</span>
                <span className="tn-when">{text}</span>
              </button>
            </li>
          )
        })}
      </ol>
      {lines.length > 0 && <ul className="tn-flips dry-lines" data-testid="tn-flips">{lines.map((l, i) => <li key={i} data-testid="tn-flip-line"><time className="dry-time">{serverTime(l.t_local)}</time><span className="dry-text">{tr(l.key, l.params, l.text)}</span></li>)}</ul>}
    </>
  )
}

/** The panel's body. */
/** `compact` is the Plan tab's strip: the axis (the night itself is the picker above it) with the targets on ONE lane and the Moon's line; the rows and the list are the Plan tab's own. */
export function Tonight({ c, compact, fold }: { c: PanelCtx; compact?: boolean; /** the Night's strip (D2): the axis on one lane and the Moon's line stay; the night's hours are one closed fold, so the target cards stay above the fold of the screen */ fold?: boolean }) {
  const recording = !!c.status && c.status.capture.state !== 'idle'
  const p = usePlans()
  useEffect(() => { startPlans() }, [])
  const check = useCheck(recording)
  const [read, again] = useNight(p.doc?.night ?? null, recording)
  const [now, setNow] = useState(() => Date.now() / 1000)
  useEffect(() => { const h = window.setInterval(() => setNow(Date.now() / 1000), 60_000); return () => window.clearInterval(h) }, [])
  if (read.kind === 'loading') return <p className="hint-text" role="status" data-testid="tn-loading">{t('plan.tonight.loading')}</p>
  if (read.kind === 'nosite') return <p className="hint-text" data-testid="tn-no-site">{t('plan.tonight.no_site')}</p>
  if (read.kind === 'failed') {
    return (
      <div className="tn" data-testid="tn-failed">
        <p className="hint-text" role="alert">{read.text}</p>
        <div className="btnrow"><button type="button" data-testid="tn-again" onClick={again}>{t('plan.tonight.again')}</button></div>
      </div>
    )
  }
  const n = read.night
  const [a, b] = axisOf(n)
  return (
    <div className="tn" data-testid="tn" data-night={n.date} data-compact={compact ? '' : undefined} data-fold={fold ? '' : undefined}>
      {!compact && !fold && <p className="dry-night" data-testid="tn-night">{t('plan.tonight.night', { night: n.date })}</p>}
      {compact || fold
        ? <NightStrip n={n} check={check} doc={p.doc} now={now} />
        : <Axis n={n} check={check} doc={p.doc} a={a} b={b} now={now} />}
      {!compact && !fold && <ul className="dry-lines tn-sky-rows" data-testid="tn-sky-rows"><SkyRows n={n} /></ul>}
      {fold && <details className="tn-fold" data-testid="tn-fold"><summary>{t('plan.tonight.times')}</summary><p className="dry-night" data-testid="tn-night">{t('plan.tonight.night', { night: n.date })}</p><ul className="dry-lines tn-sky-rows" data-testid="tn-sky-rows"><SkyRows n={n} /></ul></details>}
      <Notes n={n} />
      {!compact && !fold && <Targets check={check} doc={p.doc} />}
    </div>
  )
}
