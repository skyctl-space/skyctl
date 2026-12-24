// Review: what the night made (mockup deep-sky/visual/09-review). One page per target (light kept per filter against the plan and the goal, every
// frame as one bar, left-out frames with *Put back*), tonight's targets and darks, and where the files are. It is not a file manager: that is in
// Settings > Storage.
import { useBoxSrc } from '../../fleet/boxSrc'
import { useEffect, useMemo, useState, useSyncExternalStore } from 'react'
import { api } from '../../api'
import { openSettings } from '../../boxsettings/route'
import { gb, useStorage } from '../../components/Storage'
import { Modal } from '../../components/Modal'
import { ErrorLine } from '../../components/ui'
import type { Library } from '../../components/CalibrationModal'
import { t } from '../../i18n'
import { goTo } from '../../shell/route'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { formatTime } from '../../timeofday'
import { showPlans, useCheck, usePlans, type PlanTargetDoc } from '../plan/api'
import { TargetDisc, targetColour } from '../TargetDisc'
import { activeBlocks } from '../capture/model'
import { FilterMark } from '../monitor/Chips'
import { filterTone } from '../monitor/data'
import {
  bestOf, foldersOf, forget, keptLight, keyOf, nightOf, plannedLight, runsOf, span, stripOf, targetState, thumbUrl, totalOf, useNightFrames, useProgress,
  type Light, type NightFrame, type TargetProgress,
} from './data'
import { openGoal } from '../sequence/goal'
import { MosaicLayout, PanelLight } from './Mosaic'
import { baseId, labelOf, mosaicOf, panelsOf } from '../mosaic/model'
import { checkTarget } from '../plan/api'
import './review.css'

/** The frames that belong to no target of the plan (*Save N frames*, another plan): their own row in Tonight. */
const OTHER = 'other'

// what the person looks at, shared by the three cards (a store, so they never read each other's state)
interface Choice { night: string | null; target: string | null; frame: string | null; panel: string | null }
let choice: Choice = { night: null, target: null, frame: null, panel: null }
const listeners = new Set<() => void>()
const choose = (p: Partial<Choice>) => { choice = { ...choice, ...p }; listeners.forEach((f) => f()) }
const useChoice = () => useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => choice)
// a Put back in one card is news for all of them
let puts = 0
const putListeners = new Set<() => void>()
const usePuts = () => useSyncExternalStore((f) => { putListeners.add(f); return () => { putListeners.delete(f) } }, () => puts)
const putDone = () => { puts++; putListeners.forEach((f) => f()) }

const size = (b: number) => (b >= 1e9 ? gb(b) : t('deepsky.review.mb', { value: (b / 1e6).toFixed(1) }))
const filterName = (f: string) => f || t('deepsky.review.no_filter')
const dayLabel = (night: string) => formatTime(new Date(`${night}T12:00:00`), { day: 'numeric', month: 'short' })
const clock = (iso: string | null) => {
  if (!iso) return ''
  const ms = Date.parse(iso.endsWith('Z') ? iso : `${iso}Z`)
  return Number.isFinite(ms) ? formatTime(new Date(ms), { hour: '2-digit', minute: '2-digit' }) : iso
}
function reason(f: NightFrame): string {
  if (f.left_out?.reason === 'no_stars') return t('deepsky.review.why_no_stars')
  const p = { hfr: f.hfr_px != null ? f.hfr_px.toFixed(1) : '–', stars: f.stars }
  return f.left_out?.reason === 'large_stars' ? t('deepsky.review.why_large_stars', p) : t('deepsky.review.why_few_stars', p)
}

/** Everything the three cards read. The box is asked once for each answer (`data.ts`). */
function useReview(c: PanelCtx) {
  const plans = usePlans()
  useEffect(() => { showPlans() }, [])
  const pick = useChoice()
  const putCount = usePuts()
  const s = c.status
  const live = `${s?.filter_plan?.frames_done ?? 0}|${s?.plan_run?.state ?? ''}|${s?.plan_run?.target_id ?? ''}|${s?.hand_run?.run_id ?? ''}${s?.hand_run?.state ?? ''}|${putCount}`
  const [measured, setMeasured] = useState(0)
  const progress = useProgress(plans.doc?.id ?? null, `${live}|${plans.doc?.rev ?? ''}|${measured}`)
  const runs = runsOf(progress, s)
  const nights = [...new Set(runs.map((r) => r.night))]
  const tonight = nightOf(s?.server_time_unix_ms ?? Date.now())
  const night = pick.night && nights.includes(pick.night) ? pick.night : nights[nights.length - 1] ?? null
  const runIds = runs.filter((r) => r.night === night).map((r) => r.id)
  const { frames, pending, reload } = useNightFrames(runIds, live)
  // once everything is measured the sums across nights are read again (a frame nobody had measured counted as kept)
  useEffect(() => { if (pending === 0) setMeasured(frames.length) }, [pending, frames.length])
  const targets = plans.doc?.form.targets ?? []
  const planObjects = new Set(targets.map((x) => x.object.id))
  const framesOf = (id: string) => (id === OTHER ? frames.filter((f) => !f.objectId || !planObjects.has(f.objectId)) : frames.filter((f) => f.objectId === targets.find((x) => x.id === id)?.object.id))
  const hasOther = framesOf(OTHER).length > 0
  const running = s?.plan_run?.target_id ? baseId(s.plan_run.target_id) : null
  const ids = [...targets.map((x) => x.id), ...(hasOther ? [OTHER] : [])]
  const target = pick.target && ids.includes(pick.target) ? pick.target
    : (running && ids.includes(running) ? running : ids.find((id) => framesOf(id).length > 0) ?? ids[0] ?? null)
  const doc = targets.find((x) => x.id === target)
  return { plans, pick, progress, nights, night, tonight, runIds, frames, pending, reload, targets, framesOf, hasOther, target, doc }
}
type Review = ReturnType<typeof useReview>

async function download(frames: NightFrame[]): Promise<void> {
  const r = await api<{ token: string }>('POST', '/files/archive', { folders: foldersOf(frames) })
  const a = document.createElement('a')
  a.href = `/api/files/archive?token=${encodeURIComponent(r.token)}`
  a.download = ''
  document.body.appendChild(a); a.click(); a.remove()
}

/** A frame's small picture; the box makes it when asked, and may say "later" (a high-rate recording). */
function Thumb({ f, large, alt }: { f: NightFrame; large?: boolean; alt: string }) {
  const [bad, setBad] = useState(false)
  const url = useBoxSrc(thumbUrl(f, large))
  useEffect(() => { setBad(false) }, [url])
  return bad ? <span className="rv-nothumb">{t('deepsky.review.no_picture')}</span> : url ? <img src={url} alt={alt} loading="lazy" onError={() => setBad(true)} /> : null
}

function Bar({ filter, kept, earlier, whole, label, plan }: { filter: string; kept: number; earlier: number; whole: number; label: string; plan?: boolean }) {
  const pct = (v: number) => `${whole > 0 ? Math.min(100, (v / whole) * 100) : 0}%`
  return (
    <div className="rv-bar" data-testid={plan ? 'ds-review-bar' : 'ds-review-goal'}>
      <span className="rv-filter">{filter ? <FilterMark name={filter} /> : filterName(filter)}</span>
      <span className="rv-track" data-filter={filterTone(filter) ?? undefined} aria-hidden="true">
        {plan && <i className="rv-plan" />}
        {earlier > 0 && <i className="rv-earlier" style={{ width: pct(earlier) }} />}
        <i style={{ left: pct(earlier), width: pct(Math.min(kept, Math.max(0, whole - earlier))) }} />
      </span>
      <span className="rv-n">{label}</span>
    </div>
  )
}

/** Tonight's light per filter against the plan (hatched: still to come), and the light of every night against the goal. */
function Integration({ r, frames, progress, phone }: { r: Review; frames: NightFrame[]; progress: TargetProgress | undefined; phone: boolean }) {
  const check = useCheck(false)
  const isTonight = r.night === r.tonight
  const kept = keptLight(frames)
  const planned = isTonight ? plannedLight(r.doc) : {}
  const filters = [...new Set([...Object.keys(planned), ...Object.keys(kept)])]
  const ends = check?.targets.find((x) => x.id === r.doc?.id)?.end?.t
  const byNight = new Map<string, Light>()
  const all: Light = {}, chosen: Light = {}
  for (const n of progress?.nights ?? []) {
    const night = nightOf(Date.parse(n.started))
    const into = byNight.get(night) ?? {}
    for (const [f, v] of Object.entries(n.kept_s)) {
      into[f] = (into[f] ?? 0) + v
      all[f] = (all[f] ?? 0) + v
      if (night === r.night) chosen[f] = (chosen[f] ?? 0) + v
    }
    byNight.set(night, into)
  }
  const goals = progress?.goal_h ?? {}
  const goalFilters = [...new Set([...Object.keys(goals), ...Object.keys(all)])]
  const hasGoal = Object.keys(goals).length > 0
  return (
    <div className="rv-light">
      <p className="rv-big" data-testid="ds-review-kept"><b>{span(totalOf(kept))}</b> <span>{isTonight ? t('deepsky.review.kept_tonight') : t('deepsky.review.kept_that_night')}</span></p>
      {filters.map((f) => {
        const k = kept[f] ?? 0, p = planned[f] ?? 0
        return <Bar key={f} plan={p > 0} filter={f} kept={k} earlier={0} whole={p > 0 ? p : totalOf(kept)} label={p > 0 ? t('deepsky.review.of', { kept: span(k), total: span(p) }) : span(k)} />
      })}
      {totalOf(planned) > 0 && <p className="rv-why">{ends ? t('deepsky.review.hatched_until', { time: formatTime(new Date(ends * 1000), { hour: '2-digit', minute: '2-digit' }) }) : t('deepsky.review.hatched')}</p>}
      {progress && (
        <div className="rv-all" data-testid="ds-review-all">
          <p><b>{t('deepsky.review.all_nights')}</b> {hasGoal || phone || !r.doc
            ? <span className="rv-why">{hasGoal ? t('deepsky.review.goal', { goal: Object.entries(goals).map(([f, h]) => t('deepsky.review.goal_one', { time: span(h * 3600), filter: filterName(f) })).join(', ') }) : t('deepsky.review.no_goal')}</span>
            : <button type="button" className="linklike" data-testid="ds-review-no-goal" onClick={() => openGoal(r.doc!)}>{t('deepsky.review.no_goal')}</button>}</p>
          {goalFilters.map((f) => {
            const total = all[f] ?? 0, goal = (goals[f] ?? 0) * 3600
            return <Bar key={f} filter={f} kept={chosen[f] ?? 0} earlier={total - (chosen[f] ?? 0)} whole={goal > 0 ? goal : Math.max(1, ...Object.values(all))} label={goal > 0 ? t('deepsky.review.of', { kept: span(total), total: span(goal) }) : span(total)} />
          })}
          {byNight.size > 0 && <p className="rv-why">{[...byNight].slice(-3).map(([night, l]) => t('deepsky.review.night_light', { night: night === r.tonight ? t('deepsky.review.tonight_word') : dayLabel(night), time: span(totalOf(l)) })).join(' · ')}</p>}
        </div>
      )}
    </div>
  )
}

/** Every frame as one bar, as tall as the stars found: a cloud shows as a dip, a left-out frame is marked. Tap one, or step with the arrows. */
function Plot({ frames, selected }: { frames: NightFrame[]; selected: NightFrame | null }) {
  const max = Math.max(1, ...frames.map((f) => f.stars))
  const w = 100 / Math.max(1, frames.length)
  const at = selected ? frames.findIndex((f) => keyOf(f) === keyOf(selected)) : -1
  const go = (i: number) => { const f = frames[Math.max(0, Math.min(frames.length - 1, i))]; if (f) choose({ frame: keyOf(f) }) }
  return (
    <svg className="rv-plot" data-testid="ds-review-plot" viewBox="0 0 100 100" preserveAspectRatio="none" role="slider" tabIndex={0} aria-label={t('deepsky.review.plot')}
      aria-valuemin={1} aria-valuemax={frames.length} aria-valuenow={at + 1} aria-valuetext={selected ? t('deepsky.review.frame_at', { n: at + 1, stars: selected.stars }) : undefined}
      onKeyDown={(e) => { if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { e.preventDefault(); go(at + (e.key === 'ArrowRight' ? 1 : -1)) } }}
      onClick={(e) => { const box = e.currentTarget.getBoundingClientRect(); go(Math.floor(((e.clientX - box.left) / box.width) * frames.length)) }}>
      {frames.map((f, i) => {
        const h = Math.max(4, (f.stars / max) * 96)
        return <rect key={keyOf(f)} className={`${f.left_out ? 'out' : ''}${i === at ? ' on' : ''}`} x={i * w + w * 0.12} width={w * 0.76} y={100 - h} height={h} />
      })}
    </svg>
  )
}

function NightReview({ c }: { c: PanelCtx }) {
  const r = useReview(c)
  const [show, setShow] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [undo, setUndo] = useState<NightFrame | null>(null)
  const whole = r.target ? r.framesOf(r.target) : []
  const mz = mosaicOf(r.doc)
  const check = useCheck(!!c.status && c.status.capture.state !== 'idle')
  // a mosaic shows one panel's frames: the one chosen, else the run's, else the last that has any
  const panels = mz ? panelsOf(mz) : []
  const panel = mz ? panels.find((q) => q.id === r.pick.panel) ?? panels.find((q) => q.id === c.status?.plan_run?.panel?.id) ?? [...panels].reverse().find((q) => whole.some((f) => f.panel_id === q.id)) ?? panels[0] : undefined
  const all = panel ? whole.filter((f) => f.panel_id === panel.id) : whole
  const best = bestOf(all)
  const selected = all.find((f) => keyOf(f) === r.pick.frame) ?? null
  const shown = selected ?? best ?? all[all.length - 1] ?? null
  const n = (f: NightFrame) => all.findIndex((x) => keyOf(x) === keyOf(f)) + 1
  const number = r.targets.findIndex((x) => x.id === r.target) + 1
  const progress = r.progress.find((p) => p.id === r.target)
  const out = all.filter((f) => f.left_out)
  const listed = [...out.slice(0, 4), ...(selected?.left_out && !out.slice(0, 4).includes(selected) ? [selected] : [])]
  const strip = stripOf(all)
  const busy = !!c.status && c.status.capture.state !== 'idle'
  const keep = (f: NightFrame, on: boolean) => api('POST', `/run/${encodeURIComponent(f.runId)}/frames/keep`, { file: f.file, keep: on })
    .then(() => { setErr(null); setUndo(on ? f : null); forget(); putDone(); r.reload() }).catch((e: Error) => setErr(e.message))
  if (!r.night) {
    return (
      <div className="rv-empty" data-testid="ds-review-empty">
        <p data-why="">{t('deepsky.review.empty')}</p>
        {!c.phone && <button type="button" onClick={() => goTo('#/sequence')}>{t('deepsky.review.open_sequence')}</button>}
      </div>
    )
  }
  return (
    <div className="rv" data-testid="ds-review" data-colour={number > 0 ? targetColour(number) : undefined}>
      <div className="rv-head">
        {number > 0 && <TargetDisc n={number} />}
        <h3>{mz && r.doc ? t('mosaic.name', { name: r.doc.object.name, columns: String(mz.columns), rows: String(mz.rows) }) : r.doc?.object.name ?? (r.target === OTHER ? t('deepsky.review.other') : t('deepsky.review.no_target'))}</h3>
        <span className="rv-why">{r.night === r.tonight ? t('deepsky.review.tonight_so_far') : t('deepsky.review.on_night', { night: dayLabel(r.night) })}</span>
      </div>
      {mz && r.doc && panel ? (
        <div className="rv-top">
          <MosaicLayout target={r.doc} frames={whole} chosen={panel.id} onChoose={(id) => choose({ panel: id, frame: null })} />
          <div className="rv-right">
            <p className="rv-big" data-testid="ds-review-kept"><b>{span(totalOf(keptLight(whole)))}</b> <span>{r.night === r.tonight ? t('deepsky.review.kept_tonight') : t('deepsky.review.kept_that_night')}</span></p>
            {r.doc.goal_h && Object.keys(r.doc.goal_h).length > 0 && <p className="rv-why">{t('mosaic.goal_per_panel', { goal: Object.entries(r.doc.goal_h).map(([f, h]) => t('deepsky.review.goal_one', { time: span(h * 3600), filter: filterName(f) })).join(', ') })}</p>}
            <PanelLight target={r.doc} progress={progress} frames={whole} check={checkTarget(check, r.doc.id)} chosen={panel.id} onChoose={(id) => choose({ panel: id, frame: null })} />
            <div className="rv-actions">
              <button type="button" disabled={!shown} onClick={() => setShow(true)}>{t('deepsky.review.show_frame')}</button>
              <button type="button" data-testid="ds-review-download" disabled={busy || r.frames.length === 0} aria-describedby={busy ? 'rv-download-why' : undefined}
                onClick={() => { setErr(null); download(r.frames).catch((e: Error) => setErr(e.message)) }}>{t('deepsky.review.download_night')}</button>
            </div>
            {busy && <p className="rv-why" id="rv-download-why" data-why="">{t('deepsky.review.download_busy')}</p>}
          </div>
        </div>
      ) : (
      <div className="rv-top">
        <figure className="rv-pic" data-testid="ds-review-picture">
          {shown ? <Thumb f={shown} large alt={t('deepsky.review.picture_of', { n: n(shown) })} /> : <span className="rv-nothumb">{t('deepsky.review.no_frames')}</span>}
          {shown && <figcaption className="lv-chip">{shown === best ? t('deepsky.review.best', { n: n(shown), hfr: shown.hfr_px!.toFixed(1) }) : shown.hfr_px != null ? t('deepsky.review.chosen', { n: n(shown), hfr: shown.hfr_px.toFixed(1) }) : t('deepsky.review.chosen_no_stars', { n: n(shown) })}</figcaption>}
        </figure>
        <div className="rv-right">
          <Integration r={r} frames={all} progress={progress} phone={c.phone} />
          <div className="rv-actions">
            <button type="button" disabled={!shown} onClick={() => setShow(true)}>{t('deepsky.review.show_frame')}</button>
            <button type="button" data-testid="ds-review-download" disabled={busy || r.frames.length === 0} aria-describedby={busy ? 'rv-download-why' : undefined}
              onClick={() => { setErr(null); download(r.frames).catch((e: Error) => setErr(e.message)) }}>{t('deepsky.review.download_night')}</button>
          </div>
          {busy && <p className="rv-why" id="rv-download-why" data-why="">{t('deepsky.review.download_busy')}</p>}
        </div>
      </div>
      )}
      <ErrorLine error={err} />
      {r.pending > 0 && <p className="rv-why" role="status">{t('deepsky.history.measuring', { count: r.pending })}</p>}
      {all.length > 0 && (
        <>
          <div className="rv-line"><b>{panel ? t('mosaic.every_frame', { panel: labelOf(panel) }) : t('deepsky.review.every_frame')}</b><span className="rv-why" data-testid="ds-review-counts">{t('deepsky.review.counts', { kept: all.length - out.length, out: out.length })}</span></div>
          <Plot frames={all} selected={shown} />
          {undo && <p className="rv-why" role="status">{t('deepsky.review.put_back_done', { n: n(undo) })} <button type="button" className="linklike" onClick={() => void keep(undo, false)}>{t('deepsky.review.undo')}</button></p>}
          {listed.length > 0 && (
            <div className="rv-out">
              {listed.map((f) => (
                <div className="rv-row" key={keyOf(f)} data-testid="ds-review-leftout">
                  <button type="button" className="rv-row-name" onClick={() => choose({ frame: keyOf(f) })}><b>{t('deepsky.review.frame_time', { n: n(f), time: clock(f.t) })}</b><span>{reason(f)}</span></button>
                  {!c.phone && <button type="button" onClick={() => void keep(f, true)}>{t('deepsky.review.put_back')}</button>}
                </div>
              ))}
            </div>
          )}
          {out.length > 4 && <p className="rv-why">{t('deepsky.review.more_left_out', { count: out.length - 4 })}</p>}
          <div className="rv-film" data-testid="ds-review-strip" data-scrolls="">
            {strip.map((f) => (
              <button type="button" key={keyOf(f)} className={f.left_out ? 'out' : ''} aria-pressed={!!shown && keyOf(shown) === keyOf(f)} onClick={() => choose({ frame: keyOf(f) })}>
                <span className="rv-th"><Thumb f={f} alt="" /></span><i />
                <span>{f.left_out ? t('deepsky.review.strip_out', { n: n(f) }) : f === best ? t('deepsky.review.strip_best', { n: n(f) }) : n(f) === 1 ? t('deepsky.review.strip_first', { n: 1 }) : n(f) === all.length ? t('deepsky.review.strip_latest', { n: n(f) }) : n(f)}</span>
              </button>
            ))}
          </div>
        </>
      )}
      {/* a tablet held upright has no column beside the main area: the two side cards follow the page */}
      {c.size === 'tablet' && c.orientation === 'portrait' && (
        <div className="rv-beside" data-testid="ds-review-beside">
          <section aria-label={t('deepsky.p_review_tonight')}><h4>{t('deepsky.p_review_tonight')}</h4><TonightCard c={c} /></section>
          <section aria-label={t('deepsky.p_review_files')}><h4>{t('deepsky.p_review_files')}</h4><FilesCard c={c} /></section>
        </div>
      )}
      {show && shown && (
        <Modal title={t('deepsky.review.frame_time', { n: n(shown), time: clock(shown.t) })} onClose={() => setShow(false)} className="rv-modal">
          <div className="modal-view"><div className="modal-body">
            <Thumb f={shown} large alt={t('deepsky.review.picture_of', { n: n(shown) })} />
            <p className="rv-why">{[filterName(shown.filter), shown.exposure_s != null ? t('deepsky.review.seconds', { value: shown.exposure_s }) : '', shown.hfr_px != null ? t('deepsky.review.hfr', { hfr: shown.hfr_px.toFixed(2) }) : '', t('deepsky.review.stars', { count: shown.stars })].filter(Boolean).join(' · ')}</p>
            <p className="rv-why">{t('deepsky.review.picture_note')}</p>
          </div></div>
        </Modal>
      )}
    </div>
  )
}

/** The darks of the plan's exposures in the open camera's library: a badge, not a manager. */
function Darks({ c, targets }: { c: PanelCtx; targets: PlanTargetDoc[] }) {
  const camera = c.status?.camera?.name
  const [lib, setLib] = useState<Library | null>(null)
  useEffect(() => {
    if (!camera) { setLib(null); return }
    let alive = true
    api<Library>('GET', '/calibration').then((l) => { if (alive) setLib(l) }).catch(() => {})
    return () => { alive = false }
  }, [camera, c.status?.capture.state])
  const wanted = [...new Set(targets.filter((x) => x.enabled !== false).flatMap((x) => activeBlocks(x).map((b) => b.exposure_s)))].sort((a, b) => a - b)
  if (!lib || !lib.camera || wanted.length === 0) return null
  const have = (s: number) => lib.files.some((f) => f.kind === 'dark' && !f.flat_for && f.settings.exposure_us != null && Math.abs(f.settings.exposure_us / 1e6 - s) <= s * 0.01)
  const missing = wanted.filter((s) => !have(s)).length
  return (
    <div className="rv-target" data-testid="ds-review-darks">
      <span className="rv-target-text"><b>{t('deepsky.review.darks')}</b><span>{wanted.map((s) => t('deepsky.review.seconds', { value: s })).join(', ')}</span></span>
      <span className={`badge ${missing ? 'warn' : 'ok'}`}>{missing ? t('deepsky.review.missing', { count: missing }) : t('deepsky.review.state_done')}</span>
    </div>
  )
}

function TonightCard({ c }: { c: PanelCtx }) {
  const r = useReview(c)
  const rows = [...r.targets.map((x, i) => ({ id: x.id, number: i + 1, doc: x as PlanTargetDoc | undefined })), ...(r.hasOther ? [{ id: OTHER, number: 0, doc: undefined }] : [])]
  return (
    <div className="rv-tonight">
      {r.nights.length > 1 && (
        <div className="rv-nights" role="group" aria-label={t('deepsky.review.night')}>
          {r.nights.slice(-3).map((night) => <button type="button" key={night} aria-pressed={night === r.night} onClick={() => choose({ night, frame: null })}>{dayLabel(night)}</button>)}
        </div>
      )}
      {rows.length === 0 && <p className="hint-text">{t('deepsky.review.no_target')}</p>}
      {rows.map((row) => {
        const frames = r.framesOf(row.id)
        const kept = frames.filter((f) => !f.left_out)
        const planned = row.doc ? activeBlocks(row.doc).reduce((a, b) => a + b.count, 0) * (row.doc.rounds ?? 1) : 0
        const state = row.doc && r.plans.doc && r.night === r.tonight ? targetState(r.plans.doc, row.doc, c.status, kept.length, planned) : null
        const filters = [...new Set((frames.length ? frames.map((f) => f.filter) : row.doc ? activeBlocks(row.doc).map((b) => b.filter ?? '') : []).filter(Boolean))].join(', ')
        return (
          <button type="button" className="rv-target" key={row.id} data-testid="ds-review-target" aria-pressed={row.id === r.target} onClick={() => choose({ target: row.id, frame: null, panel: null })}>
            {row.number > 0 && <TargetDisc n={row.number} />}
            <span className="rv-target-text">
              <b>{row.doc?.object.name ?? t('deepsky.review.other')}</b>
              <span>{[filters, t('deepsky.review.kept_count', { count: kept.length }), kept.length ? span(totalOf(keptLight(frames))) : ''].filter(Boolean).join(' · ')}</span>
            </span>
            {state && <span className={`badge ${state === 'done' ? 'ok' : state === 'running' ? 'info' : ''}`}>{t(`deepsky.review.state_${state}`)}</span>}
          </button>
        )
      })}
      <Darks c={c} targets={r.targets} />
    </div>
  )
}

function FilesCard({ c }: { c: PanelCtx }) {
  const r = useReview(c)
  const { data } = useStorage()
  const cur = data?.current
  const bytes = useMemo(() => r.frames.reduce((a, f) => a + (f.size ?? 0), 0), [r.frames])
  return (
    <div className="rv-files" data-testid="ds-review-files">
      {cur && (cur.available ? (
        <>
          <p><b>{cur.label}</b>{cur.sd_card && <span className="rv-why"> {t('deepsky.review.no_drive')}</span>}</p>
          {cur.total && cur.free != null && <progress max={1} value={1 - cur.free / cur.total} aria-label={t('storage.used')} />}
          <p className="rv-why">{t('deepsky.review.files_line', { count: r.frames.length, size: size(bytes), free: gb(cur.free) })}</p>
        </>
      ) : <p className="err">{t('deepsky.review.unavailable', { label: cur.label })}</p>)}
      {r.targets.some((x) => mosaicOf(x)) && foldersOf(r.frames).length > 0 && <ul className="rv-folders" data-testid="ds-review-folders">{foldersOf(r.frames).slice(0, 3).map((f) => <li key={f}>{f}</li>)}</ul>}
      <p className="rv-why">{t(r.targets.some((x) => mosaicOf(x)) ? 'mosaic.files_note' : 'deepsky.review.files_note')}</p>
      {!c.phone && <button type="button" data-testid="ds-review-storage" onClick={() => openSettings('storage')}>{t('deepsky.review.storage_settings')}</button>}
    </div>
  )
}

const READS = { status: ['plan_run', 'hand_run', 'filter_plan', 'capture.state', 'camera.*'] }

export const nightReview: Partial<PanelSpec> = {
  data: READS,
  actions: [
    { id: 'keep', route: 'POST /api/run/{id}/frames/keep', tag: 'session', confirm: 'none' },
    { id: 'download', route: 'POST /api/files/archive', tag: 'read', confirm: 'none' },
  ],
  render: (c) => <NightReview c={c} />,
}
export const reviewTonight: Partial<PanelSpec> = { data: READS, actions: [], render: (c) => <TonightCard c={c} /> }
export const reviewFiles: Partial<PanelSpec> = { data: READS, actions: [], render: (c) => <FilesCard c={c} /> }
