import { useEffect, useState } from 'react'
import { AfterBurst as AfterBurstState, AfterMode, api, Status } from '../api'
import { Disclosure, ErrorLine, Field, Switch, useAction } from './ui'
import { useStackInfo } from './Stacking'
import { AFTER_MODE_NAME } from '../vocab'
import { t } from '../i18n'

const MODES: { id: AfterMode; title: string; text: string; warn?: string }[] = [
  { id: 'video', title: AFTER_MODE_NAME.video, get text() { return t('afterburst.write_every_frame_stack_later') } },
  { id: 'video_stack', title: AFTER_MODE_NAME.video_stack, get text() { return t('afterburst.write_every_frame_and_also') } },
  { id: 'stack_only', title: AFTER_MODE_NAME.stack_only, get text() { return t('afterburst.stack_each_burst_from_memory') }, get warn() { return t('afterburst.the_raw_frames_are_not') } },
  { id: 'best_frames', title: AFTER_MODE_NAME.best_frames, get text() { return t('afterburst.stack_from_memory_and_keep') } },
]

const gb = (b: number) => (b >= 1e9 ? t('afterburst.b_gb', { b: (b / 1e9).toFixed(1) }) : t('afterburst.value_mb', { value: Math.max(1, Math.round(b / 1e6)) }))

/**
 * What happens to each burst once it is captured. The plan line says what it costs on disk and whether the stacker can keep up
 * with the gaps between bursts; a mode that cannot be honoured is never quiet (the status bar says so, until dismissed).
 */
export function AfterBurst({ bare, until, status, nFrames, frameBytes, burstSecs, everySecs, bufFrames, onMoreStacking }: { bare?: boolean; /** the recording runs until Stop: video only */ until?: boolean; status: Status; nFrames: number; frameBytes: number; burstSecs: number; everySecs: number; bufFrames: number; onMoreStacking?: () => void }) {
  const a: AfterBurstState | undefined = status.after_burst
  const { err, run } = useAction()
  const [stackInfo, reloadStack] = useStackInfo()
  const sc = stackInfo?.config
  const saveStack = (patch: Record<string, unknown>) => run(async () => { await api('PUT', '/stack/config', patch); reloadStack() })
  const [diskKeep, setDiskKeep] = useState('')
  useEffect(() => { if (sc) setDiskKeep(String(sc.keep_percent)) }, [sc?.keep_percent]) // eslint-disable-line react-hooks/exhaustive-deps
  const [keep, setKeep] = useState('')
  const [raw, setRaw] = useState('')
  useEffect(() => { if (a) { setKeep(String(a.stack_keep_percent)); setRaw(String(a.raw_keep_percent)) } }, [a?.stack_keep_percent, a?.raw_keep_percent]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!a) return null
  const cam = status.camera
  const set = (patch: Record<string, unknown>) => run(() => api('PUT', '/capture/after-burst', patch))
  const stacking = !until && a.mode !== 'video'
  const rawFrac = a.mode === 'video' || a.mode === 'video_stack' ? 1 : a.mode === 'best_frames' ? a.raw_keep_percent / 100 : 0
  // a colour stack is three float planes, a mono one plane (ADR 0041)
  const stackBytes = stacking && cam ? cam.width * cam.height * 4 * (cam.bayer ? 3 : 1) : 0
  const burstBytes = nFrames * frameBytes * rawFrac + stackBytes
  const perHour = everySecs > 0 && burstSecs > 0 ? (3600 / Math.max(everySecs, burstSecs)) * burstBytes : 0
  const stackSecs = nFrames * a.stack_s_per_frame
  const gap = everySecs > 0 ? everySecs - burstSecs : 0

  const body = (
    <>
      <div className="mode-cards" role="group" aria-label={t('afterburst.after_each_burst')}>
        {MODES.map((m) => (
          <button key={m.id} type="button" className="mode-card" aria-pressed={until ? m.id === 'video' : a.mode === m.id} disabled={until && m.id !== 'video'} aria-describedby={until && m.id !== 'video' ? 'after-until' : undefined} onClick={() => set({ mode: m.id })}>
            <b>{m.title}</b><span>{m.text}</span>{m.warn && <em className="mode-warn">{m.warn}</em>}
          </button>
        ))}
      </div>
      {until && <div className="gate-why hint-text" role="note" id="after-until">{t('untilstop.no_stacking')}</div>}
      {stacking && sc && !sc.enabled && <div className="gate-why hint-text" role="note">{t('afterburst.stacking_is_switched_off_stacker')}</div>}
      {stacking && (
        <div className="grid2">
          <Field label={t('afterburst.keep_best_stacked_from_memory')}>{(id) => <input id={id} inputMode="decimal" value={keep} onChange={(e) => setKeep(e.target.value)} onBlur={() => { const v = parseFloat(keep); if (v !== a.stack_keep_percent) void set({ stack_keep_percent: v }) }} />}</Field>
          {a.mode === 'best_frames' && <Field label={t('afterburst.keep_best_saved_as_video')}>{(id) => <input id={id} inputMode="decimal" value={raw} onChange={(e) => setRaw(e.target.value)} onBlur={() => { const v = parseFloat(raw); if (v !== a.raw_keep_percent) void set({ raw_keep_percent: v }) }} />}</Field>}
        </div>
      )}
      {nFrames > 0 && stacking && (
        <p className="hint-text plan">
          {t(rawFrac > 0 ? (perHour > 0 ? 'afterburst.each_burst_video_stack_hour' : 'afterburst.each_burst_video_stack') : (perHour > 0 ? 'afterburst.each_burst_stack_hour' : 'afterburst.each_burst_stack'), { video: rawFrac > 0 ? gb(nFrames * frameBytes * rawFrac) : '', stack: gb(stackBytes), hour: perHour > 0 ? gb(perHour) : '' })}
          {t('afterburst.a_stack_takes_about_stacksecs', { stackSecs: stackSecs.toFixed(stackSecs < 10 ? 1 : 0) })}{gap > 0 ? (stackSecs * a.margin <= gap ? t('afterburst.the_gap_between_bursts_is', { gap: gap.toFixed(0) }) : t('afterburst.the_gap_between_bursts_is_2', { gap: gap.toFixed(0) })) : '.'}
          {bufFrames > 0 && nFrames + 8 > bufFrames ? t('afterburst.a_burst_of_nframes_frames', { nFrames: Math.round(nFrames), bufFrames }) : ''}
        </p>
      )}
      {sc && (
        <Disclosure title={t('afterburst.stacker_settings')} summary={`${sc.enabled ? 'on' : 'off'} · ${sc.multipoint ? 'multi-point' : 'global'} · ${sc.disc_mask ? t('afterburst.black_disc_disc_scale', { disc_scale: Math.round(sc.disc_scale * 100) }) : t('afterburst.disc_kept')}`}>
          <Switch label={t('afterburst.stack_finished_recordings')} checked={sc.enabled} onChange={(v) => void saveStack({ enabled: v })} hint={t('afterburst.off_also_switches_off_stacking')} />
          <Switch label={t('afterburst.multi_point_alignment')} checked={sc.multipoint} onChange={(v) => void saveStack({ multipoint: v })} hint={t('afterburst.a_shift_for_each_patch')} />
          <Field label={t('afterburst.keep_best_stacked_from_a')} hint={t('afterburst.used_for_recordings_stacked_after')}>{(id) => <input id={id} inputMode="decimal" value={diskKeep} onChange={(e) => setDiskKeep(e.target.value)} onBlur={() => { const v = parseFloat(diskKeep); if (v >= 1 && v <= 100 && v !== sc.keep_percent) void saveStack({ keep_percent: v }) }} />}</Field>
          <Switch label={t('afterburst.black_disc_on_prominence_stacks')} checked={sc.disc_mask} onChange={(v) => void saveStack({ disc_mask: v })} hint={t('afterburst.for_a_prominence_lane_recorded')} />
          {sc.disc_mask && <Field label={t('afterburst.black_disc_size_of_the')} hint={t('afterburst.100_is_the_edge_as')}>{(id) => <input id={id} inputMode="numeric" defaultValue={Math.round(sc.disc_scale * 100)} key={sc.disc_scale} onBlur={(e) => { const n = parseFloat(e.target.value); if (n >= 90 && n <= 120 && Math.abs(n / 100 - sc.disc_scale) > 1e-6) void saveStack({ disc_scale: n / 100 }) }} />}</Field>}
          {onMoreStacking && <button type="button" className="quiet small" onClick={onMoreStacking}>{t('afterburst.more_when_to_stack_flat')}</button>}
        </Disclosure>
      )}
      <Disclosure title={t('afterburst.safety_margin')} summary={`${a.margin}×`}>
        <Field label={t('afterburst.plan_a_stack_to_take')} hint={t('afterburst.if_a_stack_might_not')}>{(id) => <input id={id} inputMode="decimal" defaultValue={a.margin} onBlur={(e) => { const v = parseFloat(e.target.value); if (v !== a.margin) void set({ margin: v }) }} />}</Field>
      </Disclosure>
      <ErrorLine error={err} />
    </>
  )
  return bare ? body : <Disclosure tour="after-burst" title={t('afterburst.after_each_burst')} summary={MODES.find((m) => m.id === a.mode)?.title}>{body}</Disclosure>
}
