import { useId, useState } from 'react'
import { api, type Status } from '../../api'
import { ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx } from '../../shell/types'
import { span } from './store'
import { useStackView } from './liveStackView'

const LENGTHS = [2, 5, 10, 20, 30, 60]
const STRETCH = ['auto', 'gentle', 'strong'] as const
const COLOUR = ['natural', 'vivid', 'mono'] as const

/** Why a live stack cannot start now, from what the status already says; the box answers a refusal in its own words. */
export function whyNot(status: Status | null | undefined): string | null {
  if (!status?.camera) return t('deepsky.ls.why_no_camera')
  if (status.capture.state !== 'idle' || status.filter_plan?.phase === 'running' || (!!status.plan_run && !['done', 'ended', 'stopped', 'failed'].includes(status.plan_run.state))) return t('deepsky.ls.why_recording')
  if (status.capture.paused) return t('deepsky.why_paused')
  if (status.guiding.state === 'calibrating') return t('deepsky.why_calibrating')
  return null
}

/** The counts of the stack: frames, light, what was left out and why, the stars it is lined up on. */
export function StackFacts({ s }: { s: NonNullable<Status['live_stack']> }) {
  return (
    <dl className="ds-facts" data-testid="ds-ls-facts">
      <dt>{t('deepsky.ls.target_label')}</dt>
      <dd data-testid="ds-ls-target">{s.target ?? t('deepsky.ls.target_unnamed')}</dd>
      <dt>{t('deepsky.ls.frames_label')}</dt>
      <dd data-testid="ds-ls-frames">{t('deepsky.ls.frames', { count: s.frames_added })} · {t('deepsky.ls.light', { time: span(s.total_exposure_s) })}</dd>
      <dt>{t('deepsky.ls.aligned_label')}</dt>
      <dd>{t('deepsky.ls.stars', { count: s.stars })}</dd>
      <dt>{t('deepsky.ls.left_out_label')}</dt>
      <dd data-testid="ds-ls-left-out">{s.frames_rejected === 0 ? t('deepsky.ls.none_left_out') : t('deepsky.ls.left_out', { count: s.frames_rejected, few: s.rejected_few_stars, loss: s.rejected_star_loss, nomatch: s.rejected_no_match })}</dd>
    </dl>
  )
}

/** The line that says the stack started again by itself, and where the old one went. */
export function restartedLine(r: NonNullable<NonNullable<Status['live_stack']>['restarted']>): string {
  const deg = r.moved_deg != null ? String(r.moved_deg) : ''
  const key = `deepsky.ls.restarted_${r.reason}${r.snapshot ? '_saved' : ''}`
  return t(key, { deg, path: r.snapshot ?? '' })
}

/** The live stack of the Monitor (EAA): start, stop, the stretch and colour of the display, Snapshot, Reset stack with Undo. A phone reads the state only (the phone rule: nothing that acts but the rescue set). */
export function LiveStackBody({ c }: { c: PanelCtx }) {
  const status = c.status
  const s = status?.live_stack ?? null
  const running = s?.state === 'running'
  const { err, busy, run } = useAction()
  const [length, setLength] = useState(10)
  const [view, setView] = useStackView()
  const whyId = useId()
  const startWhy = whyNot(status)
  const [saved, setSaved] = useState<string | null>(null)
  const undo = s?.undo_until_unix != null && s.undo_until_unix * 1000 > Date.now()
  const has = !!s && s.frames_added > 0
  return (
    <div className="ds-ls" data-testid="ds-ls">
      <p className="ds-ls-state" role="status" data-testid="ds-ls-state" data-state={s?.state ?? 'idle'}>
        {s ? t(`deepsky.ls.state_${s.state}`) : t('deepsky.ls.state_idle')}
        {s?.state === 'failed' && s.message ? ` ${s.message}` : ''}
      </p>
      {s && <StackFacts s={s} />}
      {s?.restarted && <p className="hint-text" role="status" data-testid="ds-ls-restarted">{restartedLine(s.restarted)}</p>}
      {s?.reset_suggested && <p className="hint-text" role="status" data-testid="ds-ls-suggest">{t('deepsky.ls.reset_suggested', { count: s.rejected_in_a_row })}</p>}
      {!c.phone && (
        <div className="ds-ls-row">
          <label>{t('deepsky.ls.frame_length')}
            <select value={length} disabled={running} data-testid="ds-ls-length" onChange={(e) => setLength(Number(e.target.value))}>
              {LENGTHS.map((n) => <option key={n} value={n}>{span(n)}</option>)}
            </select>
          </label>
          {running
            ? <button type="button" className="rescue stop" data-testid="ds-ls-stop" disabled={busy} onClick={() => void run(() => api('POST', '/live-stack/stop'))}>{t('deepsky.ls.stop')}</button>
            : <button type="button" className="primary" data-testid="ds-ls-start" data-tour="live-stack-start" disabled={!!startWhy || busy} aria-describedby={startWhy ? whyId : undefined} onClick={() => void run(async () => { setView('stack'); await api('POST', '/live-stack/start', { exposure_s: length }) })}>{t('deepsky.ls.start')}</button>}
        </div>
      )}
      {!c.phone && startWhy && !running && <p className="gate-why hint-text" id={whyId} data-why="" data-testid="ds-ls-why">{startWhy}</p>}
      {!c.phone && s && (
        <>
          <div className="ds-ls-row" role="radiogroup" aria-label={t('deepsky.ls.stretch')}>
            <span className="hint-text">{t('deepsky.ls.stretch')}</span>
            <div className="seg">{STRETCH.map((m) => <button key={m} type="button" role="radio" aria-checked={s.stretch === m} className={s.stretch === m ? 'on' : ''} data-testid={`ds-ls-stretch-${m}`} onClick={() => void run(() => api('PUT', '/live-stack/display', { stretch: m }))}>{t(`deepsky.ls.stretch_${m}`)}</button>)}</div>
          </div>
          <div className="ds-ls-row" role="radiogroup" aria-label={t('deepsky.ls.colour')}>
            <span className="hint-text">{t('deepsky.ls.colour')}</span>
            <div className="seg">{COLOUR.map((m) => <button key={m} type="button" role="radio" aria-checked={s.colour_mode === m} className={s.colour_mode === m ? 'on' : ''} disabled={!s.colour && m !== 'natural'} data-testid={`ds-ls-colour-${m}`} onClick={() => void run(() => api('PUT', '/live-stack/display', { colour: m }))}>{t(`deepsky.ls.colour_${m}`)}</button>)}</div>
          </div>
          {!s.colour && <p className="gate-why hint-text" data-why="">{t('deepsky.ls.why_mono_camera')}</p>}
          <div className="ds-ls-row" role="radiogroup" aria-label={t('deepsky.ls.picture')}>
            <span className="hint-text">{t('deepsky.ls.picture')}</span>
            <div className="seg">{(['stack', 'last'] as const).map((m) => <button key={m} type="button" role="radio" aria-checked={view === m} className={view === m ? 'on' : ''} data-testid={`ds-ls-view-${m}`} onClick={() => setView(m)}>{t(`deepsky.ls.view_${m}`)}</button>)}</div>
          </div>
        </>
      )}
      {!c.phone && s && (
        <div className="ds-ls-row">
          <button type="button" data-testid="ds-ls-snapshot" disabled={!has || busy} onClick={() => void run(async () => { const r = await api<{ path: string }>('POST', '/live-stack/snapshot'); setSaved(r.path) })}>{t('deepsky.ls.snapshot')}</button>
          <button type="button" data-testid="ds-ls-reset" disabled={!has || busy} onClick={() => void run(() => api('POST', '/live-stack/reset'))}>{t('deepsky.ls.reset')}</button>
          {undo && <button type="button" data-testid="ds-ls-undo" disabled={busy} onClick={() => void run(() => api('POST', '/live-stack/undo'))}>{t('deepsky.ls.undo')}</button>}
        </div>
      )}
      {(saved ?? s?.last_snapshot) && <p className="hint-text" role="status" data-testid="ds-ls-saved">{t('deepsky.ls.saved', { path: (saved ?? s?.last_snapshot) as string })}</p>}
      <p className="hint-text">{t('deepsky.ls.raw_note')}</p>
      <ErrorLine error={err} />
    </div>
  )
}
