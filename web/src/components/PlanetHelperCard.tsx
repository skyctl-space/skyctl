import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { profileOf } from '../profile'
import { useCard } from '../pictureCard'
import { ErrorLine, ToneIcon, useAction } from './ui'
import { PictureCard } from './PictureCard'
import { Term } from './Term'
import { t, tr, rich } from '../i18n'

/** A message the server sent with its key and parameters (ADR 0053): `tr` writes it in the language, else the English text. */
interface Msg { key: string; params: Record<string, string>; text: string }
interface Roi { x: number; y: number; width: number; height: number }
interface Helper {
  applies: boolean
  blocked: Msg | null
  disc: { diameter_px: number } | null
  region: { roi: Roi; frame_width: number; frame_height: number; whole_sensor: boolean; same_as_now: boolean; reasons: Msg[] } | null
  frame_rate: { exposure_us: number; max_fps: number; fps_at_knee: number; fell: boolean; link_limited: boolean; suggest_region: { width: number; height: number; est_fps: number } | null; reasons: Msg[] } | null
  level: { exposure_us: number; gain: number; level: number | null; saturated: number | null; target: number; on_target: boolean; end: string; reasons: Msg[] } | null
  length: { recommended_s: number; longest_s: number; fps: number; measured_fps: boolean; reasons: Msg[] } | null
  length_note: Msg | null
  apply: { region: Roi | null; exposure_us: number | null; gain: number | null } | null
  test?: { running: boolean; step: 'rate' | 'level' | null; done: number | null; of: number | null }
}
/** What the settings were before an Apply, and what the card set: for the before and after table, and for Undo. */
interface Applied { before: { roi: Roi | null; exposure_us: number; gain: number }; after: { roi: Roi | null; exposure_us: number; gain: number } }

const say = (m: Msg) => tr(m.key, m.params, m.text)
const ms = (us: number) => String(Math.round(us / 100) / 10)
const size = (r: Roi | null) => (r ? `${r.width} × ${r.height}` : '-')
function span(s: number): string {
  return s >= 90 ? t('planethelper.minutes_seconds', { minutes: Math.floor(s / 60), seconds: Math.round(s % 60) }) : t('planethelper.seconds', { seconds: Math.round(s) })
}
const control = (s: Status | null, id: string) => s?.camera?.controls.find((c) => c.id === id)?.value ?? 0
const roiOf = (s: Status | null): Roi | null => (s?.roi ? { x: s.roi.x, y: s.roi.y, width: s.roi.width, height: s.roi.height } : null)

const inField = (e: EventTarget | null) => { const el = e as HTMLElement | null; return !!el && (el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName)) }

/**
 * The entry to the planet settings helper (issue #680): a button in the Camera tab, next to the profile picker. On the Planet profile it opens the
 * card; on the others it stays, greyed, with its reason written under it (ADR 0021: never hidden).
 */
export function PlanetHelperButton({ status }: { status: Status | null }) {
  const [open, openIt, closeIt] = useCard('planethelper')
  const planet = profileOf(status) === 'planet'
  const why = planet ? null : t('planethelper.not_planet')
  return (
    <div className="ph-entry" data-tour="planet-helper">
      <div className="btnrow">
        <button type="button" className="grow" data-testid="planet-helper-button" aria-pressed={planet && open} disabled={!planet} aria-describedby={why ? 'why-planet-helper' : undefined} onClick={() => (open ? closeIt() : openIt())}>{t('planethelper.open')}</button>
        <Term id="planet-helper"><></></Term>
      </div>
      {why && <div className="gate-why hint-text" id="why-planet-helper" role="note">{why}</div>}
    </div>
  )
}

/**
 * The planet settings helper's card on the picture: a region around the disc, the longest exposure that keeps the frame rate, the gain that gives the
 * disc a good level, and how long to record, each with its reason. **It only proposes**: the person presses Apply, and Undo puts back what Apply changed.
 * While it measures it is a thin bar (so the planet stays in view), for the result it opens up. The keys M (measure) and A (apply) work only while the
 * card is open, and are written on the buttons.
 */
export function PlanetHelperCard({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('planethelper')
  const planet = profileOf(status) === 'planet'
  const recording = (status?.capture.state ?? 'idle') !== 'idle'
  const [base, setBase] = useState<Helper | null>(null)
  const [tested, setTested] = useState<Helper | null>(null)
  const [failure, setFailure] = useState<{ key: string; text: string } | null>(null)
  const [measuring, setMeasuring] = useState(false)
  const [applied, setApplied] = useState<Applied | null>(null)
  const act = useAction()
  const cam = status?.camera?.id

  // the numbers follow the picture while the card is open (quicker while it measures, for the progress)
  useEffect(() => {
    if (!open || !status?.camera) return
    let live = true
    const ask = () => api<Helper>('GET', '/helper/planet').then((x) => { if (live) setBase(x) }).catch(() => {})
    ask()
    const id = window.setInterval(ask, measuring ? 800 : 3000)
    return () => { live = false; window.clearInterval(id) }
  }, [open, !!status?.camera, measuring])
  // a measurement belongs to the camera and the profile it was made with
  useEffect(() => { setTested(null); setFailure(null); setApplied(null) }, [cam, planet])

  const measure = async () => {
    setMeasuring(true); setFailure(null); setApplied(null)
    try { setTested(await api<Helper>('POST', '/helper/planet/test', {}, 120_000)) } catch (e) {
      const m = (e as Error).message
      setFailure({ key: m === t('srv.helper.error.no_disc') ? 'noplanet' : 'other', text: m })
    } finally { setMeasuring(false) }
  }
  const apply = () => act.run(async () => {
    const t0 = tested
    if (!t0?.apply) return
    const before = { roi: roiOf(status), exposure_us: control(status, 'exposure_us'), gain: control(status, 'gain') }
    if (t0.apply.region) await api('PUT', '/camera/roi', t0.apply.region)
    if (t0.apply.exposure_us != null) await api('PUT', '/camera/control', { id: 'exposure_us', value: t0.apply.exposure_us })
    if (t0.apply.gain != null) await api('PUT', '/camera/control', { id: 'gain', value: t0.apply.gain })
    setApplied({ before, after: { roi: t0.apply.region ?? before.roi, exposure_us: t0.apply.exposure_us ?? before.exposure_us, gain: t0.apply.gain ?? before.gain } })
  })
  const undo = () => act.run(async () => {
    if (!applied) return
    if (applied.before.roi && JSON.stringify(applied.before.roi) !== JSON.stringify(applied.after.roi)) await api('PUT', '/camera/roi', applied.before.roi)
    await api('PUT', '/camera/control', { id: 'exposure_us', value: applied.before.exposure_us })
    await api('PUT', '/camera/control', { id: 'gain', value: applied.before.gain })
    setApplied(null)
  })

  const canMeasure = planet && !recording && !measuring && !!base?.disc
  const canApply = planet && !recording && !measuring && !!tested?.apply && !act.busy && !applied
  // the keys work only while the card is open; they are written on the buttons
  const keys = useRef({ measure: () => {}, apply: () => {}, canMeasure, canApply })
  keys.current = { measure, apply, canMeasure, canApply }
  useEffect(() => {
    if (!open) return
    const k = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey || inField(e.target)) return
      if (e.key.toLowerCase() === 'm' && keys.current.canMeasure) { e.preventDefault(); keys.current.measure() }
      if (e.key.toLowerCase() === 'a' && keys.current.canApply) { e.preventDefault(); keys.current.apply() }
    }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [open])
  useEffect(() => { if (open && !status?.camera) closeIt() }, [open, !!status?.camera]) // eslint-disable-line react-hooks/exhaustive-deps

  if (!open || !status?.camera) return null
  const h = base
  const off = !planet ? t('planethelper.not_planet') : recording ? t('planethelper.recording') : null
  const whyId = 'why-planet-card'
  const tip = h?.test
  const progress = tip?.running && tip.of ? (tip.done ?? 0) / tip.of : undefined

  // --- which of the eight states
  const dim = !!tested?.level && !tested.level.on_target && (tested.level.level ?? 0) < tested.level.target - 0.05
  const bright = !!tested?.level && !tested.level.on_target && (tested.level.level ?? 1) > tested.level.target + 0.05
  const linkLimited = !!tested?.frame_rate?.link_limited
  const noPlanet = (failure?.key === 'noplanet') || (!tested && !measuring && !!h?.blocked && h.blocked.key === 'helper.error.no_disc')
  const stateName = !planet ? 'greyed' : measuring ? 'measuring' : applied ? 'applied' : tested ? 'result' : noPlanet ? 'fail_noplanet' : 'first'

  const rows = tested ? [
    { title: t('planethelper.region'), value: tested.region ? t('planethelper.region_value', { width: tested.region.frame_width, height: tested.region.frame_height }) : '-', why: tested.region?.reasons.map(say) ?? [], ok: !!tested.region },
    { title: t('planethelper.rate_h'), value: tested.frame_rate ? t('planethelper.rate_value', { exposure_ms: ms(tested.frame_rate.exposure_us) }) : '-', why: tested.frame_rate?.reasons.map(say) ?? [], ok: !!tested.frame_rate && !linkLimited },
    { title: t('planethelper.exposure_h'), value: tested.level ? t('planethelper.level_value', { exposure_ms: ms(tested.level.exposure_us), gain: Math.round(tested.level.gain) }) : '-', why: tested.level?.reasons.map(say) ?? [], ok: !!tested.level?.on_target },
    { title: t('planethelper.length_h'), value: tested.length ? t('planethelper.length_value', { recommended: span(tested.length.recommended_s), longest: span(tested.length.longest_s) }) : '-', why: tested.length ? [...tested.length.reasons.map(say), ...(tested.length.measured_fps ? [] : [t('planethelper.length_unmeasured', { fps: Math.round(tested.length.fps) })])] : [], ok: !!tested.length },
  ] : []

  return (
    <PictureCard id="planethelper" home="left" title={t('planethelper.title')} testId="planet-helper-card" onClose={closeIt}>
      <div data-testid="planet-helper" data-state={stateName} className="ph">
        {stateName === 'first' && <p className="hint-text">{t('planethelper.intro')}</p>}
        {off && <div className="gate-why hint-text" id={whyId} role="note">{off}</div>}

        {measuring && (
          <div role="status" data-testid="planet-helper-measuring">
            <progress className="ph-bar" max={1} value={progress} aria-label={t('planethelper.measuring')} />
            <p className="ph-line">{tip?.step === 'level' ? t('planethelper.progress_level', { done: (tip.done ?? 0) + 1, of: tip.of ?? 0 }) : t('planethelper.progress_rate', { done: (tip?.done ?? 0) + 1, of: tip?.of ?? 0 })}</p>
            <p className="hint-text">{t('planethelper.measuring_note')}</p>
            <div className="btnrow"><button type="button" className="grow" onClick={() => api('POST', '/helper/planet/stop', {}).catch(() => {})}>{t('planethelper.stop')}</button></div>
          </div>
        )}

        {stateName === 'fail_noplanet' && (
          <div className="ph-fail" role="alert" data-testid="planet-helper-noplanet">{t('planethelper.fail_noplanet')}</div>
        )}
        {failure && failure.key === 'other' && !measuring && <div className="ph-fail" role="alert">{failure.text}</div>}

        {stateName === 'first' && !measuring && (
          <ul className="ph-list">{[t('planethelper.region'), t('planethelper.rate_h'), t('planethelper.exposure_h'), t('planethelper.length_h')].map((x) => <li key={x}>{x}</li>)}</ul>
        )}

        {stateName === 'result' && (
          <div data-testid="planet-helper-result">
            {dim && tested?.level && <div className="ph-fail" role="alert" data-testid="planet-helper-dim">{t('planethelper.fail_dim', { gain: Math.round(tested.level.gain), exposure_ms: ms(tested.level.exposure_us), level: Math.round((tested.level.level ?? 0) * 100) })}</div>}
            {bright && tested?.level && <div className="ph-fail" role="alert" data-testid="planet-helper-bright">{t('planethelper.fail_bright', { gain: Math.round(tested.level.gain), exposure_ms: ms(tested.level.exposure_us), level: Math.round((tested.level.level ?? 0) * 100) })}</div>}
            {linkLimited && <div className="ph-fail" role="alert" data-testid="planet-helper-fps">{tested?.frame_rate?.reasons.map(say).join(' ')}</div>}
            {rows.map((r) => (
              <div className="ph-step" key={r.title} data-testid="planet-helper-step">
                <ToneIcon tone={r.ok ? 'ok' : 'warn'} size={16} />
                <div><div className="ph-t">{r.title}</div><div className="ph-v">{r.value}</div>{r.why.filter((_, i) => !(linkLimited && r.title === t('planethelper.rate_h') && i === 0)).map((w, i) => <p key={i} className="hint-text ph-r">{w}</p>)}</div>
              </div>
            ))}
            {tested?.apply && <p className="hint-text">{t('planethelper.apply_sets', { region: tested.apply.region ? t('planethelper.region_value', { width: tested.region?.frame_width ?? 0, height: tested.region?.frame_height ?? 0 }) : t('planethelper.region_unchanged'), exposure_ms: tested.apply.exposure_us != null ? ms(tested.apply.exposure_us) : '-', gain: tested.apply.gain != null ? Math.round(tested.apply.gain) : '-' })}</p>}
          </div>
        )}

        {stateName === 'applied' && applied && (
          <div data-testid="planet-helper-applied">
            <p><b>{t('planethelper.applied')}</b></p>
            <table className="ph-table"><thead><tr><th /><th>{t('planethelper.before')}</th><th>{t('planethelper.now')}</th></tr></thead><tbody>
              <tr><td>{t('planethelper.region')}</td><td>{size(applied.before.roi)}</td><td>{size(applied.after.roi)}</td></tr>
              <tr><td>{t('planethelper.exposure_name')}</td><td>{ms(applied.before.exposure_us)} ms</td><td>{ms(applied.after.exposure_us)} ms</td></tr>
              <tr><td>{t('planethelper.gain_name')}</td><td>{Math.round(applied.before.gain)}</td><td>{Math.round(applied.after.gain)}</td></tr>
            </tbody></table>
            <p className="hint-text">{t('planethelper.applied_not_changed', { length: tested?.length ? span(tested.length.recommended_s) : '-' })}</p>
          </div>
        )}

        {!measuring && (
          <div className="btnrow">
            {stateName === 'applied' ? (
              <button type="button" className="grow" disabled={act.busy || recording} onClick={undo} data-testid="planet-helper-undo">{t('planethelper.undo')}</button>
            ) : (
              <>
                <button type="button" className="grow" disabled={!canMeasure} aria-describedby={off ? whyId : undefined} onClick={measure} data-testid="planet-helper-measure" aria-keyshortcuts="m">{rich(stateName === 'result' || failure ? 'planethelper.measure_again_key' : 'planethelper.measure_key')}</button>
                {stateName === 'result' && <button type="button" className="primary grow" disabled={!canApply} aria-describedby={off ? whyId : undefined} onClick={apply} data-testid="planet-helper-apply" aria-keyshortcuts="a">{rich('planethelper.apply_key')}</button>}
              </>
            )}
          </div>
        )}
        {stateName === 'first' && <p className="hint-text">{t('planethelper.measure_hint')}</p>}
        <ErrorLine error={act.err} />
        <p className="hint-text">{t('planethelper.seeing_later')}</p>
      </div>
    </PictureCard>
  )
}
