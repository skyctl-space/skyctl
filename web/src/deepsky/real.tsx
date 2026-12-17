import { api } from '../api'
import { ErrorLine, useAction } from '../components/ui'
import { t } from '../i18n'
import type { PanelCtx, PanelSpec } from '../shell/types'
import { openSettings } from '../boxsettings/route'

/** The two panels that show something of the box already. */
export const liveView: Partial<PanelSpec> = {
  data: { status: ['camera.*'] },
  state: (c) => (c.status?.camera ? { kind: 'ready' } : { kind: 'empty', text: { key: 'deepsky.no_camera' }, next: { label: { key: 'deepsky.box_settings' }, go: () => openSettings('box') } }),
  render: () => <img className="ds-picture" src="/stream.mjpg?fps=4" alt={t('deepsky.p_live_view')} draggable={false} />,
}

function Rescue({ c }: { c: PanelCtx }) {
  const act = useAction()
  const running = !!c.status && c.status.capture.state !== 'idle'
  // the phone's Glance card carries Stop motion and Pause run; the others are on its Run screen (contract C.3)
  const all = !c.phone || c.screen === 'run'
  const soon = (key: string, minor = false) => <button key={key} type="button" className={minor ? 'rescue minor' : 'rescue'} disabled aria-describedby="rescue-why">{t(key)}</button>
  return (
    <>
      <p className="ds-run-text">{t(running ? 'deepsky.capturing' : 'deepsky.idle')}</p>
      {/* Start lives here (the panel cannot be hidden); the sequencer that it starts is not built */}
      {!c.phone && <button type="button" className="rescue minor" disabled aria-describedby="rescue-why">{t('deepsky.tool_start')}</button>}
      <div className="rescue-grid">
        {/* never asks, never greyed */}
        <button type="button" className="rescue stop" data-testid="ds-stop-motion" onClick={() => { void act.run(() => api('POST', '/mount/stop')) }}>{t('deepsky.stop_motion')}</button>
        {soon('deepsky.pause_run')}
        {/* the hardware buttons keep their rows, apart from Skip and Refocus */}
        {all && [soon('deepsky.park'), soon('deepsky.abort'), soon('deepsky.skip', true), soon('deepsky.refocus', true)]}
      </div>
      <ErrorLine error={act.err} />
      <p id="rescue-why" className="hint-text" data-why="">{t('deepsky.rescue_soon')}</p>
    </>
  )
}
export const runState: Partial<PanelSpec> = {
  data: { status: ['capture.state'] },
  actions: [{ id: 'stop_motion', route: 'POST /api/mount/stop', tag: 'session', confirm: 'none', rescue: true }],
  summary: (c) => ({ text: { key: c.status && c.status.capture.state !== 'idle' ? 'deepsky.capturing' : 'deepsky.idle' } }),
  render: (c) => <Rescue c={c} />,
}
