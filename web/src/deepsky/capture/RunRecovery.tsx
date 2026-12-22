import { useEffect, useState } from 'react'
import type { RunRecovery as Recovery } from '../../api'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { askResume, checkText, confirmResume, coolerLine, graceLine, moveText, recoveryHeadline, sayWait, waitText } from '../plan/recovery'

/**
 * What the box found after a restart that cut the run (persistent-run.md (d)): the headline in the box's own words, the checks (not on a phone), what it
 * waits for, the cooler's progress, the grace with its Wait, and Resume. Resume asks first: the first tap sends no confirmation and the box answers with the
 * list of what will move; only the tap on the list's own button confirms it. Nothing here moves the mount except that confirmed tap.
 */
export function RunRecovery({ r, serverMs, phone, resume = true, grace: withGrace = true }: { r: Recovery; serverMs: number | undefined; phone: boolean; resume?: boolean; grace?: boolean }) {
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const waits = r.phase === 'waiting_for_resume'
  // the run goes on, or another recovery begins: the question is over
  useEffect(() => { setErr(null) }, [r.run_id, r.phase])
  const go = (f: () => Promise<unknown>) => {
    setBusy(true); setErr(null)
    f().then(() => undefined, (e: Error) => setErr(e.message)).finally(() => setBusy(false))
  }
  const grace = withGrace ? graceLine(r, serverMs) : null
  const cool = coolerLine(r)
  const checks = r.checks.map((c) => ({ c, text: checkText(c) })).filter((x) => x.text)
  return (
    <div className="run-recovery" data-testid="run-recovery" data-phase={r.phase}>
      <p className="ds-run-text" role="status" data-testid="run-recovery-headline">{recoveryHeadline(r)}</p>
      {!phone && checks.length > 0 && (
        <ul className="hint-text run-recovery-checks" data-testid="run-recovery-checks" aria-label={t('deepsky.recovery.checks')}>
          {checks.map(({ c, text }) => <li key={c.name} data-check={c.name} data-state={c.state}>{text}</li>)}
        </ul>
      )}
      {r.waiting_for.length > 0 && (
        <ul className="hint-text" data-testid="run-recovery-waiting" aria-label={t('deepsky.recovery.waiting_list')}>
          {r.waiting_for.map((w, i) => <li key={w}>{waitText(w, r.waiting_for_keys?.[i])}</li>)}
        </ul>
      )}
      {cool && <p className="hint-text" data-testid="run-recovery-cooler">{cool}</p>}
      {grace && (
        <div className="run-recovery-grace" data-testid="run-recovery-grace">
          <p className="hint-text" role="timer">{grace}</p>
          <button type="button" className="rescue" data-testid="run-recovery-wait" disabled={busy} onClick={() => go(() => sayWait(r.run_id))}>{t('deepsky.recovery.wait')}</button>
        </div>
      )}
      {resume && waits && <ResumeControl r={r} />}
      <ErrorLine error={err} />
    </div>
  )
}

/**
 * Resume, asked first: the first tap sends no confirmation and the box answers with the list of what will move; only the tap on the list's own button confirms it.
 * It is drawn in the run bar on a screen with one, and in the phone's run card on Glance. `sheet`: the question opens upward from the bar instead of in the flow.
 */
export function ResumeControl({ r, sheet = false, onAsk }: { r: Recovery; sheet?: boolean; onAsk?: () => void }) {
  const [asking, setAsking] = useState<string[] | null>(null)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  useEffect(() => { setAsking(null); setErr(null) }, [r.run_id, r.phase])
  const go = (f: () => Promise<unknown>) => {
    setBusy(true); setErr(null)
    f().then(() => setAsking(null), (e: Error) => setErr(e.message)).finally(() => setBusy(false))
  }
  return (
    <>
      {asking && (
        <div className={sheet ? 'tform-needs runbar-sheet' : 'tform-needs'} role="alertdialog" aria-label={t('deepsky.recovery.resume_ask')} data-testid="run-recovery-ask">
          <p>{t('deepsky.recovery.resume_ask')}</p>
          <ul data-testid="run-recovery-will-move">{asking.map((w) => <li key={w}>{moveText(w, r.will_move_keys?.[r.will_move.indexOf(w)])}</li>)}</ul>
          <div className="btnrow">
            <button type="button" autoFocus data-testid="run-recovery-keep" onClick={() => setAsking(null)}>{t('deepsky.recovery.keep_waiting')}</button>
            <button type="button" className="primary" data-testid="run-recovery-confirm" disabled={busy} onClick={() => go(() => confirmResume(r.run_id))}>{t('deepsky.recovery.resume_yes')}</button>
          </div>
        </div>
      )}
      {!asking && (
        <button type="button" className="primary rescue" data-testid="run-recovery-resume" disabled={busy} onClick={() => {
          setBusy(true); setErr(null); onAsk?.()
          askResume(r.run_id).then((list) => { if (list) setAsking(list) }, (e: Error) => setErr(e.message)).finally(() => setBusy(false))
        }}>{t('deepsky.recovery.resume')}</button>
      )}
      <ErrorLine error={err} />
    </>
  )
}
