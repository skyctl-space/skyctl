import { useEffect, useRef, useState } from 'react'
import type { Status } from '../api'
import { t } from '../i18n'
import { useDeviceSetting } from '../shell/device'
import { SkyMapView, type LayerStore } from '../sky/SkyMapView'
import { useCard } from '../sky/skyCard'
import { NOTHING } from '../sky/mapLogic'
import { layerSettingKey } from '../sky/views'
import { MapSearch } from './MapSearch'
import { useTheme } from './framing'

/**
 * The picker (K6, ADR 0084, profile `pick`): the map and its search over the Night, opened from *Add target* or *Choose on the map*. A tap or a result only CHOOSES
 * (looking changes nothing); *Add to the plan* hands the chosen id to the caller and closes, *Cancel* closes. The caller adds it through the one add-target path
 * (the server resolves the id, ADR 0070); the picker never moves the mount and never writes the plan itself.
 */
export function PickMap({ status, phone, onPick, onClose, replacing }: { status: Status | null; phone: boolean; onPick: (id: string, name: string) => void; onClose: () => void; replacing?: boolean }) {
  const [selected, select] = useState<string | null>(null)
  const card = useCard(selected)
  const name = card?.s === 'ok' ? card.a.object.name : null
  const [stored, setStored] = useDeviceSetting<Record<string, boolean>>(layerSettingKey('pick'), {})
  const [layersOpen, setLayersOpen] = useState(false)
  const theme = useTheme()
  const latest = useRef(stored)
  latest.current = stored
  const layerStore: LayerStore = { get: () => latest.current, set: setStored }
  const recording = !!status && status.capture.state !== 'idle'
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => { box.current?.focus({ preventScroll: true }) }, [])
  return (
    <div className="night-pick" role="dialog" aria-modal="true" aria-label={t(replacing ? 'seq.pick.title_replace' : 'seq.pick.title')} data-testid="night-pick" ref={box} tabIndex={-1}>
      <div className="night-pick-bar">
        <strong>{t(replacing ? 'seq.pick.title_replace' : 'seq.pick.title')}</strong>
        <span className="night-pick-chosen" role="status" data-testid="night-pick-chosen">{selected ? (name ?? t('sky.loading')) : t('seq.pick.none')}</span>
        <button type="button" className="primary" data-testid="night-pick-add" disabled={!selected || !name} onClick={() => { if (selected && name) onPick(selected, name) }}>{t(replacing ? 'seq.pick.replace' : 'seq.pick.add')}</button>
        <button type="button" data-testid="night-pick-cancel" onClick={onClose}>{t('seq.pick.cancel')}</button>
      </div>
      <div className="ds-panelbox" data-rail="none">
        <div className="ds-map" data-view="pick" data-search="" data-testid="ds-map-pick">
          <SkyMapView view="pick" status={status} theme={theme} selectedId={selected} onSelect={select} covered={NOTHING} layerStore={layerStore}
            layersOpen={layersOpen} onLayersOpen={setLayersOpen} phone={phone} recording={recording} list={null} />
          <MapSearch status={status} phone={phone} select={select} picker />
        </div>
      </div>
    </div>
  )
}
