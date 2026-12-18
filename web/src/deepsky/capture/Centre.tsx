import { useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import { ErrorLine, useAction } from '../../components/ui'
import { Term } from '../../components/Term'
import { t, tr } from '../../i18n'
import { lastObjectOf } from './store'

/** Centre the last object looked at in the sky: the server goes to it, solves, syncs and goes again until the picture is within the tolerance. It moves the mount, so it asks first. */
export function Centre({ status, idle, still }: { status: Status | null; idle: boolean; still: boolean }) {
  const [obj, setObj] = useState(lastObjectOf)
  // the sky sheet writes the recent objects in this page: read them again when it closes
  useEffect(() => {
    const f = () => setObj(lastObjectOf())
    window.addEventListener('popstate', f); window.addEventListener('hashchange', f)
    return () => { window.removeEventListener('popstate', f); window.removeEventListener('hashchange', f) }
  }, [])
  const [asking, setAsking] = useState(false)
  const { err, busy, run } = useAction()
  const r = status?.recentre ?? null
  const running = r?.phase === 'running'
  const usable = !!obj && !obj.id.startsWith('body:')
  const why = !status?.mount ? t('deepsky.no_mount') : !status.camera ? t('deepsky.why_no_camera') : !still ? t('deepsky.centre_why_still') : !status.solver?.ready ? (status.solver?.reason ?? t('deepsky.centre_why_solver')) : !usable ? t('deepsky.centre_why_object') : !idle ? t('deepsky.why_recording') : null
  const go = () => { setAsking(false); void run(() => api('POST', '/night/recentre', { object_id: obj!.id, confirm: true })) }
  return (
    <div className="tform-centre" data-testid="ds-centre">
      {running ? (
        <>
          <p className="ds-facts" role="status">{t('deepsky.centre_running', { round: Math.max(r.round, 1), rounds: r.max_rounds, stage: t(`deepsky.centre_stage_${r.stage || 'goto'}`) })}</p>
          <button type="button" className="rescue stop" data-testid="ds-centre-stop" onClick={() => void run(() => api('POST', '/night/recentre/stop'))}>{t('deepsky.centre_stop')}</button>
        </>
      ) : asking ? (
        <div className="tform-needs" role="alertdialog" aria-label={t('deepsky.centre_ask', { name: obj?.name ?? '' })}>
          <p>{t('deepsky.centre_ask', { name: obj?.name ?? '' })}</p>
          <div className="btnrow">
            <button type="button" autoFocus onClick={() => setAsking(false)}>{t('deepsky.centre_cancel')}</button>
            <button type="button" className="primary" data-testid="ds-centre-go" disabled={busy} onClick={go}>{t('deepsky.centre_move')}</button>
          </div>
        </div>
      ) : (
        <button type="button" data-testid="ds-centre-ask" disabled={!!why || busy} aria-describedby={why ? 'ds-centre-why' : undefined} onClick={() => setAsking(true)}>{t('deepsky.centre_button', { name: obj?.name ?? '' })}</button>
      )}
      <p className="ds-facts"><Term id="recentre" /></p>
      {r && !running && <p className="hint-text" role="status" data-testid="ds-centre-result">{tr(r.message_key, r.message_params, r.message)}{r.offsets_arcmin.length > 0 ? ` (${r.offsets_arcmin.map((o) => o.toFixed(1)).join(', ')} \u2032)` : ''}</p>}
      {why && !running && <p className="hint-text" id="ds-centre-why" data-why="">{why}</p>}
      <ErrorLine error={err} />
    </div>
  )
}
