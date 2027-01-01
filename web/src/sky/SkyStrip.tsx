import { useEffect, useMemo, useRef, useState } from 'react'
import type { Status } from '../api'
import { t } from '../i18n'
import { formatTime } from '../timeofday'
import { axisOf, type Night } from '../deepsky/plan/Tonight'
import { usePlans, useCheck } from '../deepsky/plan/api'
import { targetColour } from '../deepsky/TargetDisc'
import { clock } from './skyCard'
import { objectCard } from './skyApi'
import { useMapOffset } from './mapTime'
import { joinSamples, keyTime, linePath, marks, place, toneGradient, type Axis, type Samples, type Tone } from './stripModel'
import './skystrip.css'

/**
 * The sky strip (#1387, approved 2026-12-31 as drawn): the map's time slider. The sky's tones from the Sun's altitude every ten minutes, the Moon's altitude as a
 * line (the Sun's on the Sun profiles), dots for sunset, dark, Moonrise, Moonset and the selected object's highest point, a handle that is the map's time and a
 * white line for now. It moves the MAP's time only. Deep sky: the night's axis (the same as the List and the Night) and the night's targets as thin bars; the
 * date is the night picker's. The Sky sheet: noon to noon on the night profiles and midnight to midnight on the Sun's, with a day step.
 */
export type StripMode = 'deep' | 'night' | 'sun'
type Loaded = { night: Night & { samples?: Samples }; samples: Samples }

const get = async (q: string, signal: AbortSignal): Promise<Night & { samples?: Samples; site?: unknown }> => {
  const r = await fetch(`/api/sky/night${q}`, { signal })
  if (!r.ok) throw new Error('night')
  return r.json()
}
const addDays = (date: string, n: number) => { const d = new Date(`${date}T12:00:00Z`); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10) }

function useStripData(mode: StripMode, deepDate: string | null, shift: number, today: string | null, target: { ra: number; dec: number } | null): Loaded | null | 'none' {
  const [d, setD] = useState<Loaded | null | 'none'>(null)
  const [base, setBase] = useState<string | null>(null)
  const tq = target ? `&ra_hours=${target.ra}&dec_deg=${target.dec}` : ''
  useEffect(() => {
    const ctl = new AbortController()
    void (async () => {
      try {
        if (mode === 'sun') {
          if (!today) return
          const l = addDays(today, shift)
          const [p, q] = await Promise.all([get(`?date=${addDays(l, -1)}${tq}`, ctl.signal), get(`?date=${l}${tq}`, ctl.signal)])
          if (ctl.signal.aborted) return
          if (!p.samples || !q.samples) { setD('none'); return }
          setD({ night: q, samples: joinSamples(p.samples, q.samples) })
        } else {
          const date = mode === 'deep' ? deepDate : shift === 0 ? null : base ? addDays(base, shift) : null
          if (mode === 'night' && shift !== 0 && !base) return
          const n = await get(`?${date ? `date=${date}` : ''}${tq}`, ctl.signal)
          if (ctl.signal.aborted) return
          if (!n.samples) { setD('none'); return }
          if (mode === 'night' && shift === 0) setBase(n.date)
          setD({ night: n, samples: n.samples })
        }
      } catch { if (!ctl.signal.aborted) setD((x) => x ?? 'none') }
    })()
    return () => ctl.abort()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, deepDate, shift, today, base, tq])
  return d
}

const COLOURS: Record<Tone, string> = { day: 'var(--sky-day)', civil: 'var(--sky-civil)', nautical: 'var(--sky-naut)', astro: 'var(--sky-astro)', dark: 'var(--sky-dark)' }

export function SkyStrip({ mode, status, selectedId, onOffset }: { mode: StripMode; status: Status | null; selectedId: string | null; onOffset: (seconds: number) => void }) {
  const offset = useMapOffset()
  const plans = usePlans()
  const check = useCheck(!!status && status.capture.state !== 'idle')
  const [shift, setShift] = useState(0)
  const [target, setTarget] = useState<{ ra: number; dec: number } | null>(null)
  const nowMs = status?.server_time_unix_ms
  const now = nowMs != null ? nowMs / 1000 : null
  const tz = status?.server_tz?.name
  const today = useMemo(() => {
    if (nowMs == null) return null
    try { return new Date(nowMs).toLocaleDateString('en-CA', { timeZone: tz }) } catch { return new Date(nowMs).toISOString().slice(0, 10) }
  // the date changes once a day: a new value of the minute is enough
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nowMs == null ? 0 : Math.floor(nowMs / 3_600_000), tz])
  useEffect(() => {
    if (!selectedId) { setTarget(null); return }
    const ctl = new AbortController()
    void objectCard(selectedId, ctl.signal).then((r) => { if (!ctl.signal.aborted) setTarget(r.ok && r.value.object.ra_hours != null && r.value.object.dec_deg != null ? { ra: +r.value.object.ra_hours.toFixed(4), dec: +r.value.object.dec_deg.toFixed(3) } : null) })
    return () => ctl.abort()
  }, [selectedId])
  const data = useStripData(mode, mode === 'deep' ? plans.doc?.night ?? null : null, shift, today, target)
  const track = useRef<HTMLDivElement>(null)
  if (data === 'none' || data === null || now == null) return null
  const { night, samples } = data
  const axis: Axis = (() => {
    if (mode === 'deep') { const [a, b] = axisOf(night); return { a, b, night: 86400 } }
    if (mode === 'night') return { a: samples.start, b: samples.start + 86400, night: 86400 }
    return { a: samples.start + 43200, b: samples.start + 43200 + 86400, night: 86400 }
  })()
  const shown = offset === 0 ? Math.min(Math.max(now, axis.a), axis.b) : now + offset
  const moved = offset !== 0
  const setTime = (tt: number) => { const x = Math.round(tt); onOffset(Math.abs(x - now) < 60 ? 0 : x - now) }
  const fromPointer = (e: React.PointerEvent) => {
    const r = track.current!.getBoundingClientRect()
    setTime(axis.a + Math.min(Math.max((e.clientX - r.left) / r.width, 0), 1) * (axis.b - axis.a))
  }
  const W = 1000, H = 40
  const series = mode === 'sun' ? samples.sun : samples.moon
  const dots = marks(samples, axis.a, axis.b)
  const placed = mode === 'deep' ? (check?.targets ?? []).filter((c) => c.start && c.end) : []
  const label = mode === 'sun' ? t('sky.strip.today') : t('sky.strip.tonight')
  const big = moved ? clock(shown, tz) : t('sky.time.now')
  const dayName = shift === 0 ? '' : mode === 'sun' ? formatTime(new Date((axis.a + 43200) * 1000), { weekday: 'short', day: 'numeric', month: 'short', timeZone: tz }) : formatTime(new Date(`${night.date}T12:00:00Z`), { weekday: 'short', day: 'numeric', month: 'short', timeZone: 'UTC' })
  const valueText = t('sky.strip.value', { time: clock(shown, tz) })
  return (
    <div className="sk-strip" data-testid="sky-time-strip" data-mode={mode} data-moved={moved ? '' : undefined} data-tour="sky-time">
      <div className="sk-label" aria-hidden="true"><small>{dayName || label}</small><b>{big}</b></div>
      {mode !== 'deep' && <button type="button" className="sk-step" onClick={() => { setShift((s) => s - 1); setTime(shown - axis.night) }} aria-label={t('sky.strip.day_before')} data-testid="sky-time-prev">‹</button>}
      <div className="sk-track" ref={track} role="slider" tabIndex={0} aria-label={t('sky.time.slider')} aria-valuemin={Math.round(axis.a)} aria-valuemax={Math.round(axis.b)} aria-valuenow={Math.round(shown)} aria-valuetext={valueText} data-testid="sky-time-track"
        onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); fromPointer(e) }}
        onPointerMove={(e) => { if (e.buttons) fromPointer(e) }}
        onKeyDown={(e) => {
          const next = keyTime(e.key, e.shiftKey, shown, axis)
          if (next == null) return
          e.preventDefault()
          if (e.key === 'PageUp' || e.key === 'PageDown') { if (mode === 'deep') return; setShift((s) => s + (e.key === 'PageUp' ? 1 : -1)) } // deep sky's date is the night picker's
          setTime(next)
        }}>
        <div className="sk-band" style={{ backgroundImage: toneGradient(samples, axis.a, axis.b, (x) => COLOURS[x]) }}>
        <svg className="sk-line" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true"><path d={linePath(samples, series, axis.a, axis.b, W, H)} vectorEffect="non-scaling-stroke" /></svg>
        {dots.map((m) => <i key={`${m.kind}${m.t}`} className="sk-dot" data-kind={m.kind} style={{ left: `${place(m.t, axis) * 100}%` }} />)}
        {placed.map((c) => <i key={c.id} className="sk-bar" data-colour={targetColour(c.number)} style={{ left: `${place(c.start!.t, axis) * 100}%`, width: `${(place(c.end!.t, axis) - place(c.start!.t, axis)) * 100}%` }} />)}
        {now >= axis.a && now <= axis.b && <i className="sk-now" data-testid="sky-time-now-line" style={{ left: `${place(now, axis) * 100}%` }} />}
        </div>
        <i className="sk-handle" data-testid="sky-time-handle" style={{ left: `${place(shown, axis) * 100}%` }}>{moved && <em>{clock(shown, tz)}</em>}</i>
        <span className="sk-hours" aria-hidden="true"><span>{clock(axis.a, tz)}</span><span>{clock(axis.b, tz)}</span></span>
      </div>
      {mode !== 'deep' && <button type="button" className="sk-step" onClick={() => { setShift((s) => s + 1); setTime(shown + axis.night) }} aria-label={t('sky.strip.day_after')} data-testid="sky-time-next">›</button>}
      <button type="button" className="sk-now-btn" disabled={!moved && shift === 0} onClick={() => { setShift(0); onOffset(0) }} aria-label={t('sky.time.back_to_now')} data-testid="sky-time-now">{t('sky.time.now')}</button>
    </div>
  )
}
