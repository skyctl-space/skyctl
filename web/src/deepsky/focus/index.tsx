import { useState } from 'react'
import { api } from '../../api'
import { InlineConfirm } from '../../components/InlineConfirm'
import { ErrorLine, useAction } from '../../components/ui'
import { InfoTip, Term } from '../../components/Term'
import { t, tr } from '../../i18n'
import { FocuserPanel } from '../../components/FocuserPanel'
import { StarSize } from '../../components/StarSize'
import { FocuserCard } from '../monitor/FocusCards'
import { StarCurve } from '../../components/StarCurve'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { notReadyWhy } from '../singleExposures'

function FocusBody({ c }: { c: PanelCtx }) {
  const status = c.status
  const f = status?.focuser
  const run = status?.star_focus ?? null
  const running = run?.phase === 'running'
  const act = useAction()
  const [ask, setAsk] = useState(false)
  const still = !!status?.camera?.manual_exposure
  const recording = !!status && status.capture.state !== 'idle'
  const why = !f ? t('deepsky.focus_no_focuser') : !still ? notReadyWhy(status) : recording ? t('deepsky.why_recording') : null
  const done = !!run && run.phase === 'done'
  const noSetup = !f?.setup
  const keep = () => void act.run(() => api('POST', '/focuser/save-position'))
  // advisory only: the box never refuses by the clock; stars are hard to find while the Sun is above civil twilight
  const bright = !!status?.sky_sun && status.sky_sun.altitude_deg > -6
  const go = () => { setAsk(false); void act.run(() => api('POST', '/night/autofocus', {})) }
  return (
    <div className="focus-star" data-testid="ds-focus">
      {f && <p className="ds-facts">{t('deepsky.focus_at', { position: f.position, max: f.max_step })}</p>}
      {/* the solar screen's focuser pad (position, step size, - and +, Stop; greyed with its reason while a recording runs) and its star-size readout */}
      {f && <div data-testid="ds-focus-pad"><FocuserPanel status={status} part="pad" /></div>}
      <div data-testid="ds-focus-size"><StarSize status={status} singleFrames /></div>
      {running ? (
        <>
          <p className="ds-facts" role="status">{t('deepsky.focus_running', { done: run.points.length, total: run.planned })}</p>
          <button type="button" className="rescue stop" data-testid="ds-focus-stop" onClick={() => void act.run(() => api('POST', '/night/autofocus/stop'))}>{t('deepsky.focus_stop')}</button>
        </>
      ) : ask ? (
        <InlineConfirm label={t('deepsky.focus_start')} text={t('deepsky.focus_ask')} action={t('deepsky.focus_start')} onCancel={() => setAsk(false)} onConfirm={go} />
      ) : (
        <button type="button" data-testid="ds-focus-start" disabled={!!why || act.busy} aria-describedby={why ? 'ds-focus-why' : undefined} onClick={() => setAsk(true)}>{t('deepsky.focus_start')}</button>
      )}
      {bright && !running && <p className="hint-text" role="note" data-testid="ds-focus-day">{t('deepsky.focus_daytime', { altitude: Math.round(status!.sky_sun!.altitude_deg) })}</p>}
      {why && !running && <p className="hint-text" id="ds-focus-why" data-why="">{why}</p>}
      {run && (
        <>
          <StarCurve points={run.points} best={run.best} />
          {run.points.length > 0 && (
            <table className="focus-points" data-testid="ds-focus-points">
              <thead><tr><th>{t('deepsky.focus_col_position')}</th><th>{t('deepsky.focus_col_hfr')}</th><th>{t('deepsky.focus_col_stars')}</th></tr></thead>
              <tbody>{run.points.map((p) => <tr key={p[0]}><td>{p[0]}</td><td>{p[1].toFixed(2)}</td><td>{p[2]}</td></tr>)}</tbody>
            </table>
          )}
          {run.fit && <p className="hint-text" data-testid="ds-focus-fit">{t('deepsky.focus_fit', { dropped: run.fit.dropped, rms: run.fit.rms_px.toFixed(2), backlash: run.backlash })}{run.recentred ? ` ${t('deepsky.focus_recentred')}` : ''}</p>}
          {!running && <p className={run.phase === 'failed' ? 'solve-fail' : 'hint-text'} role={run.phase === 'failed' ? 'alert' : 'status'} data-testid="ds-focus-result">{tr(run.message_key, run.message_params, run.message)}</p>}
          {done && (
            <>
              <button type="button" data-testid="ds-focus-keep" disabled={noSetup || act.busy || !!f?.moving} aria-describedby={noSetup ? 'ds-focus-keep-why' : undefined} onClick={keep}>{t('deepsky.focus_keep')}</button>
              {noSetup && <p className="hint-text" id="ds-focus-keep-why" data-why="">{t('deepsky.focus_keep_why')}</p>}
              <InfoTip title={t('deepsky.p_focus')} text={t('deepsky.focus_keep_note')} />
            </>
          )}
        </>
      )}
      <p className="ds-facts"><Term id="hfr" /></p>
      <p className="ds-facts"><InfoTip title={t('deepsky.p_focus')} text={t('deepsky.focus_note')} /></p>
      <ErrorLine error={act.err} />
    </div>
  )
}

export const focus: Partial<PanelSpec> = {
  data: { status: ['focuser.*', 'star_focus', 'camera.manual_exposure', 'capture.state', 'sky_sun.*'] },
  actions: [
    { id: 'move', route: 'POST /api/focuser/move', tag: 'moves', confirm: 'none' },
    { id: 'halt', route: 'POST /api/focuser/halt', tag: 'session', confirm: 'none' },
    { id: 'start', route: 'POST /api/night/autofocus', tag: 'moves', confirm: 'inline' },
    { id: 'keep', route: 'POST /api/focuser/save-position', tag: 'settings', confirm: 'none' },
    { id: 'stop', route: 'POST /api/night/autofocus/stop', tag: 'session', confirm: 'none', rescue: true },
  ],
  summary: (c) => ({ text: { key: c.status?.focuser ? (c.status.star_focus?.phase === 'running' ? 'deepsky.focus_summary_running' : 'deepsky.mon.ready') : 'deepsky.focus_no_focuser' }, tone: !c.status?.focuser ? 'off' : c.status.star_focus?.phase === 'running' ? 'info' : 'ok' }),
  // the Monitor's card is the compact one of the approved drawing; Equipment keeps the pad, the sweep and the curve
  render: (c) => (c.workspace === 'monitor' ? <FocuserCard c={c} /> : <FocusBody c={c} />),
}
