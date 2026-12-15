import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { setRegionPending } from '../messages'
import { centreRect, dataNote, Field, fullRect, halfRect, isFull, isPending, LockId, LOCKS, lockRatio, Limits, Rect, reshape, Sensor, setField } from '../region'
import { t as tx, rich } from '../i18n'

/** Why choosing a region is not possible right now, or null when it is. Shared by every button that starts it. */
export function regionWhy(status: Status | null): string | null {
  if (!status?.camera) return tx('regionpanel.open_a_camera_first')
  if (!status.roi) return tx('regionpanel.this_camera_cannot_read_out')
  if (status.capture.state !== 'idle') return tx('regionpanel.not_while_recording_or_capturing')
  if (status.guiding?.state === 'calibrating') return tx('regionpanel.not_while_calibrating')
  return null
}

type Sel = { rect: Rect; prev: Rect; lock: LockId; ratio: number | null; notes: Partial<Record<Field, string>> }

export type RegionApi = {
  active: boolean
  /** the picture is the whole sensor, so the selection can be drawn on it */
  ready: boolean
  sel: Sel | null
  limits: Limits | null
  sensor: Sensor | null
  /** the part of the sensor the picture covers (differs from the sensor when binned: the largest region the camera takes) */
  view: Sensor | null
  busy: boolean
  err: string | null
  /** the chosen region differs from the one the camera reads: it is not applied yet */
  pending: boolean
  /** one line to show after Apply */
  done: string | null
  start: () => void
  cancel: () => void
  apply: () => void
  update: (r: Rect) => void
  setLock: (id: LockId) => void
  edit: (f: Field, raw: number) => void
  centre: () => void
  full: () => void
  dismissDone: () => void
  fullFrameNow: () => void
}

/** The region is chosen in picture pixels (what is on the screen, binned); the camera takes sensor pixels: times the binning. */
const toRoiBody = (r: Rect, bin: number) => ({ x: r.x * bin, y: r.y * bin, width: r.w * bin, height: r.h * bin })

/**
 * Choosing a region of interest. Starting puts the camera on its whole sensor (the earlier region is remembered), so the picture is what the
 * selection is drawn on. Apply sends the region and leaves; Cancel puts the earlier region back.
 */
export function useRegion(status: Status | null): RegionApi {
  const [sel, setSel] = useState<Sel | null>(null)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [done, setDone] = useState<string | null>(null)
  const roi = status?.roi
  const cam = status?.camera
  // Everything here is in PICTURE pixels: at 3x3 on a 3008 pixel sensor the whole picture is 1000 x 1000, and a region is a part of that.
  // The camera takes sensor pixels (times the binning), so the steps, the sensor and the current region are divided by it, and Apply multiplies.
  const bin = Math.max(1, cam?.binning ?? 1)
  const div = (v: number) => Math.max(1, Math.round(v / bin))
  const limits: Limits | null = roi ? { step_x: div(roi.limits.step_x), step_y: div(roi.limits.step_y), step_w: div(roi.limits.step_w), step_h: div(roi.limits.step_h), min_w: div(roi.limits.min_w), min_h: div(roi.limits.min_h) } : null
  const sensor = roi ? { w: Math.floor(roi.sensor_width / bin), h: Math.floor(roi.sensor_height / bin) } : null
  const roiB: Rect | null = roi ? { x: Math.round(roi.x / bin), y: Math.round(roi.y / bin), w: Math.round(roi.width / bin), h: Math.round(roi.height / bin) } : null
  // the picture is the whole sensor at the current binning: the region is the largest the camera takes (from the corner) and the frame is that
  const ready = !!(sel && roiB && sensor && limits && cam && isFull(roiB, sensor, limits) && cam.width === roiB.w && cam.height === roiB.h)
  /** The part of the sensor the picture shows (picture pixels): what the selection is drawn against. */
  const view = roiB && ready ? { w: roiB.w, h: roiB.h } : null
  /** What the camera reads now, when the region being chosen is not that yet (Apply was not pressed): a recording uses this one. */
  const pending = sel && ready && roiB && isPending(sel.rect, roiB) ? roiB : null
  const pendingSig = pending ? `${pending.w}×${pending.h}` : null
  // the status bar says it too, because the Record tab (and its plan) is out of sight while choosing and the record button is not
  useEffect(() => { setRegionPending(pendingSig == null ? null : { size: pendingSig }) }, [pendingSig])
  useEffect(() => () => setRegionPending(null), [])

  useEffect(() => { // the message after Apply goes by itself
    if (!done) return
    const t = window.setTimeout(() => setDone(null), 15_000)
    return () => window.clearTimeout(t)
  }, [done])

  // a capture starting while choosing ends the choice: the region cannot change under a recording
  const capturing = status != null && status.capture.state !== 'idle'
  useEffect(() => { if (capturing && sel) { setSel(null); setErr(null) } }, [capturing, sel])

  const start = () => {
    if (!roi || !limits || !sensor || sel || busy) return
    const prev: Rect = roiB!
    const init = isFull(prev, sensor, limits) ? halfRect(limits, sensor) : prev
    setErr(null); setDone(null)
    setSel({ rect: init, prev, lock: 'free', ratio: null, notes: {} })
    if (!isFull(prev, sensor, limits)) {
      setBusy(true)
      api('PUT', '/camera/roi', { fraction: 1 })
        .catch((e) => { setSel(null); setErr((e as Error).message) })
        .finally(() => setBusy(false))
    }
  }

  const leave = async (restore: boolean) => {
    const s = sel
    if (!s || busy) return
    setBusy(true)
    try {
      if (restore && sensor && limits && !isFull(s.prev, sensor, limits)) await api('PUT', '/camera/roi', toRoiBody(s.prev, bin))
      setSel(null); setErr(null)
    } catch (e) {
      setErr((e as Error).message)
    } finally { setBusy(false) }
  }

  const apply = async () => {
    if (!sel || busy || !ready) return
    setBusy(true)
    try {
      const eff = await api<{ x: number; y: number; width: number; height: number }>('PUT', '/camera/roi', toRoiBody(sel.rect, bin))
      const r: Rect = { x: Math.round(eff.x / bin), y: Math.round(eff.y / bin), w: Math.round(eff.width / bin), h: Math.round(eff.height / bin) }
      setDone(`Region set: ${r.w}×${r.h}${isFull(r, sensor!, limits!) ? '' : tx('regionpanel.at_value_y', { value: r.x, y: r.y })}, ${dataNote(r, sensor!)}.`)
      setSel(null); setErr(null)
    } catch (e) {
      setErr((e as Error).message)
    } finally { setBusy(false) }
  }

  const patch = (rect: Rect, notes: Sel['notes'] = {}) => setSel((s) => (s ? { ...s, rect, notes } : s))

  return {
    active: !!sel, ready, sel, limits, sensor, view, busy, err, done, pending: !!pending,
    start,
    cancel: () => { void leave(true) },
    apply: () => { void apply() },
    update: (r) => patch(r),
    setLock: (id) => {
      if (!sel || !limits || !sensor) return
      const ratio = lockRatio(id, sel.rect, sensor)
      setSel({ ...sel, lock: id, ratio, rect: ratio == null ? sel.rect : reshape(sel.rect, ratio, limits, sensor), notes: {} })
    },
    edit: (f, raw) => {
      if (!sel || !limits || !sensor) return
      const r = setField(sel.rect, f, raw, sel.ratio, limits, sensor)
      patch(r.rect, r.note ? { [f]: r.note } : {})
    },
    centre: () => { if (sel && limits && sensor) patch(centreRect(sel.rect, limits, sensor)) },
    full: () => { if (sel && limits && sensor) { setSel({ ...sel, lock: 'free', ratio: null, rect: fullRect(limits, sensor), notes: {} }) } },
    dismissDone: () => setDone(null),
    fullFrameNow: () => { setDone(null); api('PUT', '/camera/roi', { fraction: 1 }).catch((e) => setErr((e as Error).message)) },
  }
}

/** The numeric fields, the aspect lock and the buttons. Replaces the tab's controls while choosing, under the picture and never over it. */
export function RegionPanel({ region }: { region: RegionApi }) {
  const { sel, limits, sensor } = region
  const [editing, setEditing] = useState<{ f: Field; text: string } | null>(null)
  const panel = useRef<HTMLDivElement>(null)
  if (!sel || !limits || !sensor) return null
  const { rect } = sel
  const value = (f: Field) => (editing?.f === f ? editing.text : String(f === 'x' ? rect.x : f === 'y' ? rect.y : f === 'w' ? rect.w : rect.h))
  const commit = (f: Field) => {
    if (editing?.f !== f) return
    const raw = editing.text.trim() === '' ? NaN : Number(editing.text)
    setEditing(null)
    region.edit(f, raw)
  }
  const FIELDS: { f: Field; label: string; step: number }[] = [
    { f: 'x', label: 'X', step: limits.step_x }, { f: 'y', label: 'Y', step: limits.step_y },
    { f: 'w', label: tx('regionpanel.width'), step: limits.step_w }, { f: 'h', label: tx('regionpanel.height'), step: limits.step_h },
  ]
  const notes = FIELDS.map((x) => sel.notes[x.f]).filter((n): n is string => !!n)
  const onKey = (e: React.KeyboardEvent) => { if (e.key === 'Escape') { e.preventDefault(); region.cancel() } }
  const waiting = !region.ready
  return (
    <div className="region-panel" ref={panel} onKeyDown={onKey} data-testid="region-panel">
      <h2 className="region-title">{tx('regionpanel.choose_the_region')}</h2>
      <p className="hint-text region-help">{waiting ? tx('regionpanel.switching_to_the_whole_sensor') : tx('regionpanel.drag_the_box_to_move')}</p>
      <div className="region-fields" role="group" aria-label={tx('regionpanel.region_in_picture_pixels')}>
        {FIELDS.map(({ f, label, step }) => (
          <div key={f} className="region-field">
            <label htmlFor={`region-${f}`}>{label}</label>
            <input id={`region-${f}`} type="text" inputMode="numeric" pattern="[0-9]*" autoComplete="off" value={value(f)} aria-describedby={sel.notes[f] ? 'region-notes' : undefined} aria-invalid={sel.notes[f] ? true : undefined}
              data-step={step}
              onFocus={(e) => { setEditing({ f, text: value(f) }); e.currentTarget.select() }}
              onChange={(e) => setEditing({ f, text: e.target.value.replace(/[^0-9-]/g, '') })}
              onBlur={() => commit(f)}
              onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); commit(f) } }} />
          </div>
        ))}
      </div>
      <div id="region-notes" className="region-notes" role="status" aria-live="polite">{notes.map((n) => <p key={n} className="warn-line">{rich('regionpanel.adjusted_number', { number: n })}</p>)}</div>
      <div className="region-lock">
        <label htmlFor="region-lock">{tx('regionpanel.aspect_lock')}</label>
        <select id="region-lock" value={sel.lock} onChange={(e) => region.setLock(e.target.value as LockId)}>
          {LOCKS.map((l) => <option key={l.id} value={l.id}>{l.label}</option>)}
        </select>
      </div>
      <div className="region-btns">
        <button type="button" onClick={region.centre}>{tx('regionpanel.centre')}</button>
        <button type="button" onClick={region.full}>{tx('regionpanel.full_frame')}</button>
        <button type="button" onClick={region.cancel} disabled={region.busy}>{tx('regionpanel.cancel')}</button>
      </div>
      <div className="region-apply">
        <p className={`region-result${region.pending ? ' warn-line' : ''}`} data-testid="region-result" data-pending={region.pending ? 'true' : 'false'} role="status">{rich(region.pending ? 'regionpanel.not_applied_yet_will_read_w_h_at' : 'regionpanel.will_read_w_h_at', { w: rect.w, h: rect.h, value: rect.x, y: rect.y, rect: dataNote(rect, sensor) })}</p>
        {region.err && <div className="err" role="alert">{region.err}</div>}
        <button type="button" className="primary" onClick={region.apply} disabled={waiting || region.busy} aria-describedby={waiting ? 'region-help-wait' : undefined}>{tx('regionpanel.apply_region')}</button>
        {waiting && <span id="region-help-wait" className="sr-only">{tx('regionpanel.waiting_for_the_whole_sensor')}</span>}
      </div>
    </div>
  )
}

/** The line shown after Apply: what was set, and a way back to the whole sensor. */
export function RegionDone({ region }: { region: RegionApi }) {
  if (!region.done) return null
  return (
    <div className="region-done" role="status" data-testid="region-done">
      <span>{region.done}</span>
      <button type="button" onClick={region.fullFrameNow}>{tx('regionpanel.full_frame')}</button>
      <button type="button" className="quiet" onClick={region.dismissDone} aria-label={tx('regionpanel.dismiss_the_message')}>{tx('regionpanel.dismiss')}</button>
    </div>
  )
}
