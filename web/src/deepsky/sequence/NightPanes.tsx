import type { Status } from '../../api'
import { Term } from '../../components/Term'
import { t } from '../../i18n'
import { serverTime } from '../../timeofday'
import { coolTarget } from '../plan/run'
import type { CheckDoc, PlanDoc, PlanForm, PlanRules } from '../plan/api'
import { Num, Sel, TimeIn, Toggle } from './fields'
import { DitherPatternPicker, type DitherMode } from './DitherPattern'
import { afFramesOf, ditherOf, errThen, thenOption } from './words'

interface Pane { status: Status | null; doc: PlanDoc; check: CheckDoc | null; off: boolean; edit: (m: (f: PlanForm) => void) => void }
const rules = (f: PlanForm): PlanRules => (f.rules ??= {})
const rec = <T extends object>(f: PlanForm, k: string): T => { const o = f as unknown as Record<string, unknown>; return (o[k] ??= {}) as T }
const equipment = () => ({ href: '#/equipment', label: t('shell.ws_equipment') })

/** Start of the night: when it begins, what counts as dark, the cooler and the cover. */
export function StartPane({ status, doc, check, off, edit }: Pane) {
  const s = doc.form.start ?? {}
  const cooled = !!status?.camera?.cooler?.available
  const cool = coolTarget(doc, status)
  const startRec = (f: PlanForm) => rec<NonNullable<PlanForm['start']>>(f, 'start')
  const dark = check?.dark ? serverTime(check.dark.start.t_local) : null
  return (
    <div className="tform" data-testid="insp-start">
      <p className="insp-who" data-testid="insp-title"><b>{t('seq.insp.start_title')}</b></p>
      <div className="insp-grid">
        <Sel id="begin" label={t('seq.insp.begin')} value={s.at_local != null ? 'time' : 'dark'} disabled={off} options={[{ value: 'dark', label: t('seq.insp.begin_dark') }, { value: 'time', label: t('seq.insp.begin_time') }]}
          onChange={(v) => edit((f) => { const x = startRec(f); if (v === 'time') x.at_local = x.at_local ?? '21:00'; else delete x.at_local })} />
        {s.at_local != null && <TimeIn id="begin_at" label={t('seq.insp.at')} value={s.at_local} disabled={off} onSet={(v) => edit((f) => { const x = startRec(f); if (v) x.at_local = v; else delete x.at_local })} />}
        <Num id="sun_below" label={dark ? t('seq.insp.sun_below_at', { time: dark }) : t('seq.insp.sun_below')} min={0} max={30} value={Math.abs(s.when_sun_below_deg ?? 12)} disabled={off} onSet={(v) => edit((f) => { startRec(f).when_sun_below_deg = -Math.abs(v ?? 12) })} />
      </div>
      <Toggle id="cool_on" label={t('seq.insp.cool_on')} checked={cool != null} disabled={off} why={status?.camera && !status.camera.cooler?.available ? t('seq.why.no_cooler') : null} onChange={(v) => edit((f) => { startRec(f).cool = v ? { target_c: cooled ? cool ?? status?.camera?.cooler?.target_c ?? -10 : -10 } : { target_c: null, off: true } })} />
      {cool != null && <Num id="cool" label={t('seq.insp.cool_to')} min={-60} max={40} value={cool} disabled={off} onSet={(v) => edit((f) => { startRec(f).cool = { target_c: v ?? -10 } })} />}
      <Toggle id="cover_open" label={t('seq.insp.cover_open')} checked={!!doc.form.rules?.cover_open} disabled={off} why={status?.flat_cover ? null : t('seq.why.no_cover')} link={equipment()} onChange={(v) => edit((f) => { rules(f).cover_open = v })} />
      <p className="hint-text">{t('seq.insp.start_note')}</p>
      <p className="ds-facts"><Term id="night-ends" /></p>
    </div>
  )
}

/** End of the night: when, what the mount does, the cooler, the cover, and the flats and power behind Advanced. */
export function EndPane({ status, doc, check, off, edit }: Pane) {
  const e = doc.form.end ?? {}
  const endRec = (f: PlanForm) => rec<NonNullable<PlanForm['end']>>(f, 'end')
  const then = e.then ?? 'none'
  const cooler = e.warm_min != null ? 'warm' : e.cooler_off !== false ? 'off' : 'leave'
  const dark = check?.dark ? serverTime(check.dark.end.t_local) : null
  const flats = !!e.panel_flats || !!e.sky_flats
  const powerWhy = !status?.power_off_available ? t('seq.why.no_power_off') : then !== 'park' && then !== 'home' ? t('seq.why.power_needs_park') : null
  const summary = [e.panel_flats ? t('seq.step.panel_flats') : null, e.sky_flats ? t('seq.step.sky_flats') : null, e.power_off ? t('seq.step.power_off') : null].filter(Boolean).join(' · ') || t('seq.adv.end_none')
  return (
    <div className="tform" data-testid="insp-end">
      <p className="insp-who" data-testid="insp-title"><b>{t('seq.insp.end_title')}</b><span>{t('seq.insp.end_sub')}</span></p>
      <div className="insp-grid">
        <Num id="sun_above" label={dark ? t('seq.insp.sun_above_at', { time: dark }) : t('seq.insp.sun_above')} min={0} max={30} value={Math.abs(e.when_sun_above_deg ?? 12)} disabled={off} onSet={(v) => edit((f) => { endRec(f).when_sun_above_deg = -Math.abs(v ?? 12) })} />
        <TimeIn id="end_at" label={t('seq.insp.or_at')} value={e.at_local ?? null} disabled={off} onSet={(v) => edit((f) => { endRec(f).at_local = v })} />
      </div>
      <Sel id="then" label={t('seq.insp.then')} value={then} disabled={off} options={['park', 'home', 'tracking_off', 'none'].map((v) => ({ value: v, label: thenOption(v) }))} onChange={(v) => edit((f) => { endRec(f).then = v })} />
      <Sel id="cooler_end" label={t('seq.insp.cooler_end')} value={cooler} disabled={off} options={[
        { value: 'off', label: t('seq.insp.cooler_end_off') },
        { value: 'warm', label: t('seq.insp.cooler_end_warm') },
        { value: 'leave', label: t('seq.insp.cooler_end_leave') },
      ]} onChange={(v) => edit((f) => {
        const r = endRec(f)
        r.cooler_off = v === 'off'
        if (v === 'warm') r.warm_min = e.warm_min ?? 10; else delete r.warm_min
      })} />
      {cooler === 'warm' && (
        <Sel id="warm_min" label={t('seq.insp.warm_min')} value={String(e.warm_min ?? 10)} disabled={off} options={[5, 10, 20].map((m) => ({ value: String(m), label: t('warmup.minutes', { minutes: m }) }))} onChange={(v) => edit((f) => { endRec(f).warm_min = Number(v) })} />
      )}
      {cooler === 'warm' && <p className="hint-text" data-testid="insp-warm-hint">{t('seq.insp.warm_hint')}</p>}
      <Toggle id="cover_close" label={t('seq.insp.cover_close')} checked={!!doc.form.rules?.cover_close} disabled={off} why={status?.flat_cover ? null : t('seq.why.no_cover')} link={equipment()} onChange={(v) => edit((f) => { rules(f).cover_close = v })} />
      <details className="seq-advanced" data-testid="insp-advanced">
        <summary>{t('seq.insp.advanced')}<small data-testid="insp-advanced-list">{summary}</small></summary>
        <Toggle id="panel_flats" label={t('seq.insp.panel_flats')} checked={!!e.panel_flats} disabled={off} why={status?.flat_cover?.has_light ? null : t('seq.why.no_panel')} link={equipment()} onChange={(v) => edit((f) => { endRec(f).panel_flats = v })} />
        <Toggle id="sky_flats" label={t('seq.insp.sky_flats')} hint={t('seq.insp.sky_flats_hint')} checked={!!e.sky_flats} disabled={off} why={status?.mount ? null : t('deepsky.dither_no_mount')} onChange={(v) => edit((f) => { endRec(f).sky_flats = v })} />
        <div className="insp-grid">
          <Num id="flats_frames" label={t('seq.insp.flats_frames')} integer min={1} max={500} value={e.flats_frames ?? 20} disabled={off} why={flats ? null : t('seq.why.no_flats')} onSet={(v) => edit((f) => { endRec(f).flats_frames = v ?? 20 })} />
          <Num id="flats_wait" label={t('seq.insp.flats_wait')} integer min={1} max={180} value={e.sky_flats_wait_min ?? 90} disabled={off} why={e.sky_flats ? null : t('seq.why.no_sky_flats')} onSet={(v) => edit((f) => { endRec(f).sky_flats_wait_min = v ?? 90 })} />
        </div>
        <Toggle id="power_off" label={t('seq.insp.power_off')} hint={t('seq.insp.power_off_hint')} checked={!!e.power_off} disabled={off} why={powerWhy} onChange={(v) => edit((f) => { endRec(f).power_off = v })} />
      </details>
    </div>
  )
}

const Row = ({ name, children }: { name: string; children: React.ReactNode }) => <div className="an-row" role="group" aria-label={name}><h4>{name}</h4><div>{children}</div></div>

/** All night: the rules for every target, set here and nowhere else. */
export function AllNightPane({ status, doc, off, edit }: Pane) {
  const r = doc.form.rules ?? {}
  const flip = doc.form.flip ?? {}
  const dither = ditherOf(doc)
  const frames = afFramesOf(doc)
  const fail = doc.form.defaults?.on_error ?? {}
  const noMount = status?.mount ? null : t('deepsky.dither_no_mount')
  const ditherWhy = noMount ?? (status && status.profile !== 'other' && status.profile !== 'deep_sky' ? t('deepsky.dither_profile') : null)
  const noGuide = noMount ?? (status?.guide_camera?.connected ? null : t('seq.why.no_guide_camera'))
  const noFocuser = status?.focuser ? null : t('plan.why.no_focuser')
  const noTemp = noFocuser ?? (status?.focuser?.temperature_c == null ? t('seq.why.no_temp') : null)
  const noSolver = status?.solver && !status.solver.ready ? t('plan.why.no_solver') : null
  const cam = status?.guide_camera?.connected ? status.guide_camera.name : null
  const rule = (m: (x: PlanRules) => void) => edit((f) => m(rules(f)))
  /** Dither and autofocus every N frames are kept per target: the one control writes every target (and the plan's default for the next one). */
  const setDither = (d: (PlanForm['targets'][number])['dither']) => edit((f) => { for (const x of f.targets) x.dither = d ? { ...d } : null; rec<NonNullable<PlanForm['defaults']>>(f, 'defaults').dither = d ? { ...d } : null })
  const ditherBase = dither ?? doc.form.defaults?.dither ?? { every_frames: 3, arcsec: 10, settle_s: 5 }
  const mode: DitherMode = ditherBase.mode ?? 'walk'
  // with Dec guiding Off a dither cannot move Dec: RA only is on, and greyed with the way out
  const decOff = status?.guide?.dec?.mode === 'off'
  const setMode = (m: DitherMode) => setDither({ ...ditherBase, mode: m === 'walk' ? undefined : m })
  const setFail = (p: Record<string, unknown>) => edit((f) => { const d = rec<NonNullable<PlanForm['defaults']>>(f, 'defaults'); d.on_error = { ...(d.on_error ?? {}), ...p } })
  const summary = [
    t('seq.adv.dither', { arcsec: String(ditherBase.arcsec), settle: String(ditherBase.settle_s), pattern: t(`seq.adv.pattern_${mode}`) }),
    flip.recentre !== false ? t('seq.adv.flip_centre') : null,
    t('seq.adv.cloud', { seconds: String(r.cloud_check_s ?? 120) }),
    t('seq.adv.tries', { count: fail.attempts ?? 1 }),
  ].filter(Boolean).join(' · ')
  return (
    <div className="tform an" data-testid="insp-night">
      <p className="insp-who" data-testid="insp-title"><b>{t('seq.tree.triggers')}</b><span>{t('seq.insp.night_sub')}</span></p>
      <Row name={t('seq.an.guiding')}>
        <Toggle id="guiding" label={cam ? t('seq.insp.guide_with', { camera: cam }) : t('seq.insp.guide')} checked={!!r.guiding} disabled={off} why={noGuide} link={equipment()} onChange={(v) => rule((x) => { x.guiding = v })} />
      </Row>
      <Row name={t('seq.an.dither')}>
        <Num id="dither_every" label={t('seq.insp.every_frames')} nullable integer min={1} max={1000} value={dither?.every_frames ?? null} disabled={off} why={ditherWhy} onSet={(v) => setDither(v == null ? null : { ...ditherBase, every_frames: v })} />
        <p className="ds-facts"><Term id="dither" /></p>
      </Row>
      <Row name={t('seq.an.autofocus')}>
        <div className="insp-grid">
          <Num id="af_min" label={t('seq.insp.every_min')} nullable min={5} max={600} value={r.af_every_min ?? null} disabled={off} why={noFocuser} onSet={(v) => rule((x) => { x.af_every_min = v })} />
          <Num id="af_frames" label={t('seq.insp.every_frames')} nullable integer min={1} max={10000} value={frames} disabled={off} why={noFocuser} onSet={(v) => edit((f) => { for (const x of f.targets) x.autofocus = { ...(x.autofocus ?? {}), every_frames: v }; const d = rec<NonNullable<PlanForm['defaults']>>(f, 'defaults') as { autofocus?: Record<string, unknown> }; d.autofocus = { ...(d.autofocus ?? {}), every_frames: v } })} />
        </div>
        <Toggle id="af_filter" label={t('seq.insp.af_filter')} checked={!!r.af_on_filter_change} disabled={off} why={noFocuser} onChange={(v) => rule((x) => { x.af_on_filter_change = v })} />
        <Toggle id="af_temp_on" label={t('seq.insp.af_temp')} checked={r.af_on_temp_c != null} disabled={off} why={noTemp} onChange={(v) => rule((x) => { x.af_on_temp_c = v ? 1 : null })} />
        {r.af_on_temp_c != null && !noTemp && <Num id="af_temp" label={t('seq.insp.temp_c')} min={0.5} max={10} value={r.af_on_temp_c} disabled={off} onSet={(v) => rule((x) => { x.af_on_temp_c = v ?? 1 })} />}
        <Toggle id="af_flip" label={t('seq.insp.af_flip')} checked={!noFocuser && r.af_after_flip !== false} disabled={off} why={noFocuser} onChange={(v) => rule((x) => { x.af_after_flip = v })} />
      </Row>
      <Row name={t('seq.an.recentre')}>
        <Toggle id="recentre_on" label={t('seq.insp.recentre_on')} checked={r.recentre_every_min != null} disabled={off} why={noSolver} onChange={(v) => rule((x) => { x.recentre_every_min = v ? 30 : null; if (v) x.recentre_over_arcmin = x.recentre_over_arcmin ?? 1 })} />
        {r.recentre_every_min != null && (
          <div className="insp-grid">
            <Num id="recentre_min" label={t('seq.insp.every_min')} min={5} max={240} value={r.recentre_every_min} disabled={off} onSet={(v) => rule((x) => { x.recentre_every_min = v ?? 30 })} />
            <Num id="recentre_over" label={t('seq.insp.recentre_over')} min={0.2} max={60} value={r.recentre_over_arcmin ?? 1} disabled={off} onSet={(v) => rule((x) => { x.recentre_over_arcmin = v ?? 1 })} />
          </div>
        )}
      </Row>
      <Row name={t('limits.stars')}>
        <Toggle id="stars" label={t('limits.stars_tell')} checked={!!r.hfr_alert} disabled={off} onChange={(v) => rule((x) => { x.hfr_alert = v })} />
        {r.hfr_alert && (
          <div className="insp-grid">
            <Num id="stars_pct" label={t('limits.stars_by')} min={10} max={200} value={r.hfr_rise_pct ?? 40} disabled={off} onSet={(v) => rule((x) => { x.hfr_rise_pct = v ?? 40 })} />
            <Num id="stars_frames" label={t('limits.stars_for')} integer min={3} max={20} value={r.hfr_rise_frames ?? 5} disabled={off} onSet={(v) => rule((x) => { x.hfr_rise_frames = v ?? 5 })} />
          </div>
        )}
        <p className="hint-text">{t('limits.stars_note')}</p>
      </Row>
      <Row name={t('seq.an.clouds')}>
        <Toggle id="clouds" label={t('seq.insp.clouds')} hint={t('seq.insp.clouds_hint')} checked={!!r.cloud_hold} disabled={off} onChange={(v) => rule((x) => { x.cloud_hold = v })} />
      </Row>
      <Row name={t('seq.an.flip')}>
        <Num id="flip_after" label={t('seq.insp.flip_after')} min={0} max={120} value={flip.after_min ?? 5} disabled={off} onSet={(v) => edit((f) => { rec<NonNullable<PlanForm['flip']>>(f, 'flip').after_min = v ?? 5 })} />
        <p className="ds-facts"><Term id="night-flip" /></p>
      </Row>
      <Row name={t('seq.insp.on_error')}>
        <Sel id="default_on_error" label={t('seq.insp.default_on_error')} value={errThen(fail.then)} disabled={off} options={(['skip_to_end', 'skip_target', 'wait'] as const).map((v) => ({ value: v, label: t(`seq.insp.err_${v}`) }))} onChange={(v) => setFail({ then: v })} />
      </Row>
      <details className="seq-advanced" data-testid="insp-advanced">
        <summary>{t('seq.insp.advanced')}<small data-testid="insp-advanced-list">{summary}</small></summary>
        <div className="insp-grid">
          <Num id="dither_arcsec" label={t('seq.insp.dither_arcsec')} min={0} max={60} value={ditherBase.arcsec} disabled={off} why={dither ? null : t('seq.why.no_dither')} onSet={(v) => setDither({ ...ditherBase, arcsec: v ?? 10 })} />
          <Num id="dither_settle" label={t('seq.insp.settle')} min={0} max={600} value={ditherBase.settle_s} disabled={off} why={dither ? null : t('seq.why.no_dither')} onSet={(v) => setDither({ ...ditherBase, settle_s: v ?? 5 })} />
        </div>
        <DitherPatternPicker value={mode} disabled={off || !!ditherWhy || !dither} onChange={setMode} />
        <p className="ds-facts"><Term id="dither-pattern" /></p>
        <Toggle id="ra_only" label={t('seq.insp.ra_only')} hint={t('seq.insp.ra_only_hint')} checked={decOff || !!ditherBase.ra_only} disabled={off} why={decOff ? t('seq.why.ra_only_dec_off') : ditherWhy ?? (dither ? null : t('seq.why.no_dither'))} link={decOff ? equipment() : undefined} onChange={(v) => setDither({ ...ditherBase, ra_only: v || undefined })} />
        <Toggle id="flip_recentre" label={t('seq.insp.flip_recentre')} checked={flip.recentre !== false} disabled={off} onChange={(v) => edit((f) => { rec<NonNullable<PlanForm['flip']>>(f, 'flip').recentre = v })} />
        <div className="insp-grid">
          <Num id="flip_settle" label={t('seq.insp.flip_settle')} min={0} max={600} value={flip.settle_s ?? 10} disabled={off} onSet={(v) => edit((f) => { rec<NonNullable<PlanForm['flip']>>(f, 'flip').settle_s = v ?? 10 })} />
          <Num id="cloud_check" label={t('seq.insp.cloud_check')} min={10} max={900} value={r.cloud_check_s ?? 120} disabled={off} why={r.cloud_hold ? null : t('seq.why.no_cloud_hold')} onSet={(v) => rule((x) => { x.cloud_check_s = v ?? 120 })} />
          <Num id="attempts" label={t('seq.insp.attempts')} integer min={1} max={5} value={fail.attempts ?? 1} disabled={off} onSet={(v) => setFail({ attempts: v ?? 1 })} />
          <Num id="retry" label={t('seq.insp.retry')} min={0} max={3600} value={fail.retry_delay_s ?? 60} disabled={off} onSet={(v) => setFail({ retry_delay_s: v ?? 60 })} />
          <Num id="unguided_after" label={t('seq.insp.unguided_after')} nullable min={1} max={600} value={r.unguided_after_min ?? null} disabled={off} why={r.guiding ? null : t('seq.why.no_guiding')} onSet={(v) => rule((x) => { x.unguided_after_min = v })} />
          <Sel id="unguided_then" label={t('seq.insp.unguided_then')} value={r.unguided_then ?? 'continue'} disabled={off || !r.guiding || r.unguided_after_min == null} options={(['continue', 'wait', 'skip_target'] as const).map((v) => ({ value: v, label: t(`seq.unguided.${v}`) }))} onChange={(v) => rule((x) => { x.unguided_then = v })} />
        </div>
      </details>
    </div>
  )
}
