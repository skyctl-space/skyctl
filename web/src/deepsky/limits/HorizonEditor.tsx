import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { Status } from '../../api'
import { ErrorLine, Field, NumInput } from '../../components/ui'
import { t } from '../../i18n'
import { clock } from '../../sky/skyCard'
import { startPlans, usePlans } from '../plan/api'
import { Menu } from '../plan/Menu'
import { useNight } from '../plan/Tonight'
import { TargetDisc, targetColour } from '../TargetDisc'
import { MAX_NAME, MAX_POINTS, altAt, altAz, saveHorizon, sortPoints, stretchWord, useHorizon, type Point } from './horizon'
import './limits.css'

/**
 * The horizon drawn (Settings > Site and clock, approved 2026-12-23, docs/project/deep-sky/limits/ 01): a panorama all around you, north to north, altitude up,
 * the ground under a line of points you drag, tonight's targets on it. The box keeps one per box; this page moves nothing (*Put it where the telescope points* reads).
 */
const AZ_LABELS = ['n', 'ne', 'e', 'se', 's', 'sw', 'w', 'nw', 'n'] as const
const clampAlt = (a: number) => Math.round(Math.min(Math.max(a, 0), 89))
const clampAz = (a: number) => Math.round(Math.min(Math.max(a, 0), 359))

interface Path { id: string; n: number; name: string; pts: { t: number; az: number; alt: number }[]; minAlt: number }

function useSize(ref: React.RefObject<HTMLDivElement>): [number, number] {
  const [size, setSize] = useState<[number, number]>([800, 300])
  useLayoutEffect(() => {
    const el = ref.current
    if (!el) return
    const measure = () => { const r = el.getBoundingClientRect(); if (r.width > 80 && r.height > 60) setSize([Math.round(r.width), Math.round(r.height)]) }
    measure()
    const ro = new ResizeObserver(measure)
    ro.observe(el)
    return () => ro.disconnect()
  }, [ref])
  return size
}

/** Where each target of the plan stands through tonight, every ten minutes from sunset to sunrise. */
function usePaths(status: Status | null): Path[] {
  const p = usePlans()
  useEffect(() => { startPlans() }, [])
  const [night] = useNight(p.doc?.night ?? null, !!status && status.capture.state !== 'idle')
  const site = status?.site
  return useMemo(() => {
    if (night.kind !== 'night' || !site || !p.doc) return []
    const n = night.night
    const a = n.twilight.sunset.dusk?.t ?? n.window.start.t, b = n.twilight.sunset.dawn?.t ?? n.window.end.t
    return p.doc.form.targets.flatMap((x, i) => {
      const { ra_deg: ra, dec_deg: dec } = x.object
      if (x.enabled === false || typeof ra !== 'number' || typeof dec !== 'number') return []
      const pts = []
      for (let at = a; at <= b; at += 600) pts.push({ t: at, ...altAz(ra / 15, dec, site.latitude, site.longitude, at) })
      return [{ id: x.id, n: i + 1, name: x.object.name, pts, minAlt: typeof x.constraints?.min_alt_deg === 'number' ? x.constraints.min_alt_deg : 30 }]
    })
  }, [night, site?.latitude, site?.longitude, p.doc]) // eslint-disable-line react-hooks/exhaustive-deps
}

/** What this horizon does tonight: per target, the first time the ground hides it after it was to be seen, or until when it hides it. */
function changes(paths: Path[], points: Point[], tz?: string): { n: number; text: string }[] {
  if (points.length === 0) return []
  return paths.flatMap((p) => {
    const seen = p.pts.map((s) => ({ ...s, up: s.alt >= p.minAlt, hid: s.alt < (altAt(points, s.az) ?? 0) }))
    const up = seen.filter((s) => s.up)
    if (up.length === 0 || !up.some((s) => s.hid)) return []
    if (up.every((s) => s.hid)) return [{ n: p.n, text: t('limits.change_all', { target: p.name, stretch: stretchWord(points, up[0].az) }) }]
    if (up[0].hid) {
      const clear = up.find((s) => !s.hid)!
      return [{ n: p.n, text: t('limits.change_until', { target: p.name, stretch: stretchWord(points, up[0].az), time: clock(clear.t, tz) }) }]
    }
    const gone = up.find((s) => s.hid)!
    return [{ n: p.n, text: t('limits.change_from', { target: p.name, stretch: stretchWord(points, gone.az), time: clock(gone.t, tz), min: String(Math.round((up[up.length - 1].t - gone.t) / 60)) }) }]
  })
}

/** The ground and the points (and tonight's paths), as wide as its box. `onChange` absent: a picture only. */
export function Panorama({ points, paths = [], selected, onSelect, onChange, height, tz }: { points: Point[]; paths?: Path[]; selected?: number | null; onSelect?: (i: number | null) => void; onChange?: (p: Point[], selected: number) => void; height: number; tz?: string }) {
  const box = useRef<HTMLDivElement>(null)
  const [W, H] = useSize(box)
  const [drag, setDrag] = useState<number | null>(null)
  const x = (az: number) => (az / 360) * W
  const base = H - 18
  const y = (alt: number) => base - (Math.min(Math.max(alt, 0), 90) / 90) * (base - 4)
  const at = (e: React.PointerEvent) => { const r = box.current!.getBoundingClientRect(); return { az: ((e.clientX - r.left) / r.width) * 360, alt: ((base - (e.clientY - r.top)) / (base - 4)) * 90 } }
  const line = points.length ? [[0, altAt(points, 0)!], ...points.map((p) => [p.az_deg, p.alt_deg]), [360, altAt(points, 0)!]].map(([az, alt]) => `${x(az).toFixed(1)},${y(alt).toFixed(1)}`) : []
  const move = (e: React.PointerEvent) => {
    if (drag === null || !onChange) return
    const p = at(e)
    // a point stays between its neighbours, so it keeps its place in the line
    const lo = drag > 0 ? Math.floor(points[drag - 1].az_deg) + 1 : 0
    const hi = drag < points.length - 1 ? Math.ceil(points[drag + 1].az_deg) - 1 : 359
    onChange(points.map((q, i) => (i === drag ? { ...q, az_deg: Math.min(Math.max(clampAz(p.az), lo), Math.max(lo, hi)), alt_deg: clampAlt(p.alt) } : q)), drag)
  }
  const add = (e: React.PointerEvent) => {
    if (!onChange || points.length >= MAX_POINTS) return
    const p = at(e), az = clampAz(p.az)
    const near = points.length ? Math.abs(y(altAt(points, az)!) - y(p.alt)) <= 22 : true
    if (!near || points.some((q) => Math.abs(q.az_deg - az) < 1)) { onSelect?.(null); return }
    const next = sortPoints([...points, { az_deg: az, alt_deg: clampAlt(points.length ? altAt(points, az)! : p.alt) }])
    onChange(next, next.findIndex((q) => q.az_deg === az))
  }
  return (
    <div className="hz-pano" ref={box} style={{ height }} data-testid="horizon-pano">
      <svg width={W} height={H} viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t('limits.pano')} onPointerMove={move} onPointerUp={() => setDrag(null)} onPointerCancel={() => setDrag(null)}>
        <rect className="hz-sky" x="0" y="0" width={W} height={H} onPointerDown={add} />
        {[15, 30, 45, 60, 75].map((a) => <g key={a}><line className="hz-grid" x1="0" x2={W} y1={y(a)} y2={y(a)} /><text className="hz-label" x="4" y={y(a) - 3}>{a}°</text></g>)}
        {line.length > 0 && <polygon className="hz-ground" points={`0,${H} ${line.join(' ')} ${W},${H}`} onPointerDown={add} />}
        {paths.map((p) => {
          // a path is solid where the target is seen, dashed where the ground hides it; a jump through north breaks it
          const parts: { hid: boolean; pts: string[] }[] = []
          p.pts.forEach((s, i) => {
            if (s.alt < 0) return
            const hid = s.alt < (altAt(points, s.az) ?? 0)
            const last = parts[parts.length - 1]
            const jump = i > 0 && Math.abs(s.az - p.pts[i - 1].az) > 180
            const pt = `${x(s.az).toFixed(1)},${y(s.alt).toFixed(1)}`
            if (!last || jump) parts.push({ hid, pts: [pt] })
            else if (last.hid !== hid) { last.pts.push(pt); parts.push({ hid, pts: [pt] }) } else last.pts.push(pt)
          })
          const high = p.pts.reduce((a, b) => (b.alt > a.alt ? b : a), p.pts[0])
          return (
            <g key={p.id} className="hz-path" data-colour={targetColour(p.n)}>
              {parts.map((q, i) => <polyline key={i} points={q.pts.join(' ')} data-hidden={q.hid ? '' : undefined} />)}
              {p.pts.filter((s) => s.alt > 5 && Math.round(s.t / 600) % 12 === 0).map((s) => <g key={s.t}><circle cx={x(s.az)} cy={y(s.alt)} r="2.5" /><text className="hz-label" x={x(s.az) + 4} y={y(s.alt) - 4}>{clock(s.t, tz).slice(0, 2)}</text></g>)}
              {high.alt > 5 && <g><circle className="hz-disc" cx={x(high.az)} cy={y(high.alt) - 2} r="9" /><text className="hz-num" x={x(high.az)} y={y(high.alt) + 2}>{p.n}</text></g>}
            </g>
          )
        })}
        {line.length > 0 && <polyline className="hz-line" points={line.join(' ')} />}
        {points.filter((p) => p.name).map((p) => <text key={p.az_deg} className="hz-label" textAnchor="middle" x={Math.min(Math.max(x(p.az_deg), 24), W - 24)} y={Math.min(y(p.alt_deg) + 18, base - 4)}>{p.name}</text>)}
        {points.map((p, i) => (
          <g key={i}>
            <circle className={selected === i ? 'hz-point on' : 'hz-point'} cx={x(p.az_deg)} cy={y(p.alt_deg)} r={onChange ? (selected === i ? 8 : 5) : 2} />
            {onChange && <circle className="hz-hit" data-testid="horizon-point" data-az={p.az_deg} data-alt={p.alt_deg} cx={x(p.az_deg)} cy={y(p.alt_deg)} r="14"
              onPointerDown={(e) => { e.stopPropagation(); (e.target as Element).releasePointerCapture?.(e.pointerId); box.current?.querySelector('svg')?.setPointerCapture(e.pointerId); onSelect?.(i); setDrag(i) }} />}
          </g>
        ))}
        {AZ_LABELS.map((k, i) => <text key={i} className="hz-az" textAnchor={i === 0 ? 'start' : i === 8 ? 'end' : 'middle'} x={(i / 8) * W} y={H - 5}>{t(`limits.az_${k}`)}</text>)}
      </svg>
    </div>
  )
}

/** "azimuth altitude" per line, as NINA, Stellarium and APT write it; `#` and words are skipped. */
export function parseHorizon(text: string): Point[] {
  const out = new Map<number, Point>()
  for (const raw of text.split(/\r?\n/)) {
    const [a, b] = raw.split('#')[0].trim().split(/[\s,;]+/).map(Number)
    if (!Number.isFinite(a) || !Number.isFinite(b) || a < 0 || a > 360) continue
    const az = Math.round((a % 360) * 10) / 10
    out.set(az, { az_deg: az, alt_deg: Math.round(Math.min(Math.max(b, 0), 89) * 10) / 10 })
  }
  return sortPoints([...out.values()])
}

/** A long file is thinned evenly to what the box keeps. */
const thin = (p: Point[]) => (p.length <= MAX_POINTS ? p : Array.from({ length: MAX_POINTS }, (_, i) => p[Math.floor((i * p.length) / MAX_POINTS)]))

export function HorizonEditor({ status, done }: { status: Status | null; done: () => void }) {
  const stored = useHorizon()
  const [draft, setDraft] = useState<Point[] | null>(null)
  const points = draft ?? stored.points
  const [selected, setSelected] = useState<number | null>(null)
  const [view, setView] = useState<'picture' | 'list'>('picture')
  const [targets, setTargets] = useState(true)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const file = useRef<HTMLInputElement>(null)
  const paths = usePaths(status)
  const tz = status?.server_tz?.name
  const sel = selected !== null ? points[selected] : null
  const edit = (next: Point[], at: number | null = selected) => { setDraft(next); setSelected(at) }
  const patch = (p: Partial<Point>) => {
    if (selected === null || !sel) return
    const next = points.map((q, i) => (i === selected ? { ...q, ...p } : q))
    const sorted = sortPoints(next)
    edit(sorted, sorted.indexOf(next[selected]))
  }
  const pointing = status?.mount?.pointing
  const site = status?.site
  // where the mount points, in altitude and azimuth: its own, or worked out from its coordinates and the site
  const aim = pointing ? (pointing.altitude_deg != null && pointing.azimuth_deg != null ? { alt: pointing.altitude_deg, az: pointing.azimuth_deg }
    : site ? altAz(pointing.ra_hours, pointing.dec_deg, site.latitude, site.longitude, (status?.server_time_unix_ms ?? Date.now()) / 1000) : null) : null
  const toAim = () => {
    if (!aim) return
    const az = clampAz(aim.az), alt = clampAlt(aim.alt)
    if (selected !== null) { patch({ az_deg: points.some((q, i) => i !== selected && q.az_deg === az) ? sel!.az_deg : az, alt_deg: alt }); return }
    const next = sortPoints([...points.filter((q) => q.az_deg !== az), { az_deg: az, alt_deg: alt }]).slice(0, MAX_POINTS)
    edit(next, next.findIndex((q) => q.az_deg === az))
  }
  const save = async () => {
    setBusy(true); setErr(null)
    try { await saveHorizon(points); done() } catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
    setBusy(false)
  }
  const exportFile = () => {
    const a = document.createElement('a')
    a.href = URL.createObjectURL(new Blob([points.map((p) => `${p.az_deg} ${p.alt_deg}`).join('\n') + '\n'], { type: 'text/plain' }))
    a.download = 'horizon.txt'
    a.click()
    window.setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  }
  const said = changes(paths, points, tz)
  return (
    <div className="hz-editor" data-testid="horizon-editor">
      <div className="hz-bar">
        <div className="tg-switch" role="group" aria-label={t('limits.view')}>
          {(['picture', 'list'] as const).map((v) => <button key={v} type="button" aria-pressed={view === v} data-testid={`horizon-view-${v}`} onClick={() => setView(v)}>{t(`limits.view_${v}`)}</button>)}
        </div>
        {paths.length > 0 && <button type="button" className="ds-chip" aria-pressed={targets} data-testid="horizon-targets" onClick={() => setTargets(!targets)}>{t('limits.tonights_targets')}{paths.map((p) => <TargetDisc key={p.id} n={p.n} hidden />)}</button>}
        <span className="hz-spring" />
        <button type="button" onClick={() => file.current?.click()}>{t('limits.import')}</button>
        <input ref={file} type="file" accept=".txt,.hrz,.csv,text/plain" hidden data-testid="horizon-file" onChange={(e) => {
          const f = e.target.files?.[0]
          e.target.value = ''
          if (!f) return
          void f.text().then((text) => { const p = parseHorizon(text.slice(0, 200_000)); if (p.length) { setErr(null); edit(thin(p), null) } else setErr(t('limits.import_bad')) })
        }} />
        <Menu label={t('limits.more')} text={'\u22ef'} testid="horizon-menu">{(close) => (
          <div className="plan-actions-list">
            <button type="button" role="menuitem" disabled={points.length === 0} onClick={() => { close(); exportFile() }}>{t('limits.export')}</button>
            <button type="button" role="menuitem" disabled={points.length === 0} data-testid="horizon-clear" onClick={() => { close(); edit([], null) }}>{t('limits.clear')}</button>
          </div>
        )}</Menu>
      </div>
      {view === 'picture' ? (
        <>
          <Panorama points={points} paths={targets ? paths : []} selected={selected} onSelect={setSelected} onChange={edit} height={270} tz={tz} />
          <p className="hint-text">{t('limits.pano_help')}</p>
        </>
      ) : (
        <div className="hz-list" data-testid="horizon-list">
          <table>
            <thead><tr><th>{t('limits.azimuth')}</th><th>{t('limits.altitude')}</th><th>{t('limits.stretch')}</th></tr></thead>
            <tbody>{points.map((p, i) => (
              <tr key={`${i}-${p.az_deg}`} aria-selected={selected === i}>
                <td><button type="button" className="linklike" onClick={() => setSelected(i)}>{t('limits.degrees', { value: String(p.az_deg) })}</button></td>
                <td>{t('limits.degrees', { value: String(p.alt_deg) })}</td>
                <td>{p.name ?? ''}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      )}
      <div className="sblock" data-testid="horizon-point-box">
        {sel ? (
          <div className="hz-row">
            <b>{t('limits.point', { n: selected! + 1 })}</b><span className="hint-text">{t('limits.point_of', { count: points.length })}</span>
            <input type="text" aria-label={t('limits.stretch')} maxLength={MAX_NAME} data-testid="horizon-name" value={sel.name ?? ''} onChange={(e) => patch({ name: e.target.value })} />
            <span className="hz-spring" />
            <button type="button" data-testid="horizon-delete" onClick={() => edit(points.filter((_, i) => i !== selected), null)}>{t('limits.delete')}</button>
          </div>
        ) : (
          <div className="hz-row"><span className="hint-text">{t('limits.no_point')}</span><span className="hz-spring" />
            <button type="button" data-testid="horizon-add" disabled={points.length >= MAX_POINTS} onClick={() => {
              const az = Array.from({ length: 36 }, (_, i) => i * 10).find((a) => !points.some((p) => p.az_deg === a)) ?? 5
              const next = sortPoints([...points, { az_deg: az, alt_deg: clampAlt(altAt(points, az) ?? 10) }])
              edit(next, next.findIndex((p) => p.az_deg === az))
            }}>{t('limits.add_point')}</button>
          </div>
        )}
        <div className="hz-fields">
          {sel && <>
            <Field label={t('limits.azimuth')}>{(id) => <NumInput id={id} inputMode="numeric" min={0} max={359} data-testid="horizon-az" value={sel.az_deg} onValue={(s) => { if (s.trim() === '' || !Number.isFinite(Number(s))) return; const v = clampAz(Number(s)); if (!points.some((q, i) => i !== selected && q.az_deg === v)) patch({ az_deg: v }) }} />}</Field>
            <Field label={t('limits.altitude')}>{(id) => <NumInput id={id} inputMode="numeric" min={0} max={89} data-testid="horizon-alt" value={sel.alt_deg} onValue={(s) => { if (s.trim() !== '' && Number.isFinite(Number(s))) patch({ alt_deg: clampAlt(Number(s)) }) }} />}</Field>
          </>}
          <button type="button" data-testid="horizon-aim" disabled={!aim} aria-describedby={aim ? undefined : 'hz-aim-why'} onClick={toAim}>{t('limits.aim')}</button>
          {!aim && <p className="hint-text gate-why" id="hz-aim-why">{t('limits.aim_why')}</p>}
        </div>
      </div>
      {said.length > 0 && (
        <div className="sblock" data-testid="horizon-changes">
          <h4>{t('limits.changes')}</h4>
          <p className="hz-said">{said.map((s) => <span key={s.n}><TargetDisc n={s.n} hidden /> {s.text} </span>)}</p>
        </div>
      )}
      <ErrorLine error={err} />
      <div className="hz-foot">
        <span className="hint-text" data-testid="horizon-count">{t('limits.count', { count: points.length, max: MAX_POINTS })}</span>
        <span className="hz-spring" />
        <button type="button" data-testid="horizon-cancel" onClick={done}>{t('limits.cancel')}</button>
        <button type="button" className="primary" data-testid="horizon-save" disabled={busy || draft === null} onClick={() => void save()}>{t('limits.save')}</button>
      </div>
    </div>
  )
}

/** The block of Settings > Site and clock: the horizon as a small picture, what it has, and the way to edit it. */
export function HorizonBlock({ phone, edit }: { phone: boolean; edit: () => void }) {
  const { points, loaded } = useHorizon()
  const named = points.filter((p) => p.name).sort((a, b) => b.alt_deg - a.alt_deg).slice(0, 2)
  return (
    <div className="sblock" data-testid="horizon-block">
      <h4>{t('limits.title')}<span className="hz-spring" />{loaded && <span className={`badge${points.length ? ' ok' : ''}`}>{t(points.length ? 'limits.drawn' : 'limits.not_drawn')}</span>}</h4>
      {points.length > 0 ? <Panorama points={points} height={110} /> : <p className="hint-text">{t('limits.empty')}</p>}
      {points.length > 0 && <p className="hint-text" data-testid="horizon-summary">{t('limits.summary', { count: points.length })}{named.length > 0 && ` ${t('limits.highest', { list: named.map((p) => t('limits.highest_one', { name: p.name!, alt: String(Math.round(p.alt_deg)) })).join('; ') })}`}</p>}
      <div className="btnrow">
        <button type="button" data-testid="horizon-edit" disabled={phone} aria-describedby={phone ? 'hz-phone-why' : undefined} onClick={edit}>{t(points.length ? 'limits.edit' : 'limits.draw')}</button>
      </div>
      {phone && <p className="hint-text gate-why" id="hz-phone-why">{t('limits.phone_why')}</p>}
      <p className="hint-text">{t('limits.block_note')}</p>
    </div>
  )
}
