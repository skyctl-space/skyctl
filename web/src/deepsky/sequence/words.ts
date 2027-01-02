// The Start, End and All night step lines of the Night: each one sentence made of parts, every part a key of its own.
import { t } from '../../i18n'
import { serverTime } from '../../timeofday'
import { coolTarget } from '../plan/run'
import type { CheckDoc, PlanDoc } from '../plan/api'
import type { Status } from '../../api'

const n = (v: number) => String(Math.round(v * 100) / 100)
const join = (parts: (string | null | false | undefined)[]) => parts.filter(Boolean).join(' · ')

export function startLine(doc: PlanDoc, check: CheckDoc | null, status: Status | null = null): string {
  const s = doc.form.start, cool = coolTarget(doc, status)
  const deg = n(Math.abs(s?.when_sun_below_deg ?? 12))
  return join([
    s?.at_local ? t('seq.step.begin_at', { time: serverTime(s.at_local) }) : null,
    cool != null ? t('seq.step.cool', { target_c: cool }) : t('seq.step.no_cool'),
    check?.dark ? t('seq.step.dark_at', { deg, time: serverTime(check.dark.start.t_local) }) : t('seq.step.dark', { deg }),
    doc.form.rules?.cover_open ? t('seq.step.cover_open') : null,
  ])
}

export const thenLabel = (v: string | undefined): string => t(v === 'park' ? 'seq.then.park' : v === 'home' ? 'seq.then.home' : v === 'tracking_off' ? 'seq.then.tracking_off' : 'seq.then.none')

export function endLine(doc: PlanDoc, check: CheckDoc | null): string {
  const e = doc.form.end ?? {}
  return join([
    e.at_local ? t('seq.step.end_at', { time: serverTime(e.at_local) }) : check?.dark ? t('seq.step.end_dawn_at', { time: serverTime(check.dark.end.t_local) }) : t('seq.step.end_dawn', { deg: n(Math.abs(e.when_sun_above_deg ?? 12)) }),
    thenLabel(e.then),
    e.warm_min != null ? t('seq.step.warm_camera', { minutes: e.warm_min }) : e.cooler_off !== false ? t('seq.step.cooler_off') : null,
    doc.form.rules?.cover_close ? t('seq.step.cover_close') : null,
    e.panel_flats ? t('seq.step.panel_flats') : null,
    e.sky_flats ? t('seq.step.sky_flats') : null,
    e.power_off ? t('seq.step.power_off') : null,
  ])
}

export const ditherOf = (doc: PlanDoc) => doc.form.targets.find((x) => x.dither)?.dither ?? null
export const afFramesOf = (doc: PlanDoc) => doc.form.targets.find((x) => x.autofocus?.every_frames != null)?.autofocus?.every_frames ?? null
export const errThen = (v: string | undefined) => (v === 'skip_target' || v === 'wait' ? v : 'skip_to_end')

export function nightLine(doc: PlanDoc, status: Status | null): string {
  const r = doc.form.rules ?? {}
  const d = ditherOf(doc), frames = afFramesOf(doc)
  const af = join([
    r.af_every_min != null ? t('seq.step.af_min', { minutes: n(r.af_every_min) }) : null,
    frames != null ? t('seq.step.af_frames', { count: frames }) : null,
    r.af_on_filter_change ? t('seq.step.af_filter') : null,
    r.af_on_temp_c != null ? t('seq.step.af_temp', { temp: n(r.af_on_temp_c) }) : null,
  ])
  const cam = status?.guide_camera?.connected ? status.guide_camera.name : null
  return join([
    r.guiding ? (cam ? t('seq.step.guide_with', { camera: cam }) : t('seq.step.guide')) : t('seq.step.no_guide'),
    d ? t('seq.step.dither', { count: d.every_frames }) : null,
    af || null,
    r.recentre_every_min != null ? t('seq.step.recentre', { minutes: n(r.recentre_every_min), arcmin: n(r.recentre_over_arcmin ?? 1) }) : null,
    r.hfr_alert ? t('limits.step_stars', { pct: n(r.hfr_rise_pct ?? 40) }) : null,
    r.cloud_hold ? t('seq.step.clouds') : null,
    t('seq.step.flip', { minutes: n(doc.form.flip?.after_min ?? 5) }),
    t('seq.step.if_fails', { then: t(`seq.insp.err_${errThen(doc.form.defaults?.on_error?.then)}`) }),
  ])
}
/** The same four as the choices of the End's *Then*. */
export const thenOption = (v: string): string => t(v === 'park' ? 'seq.then.park_option' : v === 'home' ? 'seq.then.home_option' : v === 'tracking_off' ? 'seq.then.tracking_off_option' : 'seq.then.none_option')
