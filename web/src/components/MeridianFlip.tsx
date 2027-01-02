import { useState } from 'react'
import { api, Status } from '../api'
import { Disclosure, ErrorLine, RangeField, Switch, useAction } from './ui'
import { useSetting } from '../settings'
import { isSun, noun, profileOf, why } from '../profile'
import { Why } from './Profile'
import { t } from '../i18n'
import { formatTime } from '../timeofday'

const mins = (m: number) => { const a = Math.abs(m); return a >= 90 ? `${(a / 60).toFixed(1)} h` : t('meridianflip.a_min', { a: Math.round(a) }) }

/** The one line a closed Meridian flip row carries: whether the automatic flip is on, and when the object crosses. */
export function flipSummary(status: Status): string {
  const sky = status.flip_target ?? status.sky_sun
  const auto = status.auto_flip?.enabled ? t('meridianflip.auto_on') : t('meridianflip.auto_off')
  if (!status.site || !sky) return t('meridianflip.auto_needs_your_site', { auto })
  const m = sky.minutes_to_meridian
  return `${auto} · ${m >= 0 ? t('meridianflip.crosses_in_value', { value: mins(m) }) : t('meridianflip.crossed_value_ago', { value: mins(m) })}`
}

/** Meridian flip assist: remembers where you pointed and where the Sun was, goes back there after the flip, and re-centres. */
export function MeridianFlip({ status, openAuto, onAutoToggle }: { status: Status; /** the Focus tab's link: open the row that holds Focus after the flip */ openAuto?: boolean; /** the owner keeps the row's state, so it stays open when the Aim tab swaps to the flip's steps */ onAutoToggle?: (open: boolean) => void }) {
  const { err, busy, run } = useAction()
  const [ask, setAsk] = useState<null | 'flip' | 'restore'>(null)
  const sky = status.flip_target ?? status.sky_sun
  const prof = profileOf(status)
  const body = status.flip_target?.name ?? noun(prof)
  const offFlip = status.mount?.alt_az ? t('meridianflip.alt_az_no_flip') : why(prof, 'flip') ?? (prof === 'planet' && !status.target ? t('meridianflip.go_to_a_planet_once') : null)
  const f = status.flip
  const last = status.last_flip as { pre?: { unix?: number; ra_hours?: number; sun_x?: number; sun_y?: number }; slew_s?: number | null; total_s?: number; image_turned_over?: boolean | null; post_error_px?: number | null; result?: string } | null | undefined
  const go = (restore: boolean) => run(async () => { await api('POST', '/mount/flip', { confirm: true, restore }); setAsk(null) })
  return (
    <div>
      {sky ? <p className="hint-text"><b>{sky.minutes_to_meridian >= 0 ? t('meridianflip.the_body_crosses_the_meridian', { body, minutes_to_meridian: mins(sky.minutes_to_meridian) }) : t('meridianflip.the_body_crossed_the_meridian', { body, minutes_to_meridian: mins(sky.minutes_to_meridian) })}</b>{' '}{t('meridianflip.the_mount_s_own_limits')}</p> : <p className="hint-text">{t('meridianflip.needs_your_site_to_say', { body })}</p>}
      <Why id="why-flip" text={offFlip} subject={t('meridianflip.meridian_flip')} />
      {f && <div className="hint-text" role="status">{t('meridianflip.flip_in_progress_phase', { phase: f.phase })}{f.detail ? `, ${f.detail}` : ''}{' '}{t('meridianflip.elapsed_s_s_stop_cancels', { elapsed_s: Math.round(f.elapsed_s) })}</div>}
      <div className="flip-action">
        <button type="button" className="wide" disabled={busy || !!f || !!offFlip} aria-describedby={offFlip ? 'why-flip' : undefined} onClick={() => run(() => api('POST', '/mount/flip', { record_only: true }))}>{t('meridianflip.record_position')}</button>
        <p className="hint-text">{t('meridianflip.before_the_flip_saves_where', { body })}</p>
      </div>
      {ask === null ? (
        <>
          <div className="flip-action">
            <button type="button" className="wide" disabled={busy || !!f || !!offFlip} aria-describedby={offFlip ? 'why-flip' : undefined} onClick={() => setAsk('flip')}>{t('meridianflip.flip_and_re_centre')}</button>
            <p className="hint-text">{t('meridianflip.records_flips_the_mount_turns')}{' '}{t(status.flip_target?.rate === 'lunar' ? 'aimtab.rate_lunar' : status.flip_target?.rate === 'sidereal' ? 'aimtab.rate_sidereal' : 'aimtab.rate_solar')}{' '}{t('meridianflip.rate_and_brings_the_body', { body })}</p>
          </div>
          <div className="flip-action">
            <button type="button" className="wide" disabled={busy || !!f || !last?.pre || !!offFlip} aria-describedby={offFlip ? 'why-flip' : undefined} onClick={() => setAsk('restore')}>{t('meridianflip.restore_after_a_manual_flip')}</button>
            <p className="hint-text">{t('meridianflip.after_you_flipped_by_hand')}</p>
          </div>
        </>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={t('meridianflip.meridian_flip')}>
          {isSun(prof) && !status.flip_target && <p className="warn" data-testid="solar-filter-warning">{t('aimtab.check_the_solar_filter')}</p>}
          <p>{ask === 'flip' ? t('meridianflip.the_mount_will_slew_and') : t('meridianflip.the_mount_will_slew_back')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(null)}>{t('meridianflip.cancel')}</button>
            <button type="button" className="danger grow" disabled={busy} onClick={() => go(ask === 'restore')}>{ask === 'flip' ? t('meridianflip.flip') : t('meridianflip.restore')}</button>
          </div>
        </div>
      )}
      {last?.pre && (
        <div className="hint-text">
          {t('meridianflip.recorded_unix_body_at_sun', { unix: last.pre.unix ? formatTime(new Date(last.pre.unix * 1000), { hour: 'numeric', minute: '2-digit', second: '2-digit' }) : '', body, sun_x: Math.round(last.pre.sun_x ?? 0), sun_y: Math.round(last.pre.sun_y ?? 0) })}{last.total_s != null && <>{' '}{t('meridianflip.last_flip_slew')}{' '}{last.slew_s != null ? `${last.slew_s.toFixed(0)} s` : '?'}{t('meridianflip.total_total_s_s_image', { total_s: last.total_s.toFixed(0) })}{' '}{last.image_turned_over ? t('meridianflip.turned_over') : t('meridianflip.not_turned_over')}{last.post_error_px != null ? t('meridianflip.post_error_px_px_off', { post_error_px: last.post_error_px.toFixed(1) }) : ''}.</>}
          {last.result && <> {last.result}</>}
        </div>
      )}
      <Disclosure open={openAuto || undefined} onToggle={onAutoToggle} title={t('meridianflip.automatic_flip_and_turning')} summary={status.auto_flip?.enabled ? t('meridianflip.auto_on') : t('meridianflip.auto_off')}>
        <AutoFlip status={status} off={!!offFlip} />
        <FlipAutofocus status={status} />
        <FlipRotation status={status} />
      </Disclosure>
      <ErrorLine error={err} />
    </div>
  )
}

const STAGE: Record<string, string> = {
  get waiting() { return t('meridianflip.waiting_for_the_meridian') },
  get recorded() { return t('meridianflip.position_recorded_flips_after_the') },
  get flipping() { return t('meridianflip.flipping_now') },
  get done() { return t('meridianflip.flipped_for_this_crossing') },
}

/**
 * Turning the picture back over after a flip (issue #81): after a flip that turned the mount over, frames recorded
 * from then on are rotated 180 degrees, so the whole session keeps one orientation. Off by default; a second
 * turned-over flip puts the raw picture back as it was, and the turning stops with it.
 */
function FlipRotation({ status }: { status: Status }) {
  const { err, run } = useAction()
  const r = status.flip_rotation
  const put = (patch: { rotate_recordings?: boolean; rotate_live?: boolean }) => run(() => api('PUT', '/mount/flip-rotation', patch))
  const state = !r?.active ? t('meridianflip.no_flip_that_turned_the')
    : r.rotate_recordings ? t('meridianflip.turned_over_flip_at_flip', { flip_unix: r.flip_unix ? formatTime(new Date(r.flip_unix * 1000), { hour: 'numeric', minute: '2-digit', second: '2-digit' }) : '?', turned_over_from: r.turned_over_from === 'assumed' ? t('meridianflip.assumed_from_the_mount_being') : '' })
    : t('meridianflip.turned_over_but_recordings_are')
  return (
    <div className="autoflip">
      <Switch label={t('meridianflip.turn_recordings_over_after_a')} checked={!!r?.rotate_recordings} onChange={(on) => put({ rotate_recordings: on })} hint={t('meridianflip.state_the_turn_is_a', { state })} />
      <Switch label={t('meridianflip.also_turn_the_live_view')} checked={!!r?.rotate_live} onChange={(on) => put({ rotate_live: on })} hint={t('meridianflip.the_picture_on_screen_turns')} />
      <ErrorLine error={err} />
    </div>
  )
}

/**
 * Focus after a flip: once the target is back in its framing, and before a paused recording goes on, a short autofocus sweep runs around the
 * focuser's position. On by default; it needs a focuser, and the recording goes on whatever it found.
 */
function FlipAutofocus({ status }: { status: Status }) {
  const { err, run } = useAction()
  const a = status.flip_autofocus
  const focuser = !!status.focuser
  const hint = !focuser ? t('meridianflip.focus_after_flip_needs_focuser')
    : a?.running ? t('meridianflip.focus_after_flip_running')
    : t('meridianflip.focus_after_flip_hint', { span: a?.span ?? 200 })
  return (
    <div className="autoflip" data-testid="flip-autofocus">
      <Switch label={t('meridianflip.focus_after_flip')} checked={!!a?.enabled} disabled={!focuser} onChange={(on) => run(() => api('PUT', '/mount/flip-autofocus', { enabled: on }))} hint={hint} />
      <ErrorLine error={err} />
    </div>
  )
}

/** Unattended flip: records the position before the meridian, then flips (and recalibrates if it was guiding). */
function AutoFlip({ status, off }: { status: Status; off: boolean }) {
  const { err, run } = useAction()
  const a = status.auto_flip
  const [record, setRecord] = useSetting<number>('autoflip.record', a?.record_min ?? 5)
  const [after, setAfter] = useSetting<number>('autoflip.after', a?.flip_min ?? 1)
  const put = (enabled: boolean, r = a?.record_min ?? record, f = a?.flip_min ?? after) => run(() => api('PUT', '/mount/autoflip', { enabled, record_min: r, flip_min: f }))
  return (
    <div className="autoflip">
      <Switch label={t('meridianflip.flip_automatically')} checked={!!a?.enabled} disabled={!status.site || !status.mount || (off && !a?.enabled)} describedBy="why-flip" onChange={(on) => put(on)} hint={!status.site ? t('meridianflip.needs_your_site') : !status.mount ? t('meridianflip.connect_the_mount_first') : a?.enabled ? STAGE[a.stage] ?? '' : t('meridianflip.unattended_records_the_position_a')} />
      {a?.enabled && (
        <>
          <RangeField label={t('meridianflip.record_before_the_meridian')} value={a.record_min} min={1} max={30} step={1} show={t('meridianflip.record_min_min', { record_min: a.record_min })} onChange={(v) => { setRecord(v); put(true, v, a.flip_min) }} />
          <RangeField label={t('meridianflip.flip_after_the_meridian')} value={a.flip_min} min={0} max={20} step={0.5} show={t('meridianflip.flip_min_min', { flip_min: a.flip_min })} onChange={(v) => { setAfter(v); put(true, a.record_min, v) }} />
          <p className="hint-text">{t('meridianflip.set_the_mount_s_own')}</p>
          <div className="patience" data-testid="flip-patience" role="group" aria-label={t('meridianflip.patience_title')}>
            <div className="frow"><b>{t('meridianflip.patience_title')}</b><span className="ftime">{t('meridianflip.patience_value', { minutes: 15 })}</span></div>
            <p className="hint-text">{t('meridianflip.patience_hint')}</p>
          </div>
        </>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
