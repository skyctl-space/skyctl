import { useState } from 'react'
import { api, type Status } from '../../api'
import { arcmin, dms, hms } from '../../components/SolveOverlay'
import { ErrorLine, useAction } from '../../components/ui'
import { t, tr } from '../../i18n'
import { StillButton } from '../../components/StillButton'

/**
 * One *Solve* and one *Sync to this solve* in the Target form (walk-through decision 4), before the Last solve panel exists. Solve takes the picture on the
 * screen and says where it points; Sync tells the mount that is where it is (`POST /api/solve/sync`, which moves nothing) and only after the person confirms.
 * No Go to, no centring: those are Centre on's.
 */
export function SolveSync({ status, idle, still }: { status: Status | null; idle: boolean; still: boolean }) {
  const [asking, setAsking] = useState(false)
  const { err, busy, run } = useAction()
  const sv = status?.solver, solve = status?.solve, m = status?.mount, cam = status?.camera
  const solving = solve?.phase === 'solving'
  const solved = solve?.phase === 'solved' && solve.ra_hours != null && solve.dec_deg != null
  const noPicture = cam?.manual_exposure === true && cam.picture_ready === false
  const solveWhy = !cam ? t('deepsky.why_no_camera') : !idle ? t('deepsky.why_recording') : !still ? t('deepsky.centre_why_still') : noPicture ? t('deepsky.solve_why_picture') : !sv?.ready ? (sv?.reason ?? t('deepsky.centre_why_solver')) : null
  const moving = !!status?.goto || !!m?.slewing || status?.recentre?.phase === 'running'
  const syncWhy = !solved ? t('deepsky.sync_why_solve') : !m ? t('deepsky.no_mount') : !m.can_sync ? t('deepsky.sync_why_driver') : m.park === 'parked' || m.park === 'parking' ? t('deepsky.parked') : moving ? t('deepsky.sync_why_moving') : !idle ? t('deepsky.why_recording') : null
  return (
    <div className="tform-centre" data-testid="ds-solve-sync">
      {solving ? (
        <div className="btnrow tight">
          <button type="button" className="wide grow" disabled>{t('deepsky.solving', { seconds: Math.floor(solve?.seconds ?? 0) })}</button>
          <button type="button" className="danger" data-testid="ds-solve-cancel" disabled={busy} onClick={() => void run(() => api('POST', '/solve/cancel'))}>{t('deepsky.centre_cancel')}</button>
        </div>
      ) : (
        <div className="btnrow">
          <button type="button" data-testid="ds-solve" disabled={busy || !!solveWhy} aria-describedby={solveWhy ? 'ds-solve-why' : undefined} onClick={() => { setAsking(false); void run(() => api('POST', '/solve', {})) }}>{solved ? t('deepsky.solve_again') : t('deepsky.solve')}</button>
          {!asking && <button type="button" data-testid="ds-sync-ask" disabled={busy || !!syncWhy || solve?.synced} aria-describedby={syncWhy ? 'ds-solve-why' : undefined} onClick={() => setAsking(true)}>{t('deepsky.sync')}</button>}
        </div>
      )}
      {solved && !solving && (
        <p className="ds-facts" role="status" data-testid="ds-solve-result">
          {t('deepsky.solve_result', { ra: hms(solve.ra_hours!), dec: dms(solve.dec_deg!) })}{solve.offset_arcmin != null ? ` ${t('deepsky.solve_offset', { offset: arcmin(solve.offset_arcmin) })}` : ''}{solve.synced ? ` ${t('deepsky.solve_synced')}` : ''}
        </p>
      )}
      {solve?.phase === 'failed' && !solving && <p className="solve-fail" role="alert">{tr(solve.message_key, solve.message_params, solve.message)}</p>}
      {asking && (
        <div className="tform-needs" role="alertdialog" aria-label={t('deepsky.sync_ask_label')} data-testid="ds-sync-ask-box">
          <p>{t(solve?.offset_arcmin != null ? 'deepsky.sync_ask_offset' : 'deepsky.sync_ask', { offset: solve?.offset_arcmin != null ? arcmin(solve.offset_arcmin) : '' })}</p>
          <div className="btnrow">
            <button type="button" autoFocus onClick={() => setAsking(false)}>{t('deepsky.centre_cancel')}</button>
            <button type="button" className="primary" data-testid="ds-sync-go" disabled={busy || !!syncWhy} onClick={() => void run(async () => { await api('POST', '/solve/sync', {}); setAsking(false) })}>{t('deepsky.sync_go')}</button>
          </div>
        </div>
      )}
      {(solveWhy || syncWhy) && !solving && <p className="hint-text" id="ds-solve-why" data-why="">{solveWhy ?? syncWhy}</p>}
      {!still && !!cam && idle && !solving && <StillButton status={status} />}
      <ErrorLine error={err} />
    </div>
  )
}
