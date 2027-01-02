import { t } from '../i18n'
import { DeviceCard } from './DeviceCard'
import type { Ejected } from './hooks'
import type { Device } from './types'

/** The first crumb of Files: every storage device as a card, and what a copy does with the folder rule (design 2.1, 2.2). */
export function Places({ devices, ejected, recording, onOpen, onUse, onEject }: {
  devices: Device[]; ejected: Ejected[]; recording: boolean
  onOpen: (d: Device) => void; onUse: (d: Device) => void; onEject: (d: Device) => void
}) {
  const gone = ejected.filter((e) => !devices.some((d) => d.id === e.id))
  const cap = devices.find((d) => d.capture)
  return (
    <div className="fmx-places" data-testid="fm-places">
      {devices.map((d) => <DeviceCard key={d.id} d={d} recording={recording} onOpen={() => onOpen(d)} onUse={() => onUse(d)} onEject={() => onEject(d)} />)}
      {gone.map((e) => <DeviceCard key={e.id} d={e.device} ejected={e} recording={recording} onOpen={() => {}} />)}
      {cap?.removable ? (
        <section className="fmx-box"><b>{t('fm.note_capture_eject_title')}</b><p>{t('fm.note_capture_eject')}</p></section>
      ) : null}
      <section className="fmx-box"><b>{t('fm.note_lands_title')}</b><p>{t('fm.note_lands_1')}</p><p>{t('fm.note_lands_2')}</p></section>
    </div>
  )
}

/** The compact cards of the desktop's left column. */
export function PlacesColumn({ devices, ejected, selectedId, recording, onOpen }: { devices: Device[]; ejected: Ejected[]; selectedId: string | null; recording: boolean; onOpen: (d: Device) => void }) {
  const gone = ejected.filter((e) => !devices.some((d) => d.id === e.id))
  return (
    <div className="fmx-col" aria-label={t('fm.places')}>
      <h3>{t('fm.places_upper')}</h3>
      {devices.map((d) => <DeviceCard key={d.id} mini d={d} selected={d.id === selectedId} recording={recording} onOpen={() => onOpen(d)} />)}
      {gone.map((e) => <DeviceCard key={e.id} mini d={e.device} ejected={e} recording={recording} onOpen={() => {}} />)}
    </div>
  )
}
