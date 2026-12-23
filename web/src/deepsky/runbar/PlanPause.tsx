import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import { ErrorLine } from '../../components/ui'
import { t } from '../../i18n'
import { activeRun } from '../plan/run'
import { moveText } from '../plan/recovery'

/**
 * *Pause run* and *Resume run* of a plan run (`POST /api/run/{id}/pause` and `/resume`, #1066). A pause holds the run after the frame in progress, so nothing
 * is lost and nothing is asked. A resume that moves the mount is asked first: the box answers 409 with what will move, and only the confirmed tap sends
 * `confirm: true`. While something asked is not done yet (`status.plan_run.pending`) the button waits and says so. `sheet`: the question opens above the run bar.
 */
export function PlanPause({ status, sheet = false, onAsk }: { status: Status | null; sheet?: boolean; onAsk?: () => void }) {
  const run = activeRun(status)
  const [asking, setAsking] = useState<string[] | null>(null)
  const [busy, setBusy] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const paused = run?.state === 'paused'
  useEffect(() => { setAsking(null); setErr(null) }, [run?.run_id, run?.state])
  if (!run) return null
  const id = encodeURIComponent(run.run_id ?? 'active')
  const send = (path: 'pause' | 'resume', body: unknown) => {
    setBusy(true); setErr(null)
    api('POST', `/run/${id}/${path}`, body).then(() => setAsking(null), (e: Error & { status?: number; body?: { will_move?: string[] } }) => {
      if (path === 'resume' && e.status === 409 && Array.isArray(e.body?.will_move)) setAsking(e.body.will_move)
      else setErr(e.message)
    }).finally(() => setBusy(false))
  }
  const waiting = run.pending
  return (
    <>
      {asking && (
        <div className={sheet ? 'tform-needs runbar-sheet' : 'tform-needs'} role="alertdialog" aria-label={t('deepsky.recovery.resume_ask')} data-testid="run-resume-ask">
          <p>{t('deepsky.recovery.resume_ask')}</p>
          <ul>{asking.map((w) => <li key={w}>{moveText(w)}</li>)}</ul>
          <div className="btnrow">
            <button type="button" autoFocus onClick={() => setAsking(null)}>{t('deepsky.recovery.keep_waiting')}</button>
            <button type="button" className="primary" data-testid="run-resume-confirm" disabled={busy} onClick={() => send('resume', { confirm: true })}>{t('deepsky.recovery.resume_yes')}</button>
          </div>
        </div>
      )}
      {!asking && (
        <button type="button" className={waiting ? 'rescue why-in' : 'rescue'} data-testid="ds-pause" disabled={busy || !!waiting} aria-describedby={waiting ? 'run-pending-why' : undefined}
          onClick={() => { onAsk?.(); send(paused ? 'resume' : 'pause', {}) }}>
          {t(paused ? 'deepsky.resume_run' : 'deepsky.pause_run')}{waiting && <small id="run-pending-why" data-testid="ds-pause-why">{t(`deepsky.pending_${waiting}`)}</small>}
        </button>
      )}
      <ErrorLine error={err} />
    </>
  )
}
