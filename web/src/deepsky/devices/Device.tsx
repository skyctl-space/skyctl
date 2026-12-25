import { useEffect, useState, type ReactNode } from 'react'
import { api, Status } from '../../api'
import { onWindows } from '../../platform'
import { MountConnect } from '../../components/AimTab'
import { ErrorLine, ToneIcon, useAction, useAgainWhileEmpty } from '../../components/ui'
import { t } from '../../i18n'

/** One kind of equipment: where it is listed, connected and disconnected, and what is connected now. Nothing here moves anything. */
export interface Kind {
  id: 'camera' | 'mount' | 'focuser' | 'filter_wheel' | 'rotator' | 'flat_cover'
  list?: string
  open?: string
  close: string
  name: (s: Status) => string | null
}

export const KINDS: Record<Kind['id'], Kind> = {
  camera: { id: 'camera', list: '/cameras', open: '/camera/open', close: '/camera/close', name: (s) => s.camera?.name ?? null },
  mount: { id: 'mount', close: '/mount/disconnect', name: (s) => s.mount?.info.replace(/ on \/dev\/\S+/, '') ?? null },
  focuser: { id: 'focuser', list: '/focusers', open: '/focuser/open', close: '/focuser/close', name: (s) => s.focuser?.name ?? null },
  filter_wheel: { id: 'filter_wheel', list: '/filter-wheels', open: '/filter-wheel/open', close: '/filter-wheel/close', name: (s) => s.filter_wheel?.name ?? null },
  rotator: { id: 'rotator', list: '/rotators', open: '/rotator/open', close: '/rotator/close', name: (s) => s.rotator?.label ?? s.rotator?.name ?? null },
  flat_cover: { id: 'flat_cover', list: '/flat-covers', open: '/flat-cover/connect', close: '/flat-cover/disconnect', name: (s) => s.flat_cover?.name ?? null },
}

interface Found { driver: string; id: string; name: string }

/** Whether the box runs on the simulators: something simulated is connected, or nothing real is (a development box). */
export function runsSimulators(s: Status | null, list: Found[]): boolean {
  const connected = [s?.camera?.name, s?.guide_camera?.name, s?.mount?.info, s?.focuser?.name, s?.filter_wheel?.name, s?.rotator?.name, s?.flat_cover?.name].filter((x): x is string => !!x)
  const simulated = connected.some((x) => /^simulated\b/i.test(x))
  return simulated || (connected.length === 0 && !list.some((d) => d.driver !== 'simulator'))
}

/** The camera and the mount are not let go while they are working. */
const busy = (k: Kind, s: Status) => (k.id === 'camera' || k.id === 'mount') && (s.capture.state !== 'idle' || s.guiding.state !== 'off')

function Connect({ kind, status }: { kind: Kind; status: Status }) {
  const { err, busy: going, run } = useAction()
  const [list, setList] = useState<Found[] | null>(null)
  const rescan = () => run(async () => setList(await api<Found[]>('GET', kind.list!)))
  useEffect(() => { void rescan() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  useAgainWhileEmpty(list?.length === 0, () => { void api<Found[]>('GET', kind.list!).then(setList).catch(() => {}) })
  // a box with real gear does not offer the simulators (they are for development and tests)
  const shown = list && (kind.id !== 'camera' || runsSimulators(status, list) ? list : list.filter((d) => d.driver !== 'simulator'))
  return (
    <>
      {shown?.length === 0 && <p className="hint-text">{t('deepsky.devices.none_found')}</p>}
      {shown?.map((d) => (
        <button key={`${d.driver}|${d.id}`} type="button" disabled={going} onClick={() => run(() => api('POST', kind.open!, { driver: d.driver, id: d.id }))}>{t('deepsky.devices.connect_name', { name: shown.some((x) => x !== d && x.name === d.name) ? `${d.name} [${d.driver}]` : d.name })}</button>
      ))}
      <button type="button" className="quiet" onClick={rescan}>{t('deepsky.devices.rescan')}</button>
      <ErrorLine error={err} />
    </>
  )
}

/** A row of the Devices list: the state in words and a shape, and (not on a phone) connect or disconnect. */
export function Device({ kind, status, readOnly, bare, noState, children }: { kind: Kind; status: Status; readOnly?: boolean; bare?: boolean; /** the Inspector already says what is connected */ noState?: boolean; children?: ReactNode }) {
  const { err, run } = useAction()
  const name = kind.name(status)
  const why = name && busy(kind, status) ? t('deepsky.devices.in_use') : null
  const label = t(`deepsky.devices.${kind.id}`)
  return (
    <section className="ds-device" aria-label={label} data-device={kind.id}>
      {!bare && <h3>{label}</h3>}
      {!noState && <p className="ds-device-state"><ToneIcon tone={name ? 'ok' : 'off'} size={12} /> {name ?? t('deepsky.devices.not_connected')}</p>}
      {!readOnly && (name ? (
        <>
          <button type="button" className="quiet" disabled={!!why} aria-describedby={why ? `ds-why-${kind.id}` : undefined} onClick={() => { void run(() => api('POST', kind.close)) }}>{t('deepsky.devices.disconnect')}</button>
          {why && <p id={`ds-why-${kind.id}`} className="gate-why hint-text" role="note">{why}</p>}
        </>
      ) : kind.id === 'mount' ? <MountConnect windows={onWindows(status)} /> : <Connect kind={kind} status={status} />)}
      <ErrorLine error={err} />
      {children}
    </section>
  )
}
