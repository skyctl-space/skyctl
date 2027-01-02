import { useEffect, useState, type ReactNode } from 'react'
import { t } from '../../i18n'
import { ToneIcon } from '../../components/ui'
import { formatTime } from '../../timeofday'
import type { PanelCtx } from '../../shell/types'
import { startPlans, useCheck, usePlans } from '../plan/api'
import { targetColour } from '../TargetDisc'
import { baseId, panelParts } from '../mosaic/model'
import { msOf, noonOf, useCoolerHistory, useGuideSamples, useQuiet, useSkyNight, type Frame, type LogEvent, type Row } from './data'
import { LaneIcon, type LaneName } from './icons'
import { rangeText } from './guide/Folded'
import { fixed, type GStretch, type Ref } from './guide/model'

/**
 * The night as a timeline (visual mockup 10-logs, slice L2): seven lanes on one axis with a now line. What happened is read from the journal, the run's
 * frames, the guide samples and the cooler's history; what is still planned is the plan's model night (the dry run), drawn faded. It moves nothing.
 */
const HOUR = 3600_000
const hhmm = (ms: number) => formatTime(new Date(ms), { hour: '2-digit', minute: '2-digit' })

interface Block { node: string; filter: string; panel?: string; from: number; to: number; count: number }
/** Frames close together and of one step are one block of the night (a mosaic's panel has its own steps, so the lane is cut into panels). */
function blocks(frames: Frame[]): Block[] {
  const out: Block[] = []
  for (const f of frames) {
    const end = msOf(f.t) + (f.exposure_s ?? 0) * 1000
    if (!Number.isFinite(end)) continue
    const last = out[out.length - 1]
    if (last && last.node === f.node && msOf(f.t) - last.to < 30 * 60_000) { last.to = end; last.count++ }
    else out.push({ node: f.node, filter: f.filter, panel: f.panel, from: msOf(f.t), to: end, count: 1 })
  }
  return out
}

/** The guiding error over five minutes at a time, as the RMS in arcseconds: from the frames' own numbers, and from the samples where there are any. */
function guideBins(frames: Frame[], samples: { t: number; ra: number | null; dec: number | null }[]): { from: number; rms: number }[] {
  const WIDTH = 5 * 60_000
  const bins = new Map<number, number[]>()
  const add = (ms: number, square: number) => { const k = Math.floor(ms / WIDTH) * WIDTH; const v = bins.get(k); if (v) v.push(square); else bins.set(k, [square]) }
  for (const s of samples) if (s.ra != null && s.dec != null) add(s.t, s.ra * s.ra + s.dec * s.dec)
  const sampled = new Set(bins.keys())
  for (const f of frames) if (f.guide_rms_arcsec != null && Number.isFinite(msOf(f.t)) && !sampled.has(Math.floor(msOf(f.t) / WIDTH) * WIDTH)) add(msOf(f.t), f.guide_rms_arcsec ** 2)
  return [...bins].sort((a, b) => a[0] - b[0]).map(([from, v]) => ({ from, rms: Math.sqrt(v.reduce((s, x) => s + x, 0) / v.length) }))
}

/** What a tap on a stretch of the Guiding lane says: its numbers, and the way into the analysis. */
function StretchPop({ s, open, close }: { s: GStretch; open: () => void; close: () => void }) {
  const mins = Math.max(0, Math.round(((s.end_ms ?? Date.now()) - s.start_ms) / 60_000))
  const arc = s.rms_arcsec != null
  const rms = arc ? s.rms_arcsec : s.rms_px
  const title = s.pier ? t('deepsky.ga_log.pop_title_pier', { range: rangeText(s), pier: t(s.pier === 'West' ? 'deepsky.ga_log.pier_west' : 'deepsky.ga_log.pier_east') }) : rangeText(s)
  return (
    <div className="lg-pop" role="group" aria-label={title} data-testid="ga-pop" onKeyDown={(e) => { if (e.key === 'Escape') close() }}>
      <b>{title}</b>
      <p className="gx-big">{rms != null ? <><b>{t(arc ? 'deepsky.ga_log.big_arcsec' : 'deepsky.ga_log.big_px', { value: fixed(rms) })}</b><span>{t('deepsky.ga_log.rms_word')}</span></> : <span>{t('deepsky.ga_log.no_rms')}</span>}</p>
      <p className="hint-text">{t('deepsky.ga_log.pop_meta', { duration: t('deepsky.ga_log.duration', { hours: Math.floor(mins / 60), minutes: String(mins % 60).padStart(2, '0') }), dithers: s.dithers, lost: s.lost })}</p>
      <div className="btnrow"><button type="button" autoFocus data-testid="ga-open" onClick={open}>{t('deepsky.ga_log.open')}</button><button type="button" className="quiet" data-testid="ga-pop-close" onClick={close}>{t('deepsky.ga_log.close')}</button></div>
    </div>
  )
}

export function Timeline({ c, night, tonight, events, frames, rows, selected, pick, tools, stretches, analyse }: {
  c: PanelCtx; night: string; tonight: boolean; events: LogEvent[]; frames: Frame[]; rows: Row[]; selected: string | null; pick: (id: string) => void; tools: ReactNode
  /** the guide log's guiding stretches of this night, and the way into the analysis of one */
  stretches: (Ref & { s: GStretch })[]; analyse: (r: Ref) => void
}) {
  const [pop, setPop] = useState<string | null>(null)
  const sky = useSkyNight(night)
  const samples = useGuideSamples()
  // the header's night (`/sky/night`, no date): "Tonight" here means the same night as there; a night that has ended is named by its date
  const current = useQuiet<{ date: string }>('/sky/night', 600)
  const isTonight = tonight && (!current?.date || current.date === night)
  const cooler = useCoolerHistory()
  const recording = (c.status?.capture.state ?? 'idle') !== 'idle'
  const check = useCheck(recording)
  const { doc } = usePlans()
  useEffect(() => { startPlans() }, [])
  const now = Date.now()
  const noon = noonOf(night), nextNoon = noon + 24 * HOUR
  const inNight = (ms: number) => Number.isFinite(ms) && ms >= noon && ms < nextNoon
  const planned = tonight ? (check?.timeline ?? []).filter((l) => inNight(l.t * 1000) && l.t * 1000 > now) : []
  const targets = tonight ? (check?.targets ?? []).filter((x) => x.start && x.end && inNight(x.start.t * 1000) && x.end.t * 1000 > now) : []

  // the axis: the sunset (less two hours of setting up) to the sunrise, else 16:00 to 07:00, stretched to hold everything that happened
  const sunset = sky?.twilight.sunset.dusk?.t, sunrise = sky?.twilight.sunset.dawn?.t
  const times = [...rows.map((r) => r.ms), ...targets.map((x) => x.end!.t * 1000), ...planned.map((l) => l.t * 1000)].filter(inNight)
  const a = Math.max(noon, Math.floor(Math.min(sunset ? sunset * 1000 - 2 * HOUR : noon + 4 * HOUR, ...times) / HOUR) * HOUR)
  const b = Math.min(nextNoon, Math.ceil(Math.max(sunrise ? sunrise * 1000 : noon + 19 * HOUR, ...times, a + 6 * HOUR) / HOUR) * HOUR)
  const at = (ms: number) => Math.min(Math.max((ms - a) / (b - a), 0), 1) * 100
  const left = (ms: number) => ({ left: `${at(ms).toFixed(2)}%` })
  const span = (from: number, to: number) => ({ left: `${at(from).toFixed(2)}%`, width: `${Math.max(at(to) - at(from), 0.4).toFixed(2)}%` })
  const step = (b - a) / HOUR > 16 ? 3 : 2
  const ticks: number[] = []
  for (let x = noon; x <= b; x += step * HOUR) if (x >= a) ticks.push(x)

  // a step's node id is `target.block.expose`; a mosaic panel's target has the panel in its id
  const colourOf = (node: string) => {
    const id = baseId(node.split('.')[0])
    const i = doc?.form.targets.findIndex((x) => x.id === id) ?? -1
    return i < 0 ? null : { id, n: i + 1, name: doc!.form.targets[i].object.name }
  }
  // neighbouring panels of one mosaic are one bar, cut: the first piece carries the target's number and name
  const taken = blocks(frames).filter((k) => inNight(k.from))
  const joined = (x?: Block, y?: Block) => !!x?.panel && !!y?.panel && y.from - x.to < 30 * 60_000 && colourOf(x.node)?.id === colourOf(y.node)?.id
  const cutOf = (first: boolean, last: boolean) => (first && last ? undefined : first ? 'first' : last ? 'last' : 'next')
  const takenBlocks = taken.map((k, i) => {
    const g = colourOf(k.node), before = joined(taken[i - 1], k), after = joined(k, taken[i + 1])
    return { ...k, g, cut: cutOf(!before, !after), text: [g && !before ? `${g.n} ${g.name}` : '', k.panel, k.filter].filter(Boolean).join(' · ') }
  })
  const plannedBlocks = targets.flatMap((x) => {
    const name = t('deepsky.logs.planned', { n: x.number, name: doc?.form.targets.find((y) => y.id === x.id)?.object.name ?? '' })
    const parts = panelParts(x, doc)
    if (!parts) return [{ key: x.id, number: x.number, from: x.start!.t * 1000, to: x.end!.t * 1000, text: name, cut: undefined }]
    const left = parts.filter((q) => q.to.t * 1000 > now)
    return left.map((q, i) => ({ key: `${x.id}-${i}`, number: x.number, from: q.from.t * 1000, to: q.to.t * 1000, text: i === 0 ? `${name} · ${q.label}` : q.label, cut: cutOf(i === 0, i === left.length - 1) }))
  })
  const temps = cooler.filter((s) => s.temp_c != null && inNight(s.t))
  const frameTemps = frames.filter((f) => f.temp_c != null && inNight(msOf(f.t)))
  const temperature = temps.length > 1 ? temps.map((s) => ({ t: s.t, y: s.temp_c! })) : frameTemps.map((f) => ({ t: msOf(f.t), y: f.temp_c! }))
  const lo = Math.min(...temperature.map((p) => p.y)), hi = Math.max(...temperature.map((p) => p.y))
  const bins = guideBins(frames, samples).filter((g) => inNight(g.from))
  const events_ = (kind: string) => events.filter((e) => e.event === kind && inNight(msOf(e.t)))
  const focus = events_('autofocus_end'), gotos = events_('goto'), flips = events_('flip_done')
  const starts = events_('capture_start'), ends = events_('capture_end')
  const captures = starts.map((s) => { const e = ends.find((x) => msOf(x.t) >= msOf(s.t)); return { seq: s.seq, from: msOf(s.t), to: e ? msOf(e.t) : tonight ? now : msOf(s.t) } })
  const needs = rows.filter((r) => r.needs)
  const park = planned.find((l) => l.kind === 'finish')

  // every sentence of the story has a mark on its lane (a connected camera, a filter wheel): the ones with a drawing of their own are not drawn twice
  const drawn = new Set(['goto', 'flip_done', 'autofocus_end', 'capture_start', 'capture_end'])
  const marks = (lanes: Row['lane'][]) => rows.filter((r) => !r.needs && lanes.includes(r.lane) && !drawn.has(r.ev?.event ?? '') && inNight(r.ms)).map((r) => (
    <button key={r.id} type="button" className="lg-ev" data-testid="logs-mark" aria-current={r.id === selected ? 'true' : undefined} style={left(r.ms)} title={`${hhmm(r.ms)} ${r.text}`} aria-label={`${hhmm(r.ms)} ${r.text}`} onClick={() => pick(r.id)} />
  ))
  const lane = (id: LaneName, label: string, body: ReactNode) => (
    <div className="lg-lane" data-lane={id}><span className="lg-lane-name"><LaneIcon lane={id} />{label}</span><div className="lg-track">{body}</div></div>
  )
  const nowOn = tonight && now >= a && now <= b
  return (
    <section className="lg-card lg-timeline" data-testid="logs-timeline" aria-label={t('deepsky.logs.timeline')}>
      <header className="lg-head">
        <h3>{t(isTonight ? 'deepsky.logs.tonight' : 'deepsky.logs.night_of', { date: formatTime(new Date(noon), { day: 'numeric', month: 'short' }) })}</h3>
        {tools}
      </header>
      <div className="lg-lanes">
        {lane('sky', t('deepsky.logs.lane_sky'), (
          <>
            {sky ? <span className="lg-sky" data-testid="logs-sky" style={{ background: `linear-gradient(90deg, var(--lg-dusk) 0, var(--lg-dusk) ${at((sunset ?? a / 1000) * 1000)}%, var(--bg) ${at((sky.dark[0]?.start.t ?? b / 1000) * 1000)}%, var(--bg) ${at((sky.dark[sky.dark.length - 1]?.end.t ?? b / 1000) * 1000)}%, var(--lg-dusk) ${at((sunrise ?? b / 1000) * 1000)}%)` }} />
              : <span className="lg-sky" />}
            {sky?.dark[0] && <span className="lg-note" style={left(sky.dark[0].start.t * 1000 + 6 * 60_000)}>{t('deepsky.logs.dark_from', { time: hhmm(sky.dark[0].start.t * 1000) })}</span>}
            {sky && <span className="lg-note end">{t('deepsky.logs.moon', { percent: Math.round(sky.moon.illuminated * 100) })}</span>}
          </>
        ))}
        {lane('night', t('deepsky.logs.lane_night'), (
          <>
            {marks(['run', 'box'])}
            {captures.filter((k) => !frames.some((f) => msOf(f.t) >= k.from && msOf(f.t) <= k.to)).map((k) => <span key={k.seq} className="lg-block" style={span(k.from, k.to)} />)}
            {takenBlocks.map((k) => <span key={k.from} className="lg-block" data-testid="logs-block" data-cut={k.cut} data-colour={k.g ? targetColour(k.g.n) : undefined} style={span(k.from, k.to)}>{k.text}</span>)}
            {plannedBlocks.map((x) => (
              <span key={x.key} className="lg-block planned" data-testid="logs-planned" data-cut={x.cut} data-colour={targetColour(x.number)} style={span(Math.max(x.from, now), x.to)}>{x.text}</span>
            ))}
          </>
        ))}
        {lane('camera', t('deepsky.logs.lane_camera'), (
          <>
            {marks(['camera'])}
            {temperature.length > 1 && (
              <svg className="lg-temp" viewBox="0 0 1000 24" preserveAspectRatio="none" aria-hidden="true">
                <polyline fill="none" stroke="currentColor" strokeWidth="1.5" vectorEffect="non-scaling-stroke" points={temperature.map((p) => `${(at(p.t) * 10).toFixed(1)},${hi > lo ? (3 + ((hi - p.y) / (hi - lo)) * 14).toFixed(1) : '12'}`).join(' ')} />
              </svg>
            )}
            {temperature.length > 1 && <span className="lg-note" data-testid="logs-temp" style={left(temperature[0].t)}>{Math.round(temperature[0].y) === Math.round(temperature[temperature.length - 1].y) ? t('deepsky.logs.temp_one', { to: Math.round(temperature[0].y) }) : t('deepsky.logs.temps', { from: Math.round(temperature[0].y), to: Math.round(temperature[temperature.length - 1].y) })}</span>}
            {frames.filter((f) => inNight(msOf(f.t))).map((f) => <i key={f.n} className={`lg-tick${f.left_out ? ' out' : ''}`} style={left(msOf(f.t))} />)}
          </>
        ))}
        {lane('guiding', t('deepsky.logs.lane_guiding'), (
          <>
            {marks(['guiding'])}
            {bins.map((g) => <span key={g.from} className={`lg-guide${g.rms > 1 ? ' high' : ''}`} data-testid="logs-guide" style={span(g.from, g.from + 5 * 60_000)} />)}
            {bins.length > 0 && <span className="lg-note on-band" style={left(bins[0].from)}>{t('deepsky.logs.rms_range', { from: Math.min(...bins.map((g) => g.rms)).toFixed(1), to: Math.max(...bins.map((g) => g.rms)).toFixed(1) })}</span>}
            {stretches.map((x) => {
              const to = x.s.end_ms ?? (x.s.open ? now : x.s.start_ms)
              const id = `${x.file}/${x.id}`
              const label = rangeText(x.s)
              return <button key={id} type="button" className={`lg-stretch${x.s.rms_arcsec != null && x.s.rms_arcsec > 1 ? ' high' : ''}`} data-testid="logs-stretch" data-stretch={x.id} aria-expanded={pop === id} aria-current={pop === id ? 'true' : undefined} style={span(x.s.start_ms, to)} title={label} aria-label={label} onClick={() => setPop(pop === id ? null : id)} />
            })}
            {stretches.filter((x) => pop === `${x.file}/${x.id}`).map((x) => {
              const mid = (at(x.s.start_ms) + at(x.s.end_ms ?? now)) / 2
              return <div key="pop" className="lg-pop-at" style={{ left: `${mid.toFixed(1)}%`, transform: `translateX(-${mid.toFixed(1)}%)` }}><StretchPop s={x.s} close={() => setPop(null)} open={() => { setPop(null); analyse({ file: x.file, id: x.id }) }} /></div>
            })}
          </>
        ))}
        {lane('focus', t('deepsky.logs.lane_focus'), (
          <>
            {marks(['focus'])}
            {focus.map((e) => <i key={e.seq} className="lg-dot" data-testid="logs-focus" style={left(msOf(e.t))} />)}
            {planned.filter((l) => l.kind === 'autofocus').map((l) => <i key={`${l.t}-${l.target_id}`} className="lg-dot planned" style={left(l.t * 1000)} />)}
          </>
        ))}
        {lane('mount', t('deepsky.logs.lane_mount'), (
          <>
            {marks(['mount'])}
            {gotos.map((e) => <span key={e.seq} className="lg-mark" style={left(msOf(e.t))}>→</span>)}
            {flips.map((e) => <span key={e.seq} className="lg-mark" style={left(msOf(e.t))}>◆</span>)}
            {planned.filter((l) => l.kind === 'flip').map((l) => <span key={`${l.t}-${l.target_id}`} className="lg-mark planned" data-testid="logs-flip" style={left(l.t * 1000)}>◇ {t('deepsky.logs.flip_at', { time: hhmm(l.t * 1000) })}</span>)}
            {park && <span className="lg-mark planned" style={left(park.t * 1000)}>{t(park.key.endsWith('end_park') ? 'deepsky.logs.park_at' : 'deepsky.logs.end_at', { time: hhmm(park.t * 1000) })}</span>}
          </>
        ))}
        {lane('needs', t('deepsky.logs.needs_you'), needs.map((r) => (
          <button key={r.id} type="button" className={`lg-need ${r.tone ?? 'warn'}`} data-testid="logs-need" aria-current={r.id === selected ? 'true' : undefined} style={left(r.ms)} title={`${hhmm(r.ms)} ${r.text}`} aria-label={`${hhmm(r.ms)} ${r.text}`} onClick={() => pick(r.id)}>
            <ToneIcon tone={r.tone ?? 'warn'} size={14} />
          </button>
        )))}
        <div className="lg-axis"><span /><div className="lg-track">{ticks.map((x) => <b key={x} style={left(x)}>{hhmm(x)}</b>)}</div></div>
        {nowOn && (
          <div className="lg-over" aria-hidden="true"><span /><div className="lg-track">
            <span className="lg-future" style={{ left: `${at(now)}%` }} />
            <span className="lg-now" data-testid="logs-now" style={left(now)}><em>{t('deepsky.logs.now', { time: hhmm(now) })}</em></span>
          </div></div>
        )}
      </div>
    </section>
  )
}
