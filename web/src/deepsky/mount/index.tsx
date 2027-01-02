import { useSelection } from '../../shell/selection'
import { usePlans } from '../plan/api'
import { useState } from 'react'
import { api, type Status } from '../../api'
import { onWindows } from '../../platform'
import { MountConnect, MountHeader, PointingOffset, SendHome } from '../../components/AimTab'
import { InlineConfirm } from '../../components/InlineConfirm'
import { named } from '../../fleet/scopeName'
import { MountPosition } from '../../components/MountPosition'
import { RotatorBody } from '../../components/RotatorCard'
import { RotatorPanel } from '../../components/RotatorPanel'
import { Pad } from '../../components/SlewPad'
import { SyncPanel } from '../../components/SyncPanel'
import { Disclosure, ErrorLine, useAction } from '../../components/ui'
import { t } from '../../i18n'
import type { PanelCtx, PanelSpec } from '../../shell/types'
import { motionNow } from '../motion'
import { HandSearch } from './HandSearch'

/** Park, Unpark and Set park position (ADR 0074). Park and Set ask first; Unpark moves nothing. */
function Park({ status, recording }: { status: Status; recording: boolean }) {
  const act = useAction()
  const [ask, setAsk] = useState<'park' | 'set_park' | null>(null)
  const m = status.mount!
  const info = m.park_info
  const parked = m.park === 'parked' || m.park === 'parking'
  const moving = !!status.goto || !!m.slewing
  const busyWhy = info?.unavailable === 'alt_az' ? t('deepsky.mount.alt_az_why') : parked ? t('deepsky.mount.parked_why') : recording ? t('deepsky.mount.recording_why') : moving ? t('deepsky.mount.moving_why') : null
  const parkWhy = busyWhy ?? (info?.kind === 'box' && !info.position ? t('deepsky.mount.no_park_position_why') : null)
  const where = info?.position
    ? t('deepsky.mount.park_at', { ha: info.position.ha_hours.toFixed(2), dec: info.position.dec_deg.toFixed(1) })
    : info?.kind === 'mount' ? t('deepsky.mount.park_mounts_own') : null
  const send = (path: string, method: 'POST' | 'PUT' = 'POST') => { setAsk(null); void act.run(() => api(method, path, { confirm: true })) }
  return (
    <>
      <div className="rescue-grid">
        <button type="button" data-testid="ds-park" disabled={act.busy || !!parkWhy} aria-describedby={parkWhy ? 'ds-park-why' : undefined} onClick={() => setAsk('park')}>{t('deepsky.mount.park')}</button>
        <button type="button" data-testid="ds-unpark" disabled={act.busy || !parked} onClick={() => send('/mount/unpark')}>{t('deepsky.mount.unpark')}</button>
        <button type="button" data-testid="ds-set-park" disabled={act.busy || !!busyWhy} aria-describedby={busyWhy ? 'ds-park-why' : undefined} onClick={() => setAsk('set_park')}>{t('deepsky.mount.set_park')}</button>
      </div>
      {ask === 'park' && <InlineConfirm label={t('deepsky.mount.park')} text={t('deepsky.mount.park_ask')} action={named(t('deepsky.mount.park'))} onCancel={() => setAsk(null)} onConfirm={() => send('/mount/park')} />}
      {ask === 'set_park' && <InlineConfirm label={t('deepsky.mount.set_park')} text={t('deepsky.mount.set_park_ask')} action={t('deepsky.mount.set_park')} onCancel={() => setAsk(null)} onConfirm={() => send('/mount/park-position', 'PUT')} />}
      {parkWhy && <p id="ds-park-why" className="hint-text" data-why="">{parkWhy}</p>}
      {where && <p className="hint-text">{where}</p>}
      <ErrorLine error={act.err} />
    </>
  )
}

/** The Mount and Rotator panels: the same controls as the solar screen, against the same routes. Park is not Home (ADR 0074). */
function Mount({ c }: { c: PanelCtx }) {
  const act = useAction()
  const status = c.status
  if (!status?.mount) return <MountConnect windows={onWindows(status)} />
  const m = status.mount
  const parked = m.park === 'parked' || m.park === 'parking'
  const recording = status.capture.state !== 'idle'
  const locked = parked ? t('deepsky.mount.parked_why') : status.goto ? t('deepsky.mount.goto_why') : null
  return (
    <>
      <MountHeader status={status} parked={parked} ask />
      {parked && <p className="pf-why" role="note">{t('deepsky.mount.parked_why')}</p>}
      <MountPosition status={status} />
      <button type="button" className={motionNow(status) ? 'stop rescue' : 'rescue'} data-testid="ds-mount-stop" onClick={() => { void act.run(() => api('POST', '/mount/stop')) }}>{t('deepsky.stop_motion')}</button>
      <Disclosure title={t('deepsky.mount.pad')}>
        <Pad status={status} locked={!!locked} keys={false} />
        {locked && <p className="gate-why hint-text" role="note">{locked}</p>}
      </Disclosure>
      <Disclosure title={t('deepsky.mount.sync')}>
        {m.can_sync ? <SyncPanel status={status} disabled={parked || !!status.goto} /> : <p className="hint-text">{t('deepsky.mount.no_sync')}</p>}
      </Disclosure>
      <Disclosure title={t('deepsky.mount.hs_title')}>
        <HandSearch status={status} parked={parked} recording={recording} />
      </Disclosure>
      <PointingOffset status={status} />
      <SendHome status={status} disabled={parked || recording} reason={parked ? t('deepsky.mount.parked_why') : recording ? t('deepsky.mount.recording_why') : null} />
      <Park status={status} recording={recording} />
      <button type="button" className="quiet" onClick={() => { void act.run(() => api('POST', '/mount/disconnect')) }}>{t('deepsky.mount.disconnect')}</button>
      <ErrorLine error={act.err} />
    </>
  )
}

export const mount: Partial<PanelSpec> = {
  data: { status: ['mount.*', 'goto', 'capture.state', 'sky_targets', 'camera.*', 'optics.*', 'hand_search'] },
  actions: [
    { id: 'stop_motion', route: 'POST /api/mount/stop', tag: 'session', confirm: 'none', rescue: true },
    { id: 'connect', route: 'POST /api/mount/connect', tag: 'session', confirm: 'none' },
    { id: 'disconnect', route: 'POST /api/mount/disconnect', tag: 'session', confirm: 'none' },
    { id: 'tracking', route: 'POST /api/mount/tracking', tag: 'moves', confirm: 'inline' },
    { id: 'slew', route: 'POST /api/mount/slew', tag: 'moves', confirm: 'lease' },
    { id: 'home', route: 'POST /api/mount/home', tag: 'moves', confirm: 'inline' },
    { id: 'sync', route: 'POST /api/mount/sync', tag: 'moves', confirm: 'inline' },
    { id: 'park', route: 'POST /api/mount/park', tag: 'moves', confirm: 'inline' },
    { id: 'unpark', route: 'POST /api/mount/unpark', tag: 'moves', confirm: 'none' },
    { id: 'set_park_position', route: 'PUT /api/mount/park-position', tag: 'moves', confirm: 'inline' },
    { id: 'offset', route: 'POST /api/mount/pointing-offset', tag: 'settings', confirm: 'none' },
    { id: 'hand_search', route: 'POST /api/mount/hand-search/start', tag: 'moves', confirm: 'inline' },
    { id: 'hand_search_stop', route: 'POST /api/mount/hand-search/stop', tag: 'session', confirm: 'none', rescue: true },
  ],
  summary: (c) => {
    const m = c.status?.mount
    return { tone: !m ? 'off' : m.park === 'parked' || m.park === 'parking' ? 'warn' : m.slewing ? 'info' : m.tracking ? 'ok' : 'off', text: { key: !m ? 'deepsky.mount.none' : m.park === 'parked' ? 'deepsky.mount.is_parked' : m.park === 'parking' ? 'deepsky.mount.parking' : m.slewing ? 'deepsky.mount.slewing' : m.tracking ? 'deepsky.mount.tracking' : 'deepsky.mount.stopped' } }
  },
  render: (c) => <Mount c={c} />,
}

/** A mosaic on Frame: the rotator turns once for the whole of it (ADR 0092). */
function OneAngle() {
  const [id] = useSelection('frame')
  const p = usePlans()
  return p.doc?.form.targets.some((x) => x.object.id === id && x.framing?.mosaic) ? <p className="hint-text" data-testid="rotator-one-angle">{t('mosaic.one_angle')}</p> : null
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
  summary: (c) => c.status?.rotator ? { text: { key: 'deepsky.mount.angle', params: { angle: c.status.rotator.sky_pa_deg.toFixed(1) } } } : { text: { key: 'deepsky.mount.no_rotator' }, tone: 'off' },
  render: (c) => (
    <>
      {c.status?.rotator && <RotatorBody status={c.status} ask />}
      <RotatorPanel status={c.status} inline />
      <OneAngle />
    </>
  ),
}
