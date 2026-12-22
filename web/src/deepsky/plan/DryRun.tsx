import { useEffect } from 'react'
import { useStatus } from '../../api'
import { t, tr } from '../../i18n'
import { serverTime, serverTimes } from '../../timeofday'
import type { PanelCtx } from '../../shell/types'
import { refreshCheck, startPlans, useCheck, usePlans, type CheckDoc, type DryLine } from './api'
import { Menu } from './Menu'
import { Issues } from './PlanTargets'
import './plan.css'

/**
 * The Dry run (U4 of docs/project/deep-sky/plan-workspace.md): the model night of `GET /api/plans/{id}/check` in words, one line a step, with the blocking errors
 * and the warnings above it. It touches no device. A line that rests on an estimate that no Pi has measured (the Go to and centre, the autofocus, the flip) is
 * marked as a guess. The sky's part says when it waits (for the recording, or for the box's place) and shows no invented times.
 */
const minutes = (s: number) => String(Math.max(1, Math.round(s / 60)))
const hm = (s: number) => ({ hours: String(Math.floor(s / 3600)), minutes: String(Math.round((s % 3600) / 60)) })

function Line({ l }: { l: DryLine }) {
  return (
    <li data-testid="dry-line" data-kind={l.kind} data-guess={l.guess ? '' : undefined}>
      <time className="dry-time">{serverTime(l.t_local)}</time>
      <span className="dry-text">{serverTimes(tr(l.key, l.params, l.text))}</span>
      {l.guess && <span className="dry-guess" data-testid="dry-guess" title={t('plan.dry.guess_why')}>{t('plan.dry.guess')}</span>}
    </li>
  )
}

function Totals({ check }: { check: CheckDoc }) {
  const tot = check.totals
  const frames = tot.frames_done ?? tot.frames
  return <p className="dry-totals" data-testid="dry-totals">{t('plan.dry.totals', { count: tot.targets, frames, ...hm(tot.exposure_s) })}</p>
}

/** The body, shared by the Sequence tab and the chip's pop-over. */
export function DryRunBody({ recording }: { recording: boolean }) {
  const p = usePlans()
  const check = useCheck(recording)
  useEffect(() => { startPlans() }, [])
  if (!p.doc) return <p className="hint-text" data-testid="dry-none">{t('plan.dry.none')}</p>
  if (!check) return <p className="hint-text" role="status" data-testid="dry-loading">{t('plan.dry.loading')}</p>
  const lines = check.timeline ?? []
  const est = check.estimates
  return (
    <div className="dry-run" data-testid="dry-run" data-check={check.sky_checked ? 'sky' : 'structure'} data-blocking={check.blocking.length ? '' : undefined}>
      <p className="dry-night" data-testid="dry-night">
        {check.dark ? t('plan.dry.night_dark', { night: check.night ?? '', start: serverTime(check.dark.start.t_local), end: serverTime(check.dark.end.t_local) }) : t('plan.dry.night', { night: check.night ?? p.doc.night ?? t('plan.bar.tonight') })}
      </p>
      {check.blocking.length > 0 && (
        <div className="dry-block" data-testid="dry-blocking">
          <p className="dry-head">{t('plan.dry.blocking')}</p>
          <Issues issues={check.blocking.map((i) => ({ ...i, blocking: true }))} testid="dry-blocking-list" />
        </div>
      )}
      {check.warnings.length > 0 && (
        <div className="dry-warn" data-testid="dry-warnings">
          <p className="dry-head">{t('plan.dry.warnings', { count: check.warnings.length })}</p>
          <Issues issues={check.warnings} testid="dry-warnings-list" />
        </div>
      )}
      {check.blocking.length === 0 && check.warnings.length === 0 && check.sky_checked && <p className="hint-text" data-testid="dry-clean">{t('plan.dry.clean')}</p>}
      {check.sky_note && !check.sky_checked && <p className="hint-text" data-testid="dry-sky-note">{tr(check.sky_note.key, check.sky_note.params ?? null, check.sky_note.text)}</p>}
      {lines.length > 0 && <ol className="dry-lines" data-testid="dry-lines">{lines.map((l, i) => <Line key={`${l.t}-${i}`} l={l} />)}</ol>}
      {lines.length === 0 && check.sky_checked && check.blocking.length === 0 && <p className="hint-text" data-testid="dry-empty">{t('plan.dry.empty')}</p>}
      {lines.length > 0 && <Totals check={check} />}
      {est && <p className="hint-text dry-foot" data-testid="dry-estimates">{t('plan.dry.estimates', { centre: minutes(est.centre_s), autofocus: minutes(est.autofocus_s), flip: minutes(est.flip_s) })}</p>}
      <div className="btnrow">
        <button type="button" data-testid="dry-refresh" onClick={() => refreshCheck(recording)}>{t('plan.dry.refresh')}</button>
      </div>
    </div>
  )
}

/** The Sequence tab. */
export function DryRun({ c }: { c: PanelCtx }) {
  const recording = !!c.status && c.status.capture.state !== 'idle'
  return <DryRunBody recording={recording} />
}

/** One count in two words: *2 blocking, 1 warning* (what stops Start, what only deserves a look). */
function chipCount(check: CheckDoc): string {
  const b = check.blocking.length, w = check.warnings.length
  if (b === 0) return t('seq.night.warnings', { count: w })
  return w === 0 ? t('plan.dry.chip_blocking', { count: b }) : t('plan.dry.chip_mixed', { blocking: b, count: w })
}

/** Plan's toolbar chip: *Dry run* with the count of what needs a look (blocking errors and warnings); it opens the same dry run in a pop-over. A read only view, so a phone has it too. */
export function DryRunChip() {
  const { status } = useStatus()
  const recording = !!status && status.capture.state !== 'idle'
  const p = usePlans()
  const check = useCheck(recording)
  const n = check ? check.blocking.length + check.warnings.length : 0
  const blocking = !!check && check.blocking.length > 0
  return (
    <Menu width={448} label={t('plan.dry.chip_label', { count: n })} testid="dry-chip" className="dry-chip" text={check ? <span className="dry-chip-n" data-testid="dry-chip-count" data-blocking={blocking ? '' : undefined}>{chipCount(check)}</span> : t('plan.dry.chip')}>
      {() => (p.doc ? <div className="dry-pop"><DryRunBody recording={recording} /></div> : <p className="hint-text" data-testid="dry-none">{t('plan.dry.none')}</p>)}
    </Menu>
  )
}
