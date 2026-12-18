import { api } from '../../api'
import { MountConnect, MountHeader, PointingOffset, SendHome } from '../../components/AimTab'
import { MountPosition } from '../../components/MountPosition'
import { RotatorBody } from '../../components/RotatorCard'
import { RotatorPanel } from '../../components/RotatorPanel'
import { Pad } from '../../components/SlewPad'
import { SyncPanel } from '../../components/SyncPanel'
import { Disclosure, ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { SkyEntry } from '../../sky/SkyEntry'

/** The Mount and Rotator panels: the same controls as the solar screen, against the same routes. Park is not built (#718). */
function Mount({ c }: { c: PanelCtx }) {
  const act = useAction()
  const status = c.status
  if (!status?.mount) return <MountConnect />
  const m = status.mount
  const parked = m.park === 'parked' || m.park === 'parking'
  const recording = status.capture.state !== 'idle'
  const locked = parked ? t('deepsky.mount.parked_why') : status.goto ? t('deepsky.mount.goto_why') : null
  return (
    <>
      <MountHeader status={status} parked={parked} ask />
      {parked && <p className="pf-why" role="note">{t('deepsky.mount.parked_why')}</p>}
      <MountPosition status={status} />
      <button type="button" className="stop rescue" data-testid="ds-mount-stop" onClick={() => { void act.run(() => api('POST', '/mount/stop')) }}>{t('deepsky.stop_motion')}</button>
      <SkyEntry />
      <Disclosure title={t('deepsky.mount.pad')}>
        <Pad status={status} locked={!!locked} keys={false} />
        {locked && <p className="gate-why hint-text" role="note">{locked}</p>}
      </Disclosure>
      <Disclosure title={t('deepsky.mount.sync')}>
        {m.can_sync ? <SyncPanel status={status} disabled={parked || !!status.goto} /> : <p className="hint-text">{t('deepsky.mount.no_sync')}</p>}
      </Disclosure>
      <PointingOffset status={status} />
      <SendHome status={status} disabled={parked || recording} reason={parked ? t('deepsky.mount.parked_why') : recording ? t('deepsky.mount.recording_why') : null} />
      {/* home and park are two places (a mount may have both); park is not built */}
      <div className="rescue-grid">
        {(['park', 'unpark', 'set_park'] as const).map((k) => <button key={k} type="button" disabled aria-describedby="ds-park-why">{t(`deepsky.mount.${k}`)}</button>)}
      </div>
      <p id="ds-park-why" className="hint-text" data-why="">{t('deepsky.mount.park_soon')}</p>
      <button type="button" className="quiet" onClick={() => { void act.run(() => api('POST', '/mount/disconnect')) }}>{t('deepsky.mount.disconnect')}</button>
      <ErrorLine error={act.err} />
    </>
  )
}

export const mount: Partial<PanelSpec> = {
  data: { status: ['mount.*', 'goto', 'capture.state', 'sky_targets'] },
  actions: [
    { id: 'stop_motion', route: 'POST /api/mount/stop', tag: 'session', confirm: 'none', rescue: true },
    { id: 'connect', route: 'POST /api/mount/connect', tag: 'session', confirm: 'none' },
    { id: 'disconnect', route: 'POST /api/mount/disconnect', tag: 'session', confirm: 'none' },
    { id: 'tracking', route: 'POST /api/mount/tracking', tag: 'moves', confirm: 'inline' },
    { id: 'slew', route: 'POST /api/mount/slew', tag: 'moves', confirm: 'lease' },
    { id: 'home', route: 'POST /api/mount/home', tag: 'moves', confirm: 'inline' },
    { id: 'sync', route: 'POST /api/mount/sync', tag: 'moves', confirm: 'inline' },
    { id: 'offset', route: 'POST /api/mount/pointing-offset', tag: 'settings', confirm: 'none' },
  ],
  summary: (c) => {
    const m = c.status?.mount
    return { text: { key: !m ? 'deepsky.mount.none' : m.park === 'parked' ? 'deepsky.mount.is_parked' : m.slewing ? 'deepsky.mount.slewing' : m.tracking ? 'deepsky.mount.tracking' : 'deepsky.mount.stopped' } }
  },
  render: (c) => <Mount c={c} />,
}

export const rotator: Partial<PanelSpec> = {
  data: { status: ['rotator.*', 'capture.state'] },
  actions: [
    { id: 'open', route: 'POST /api/rotator/open', tag: 'session', confirm: 'none' },
    { id: 'close', route: 'POST /api/rotator/close', tag: 'session', confirm: 'none' },
    { id: 'move', route: 'POST /api/rotator/move', tag: 'moves', confirm: 'inline' },
    { id: 'halt', route: 'POST /api/rotator/halt', tag: 'session', confirm: 'none' },
    { id: 'settings', route: 'PUT /api/rotator/settings', tag: 'settings', confirm: 'none' },
    { id: 'sync', route: 'POST /api/rotator/sync', tag: 'settings', confirm: 'none' },
  ],
  summary: (c) => c.status?.rotator ? { text: { key: 'deepsky.mount.angle', params: { angle: c.status.rotator.sky_pa_deg.toFixed(1) } } } : { text: { key: 'deepsky.mount.no_rotator' } },
  render: (c) => (
    <>
      {c.status?.rotator && <RotatorBody status={c.status} ask />}
      <RotatorPanel status={c.status} inline />
    </>
  ),
}
