import { ReactNode, useEffect, useState } from 'react'
import { api, reportError, Status } from '../api'
import { Section, Segmented } from '../components/ui'
import { CameraTab } from '../components/CameraTab'
import { AimTab } from '../components/AimTab'
import { FocusTab } from '../components/FocusTab'
import { RegionApi, RegionDone, RegionPanel } from '../components/RegionPanel'
import { TonightList } from '../sky/SkyTonight'
import { openSky } from '../sky/route'
import { openCard } from '../pictureCard'
import type { JournalEvent } from '../journal'
import { t } from '../i18n'

/** A workspace with the picture: the app's own live view (its rail and cards: stretch, zoom, slew pad, Go to with STOP, plate solve, focus) beside a column of panels. */
export function Bench({ picture, children }: { picture: ReactNode; children: ReactNode }) {
  return (
    <div className="ds-monitor">
      <div className="ds-picture">{picture}</div>
      <div className="ds-side"><div className="ds-scroll">{children}</div></div>
    </div>
  )
}

export type Device = 'camera' | 'mount' | 'focus'

/** Equipment: the solar screen's own Camera, Aim and Focus panels, one at a time. */
export function Equipment({ status, picture, device, setDevice, region, openMore, openOptics, openCalibration }: { status: Status | null; picture: ReactNode; device: Device; setDevice: (d: Device) => void; region: RegionApi; openMore: (id: string) => void; openOptics: () => void; openCalibration: () => void }) {
  return (
    <Bench picture={picture}>
      <Segmented<Device> label={t('deepsky.device')} value={device} onChange={setDevice} options={[{ id: 'camera', label: t('app.tab_camera') }, { id: 'mount', label: t('deepsky.mount') }, { id: 'focus', label: t('app.tab_focus') }]} />
      {region.active ? <RegionPanel region={region} /> : <RegionDone region={region} />}
      {!region.active && device === 'camera' && <CameraTab status={status} region={region} next={() => setDevice('mount')} openOptics={openOptics} openCalibration={openCalibration} />}
      {!region.active && device === 'mount' && <AimTab status={status} next={() => setDevice('focus')} openMore={openMore} focus={null} />}
      {!region.active && device === 'focus' && <FocusTab status={status} />}
    </Bench>
  )
}

interface Setup { field: { width_deg: number; height_deg: number; scale_arcsec_px: number; focal_mm: number } | null }

/** Frame: plate solving (the live view's own card, with its Sync and Go to questions) and the field the optics give. */
export function Frame({ status, picture, openOptics }: { status: Status | null; picture: ReactNode; openOptics: () => void }) {
  const [setup, setSetup] = useState<Setup | null>(null)
  const optics = JSON.stringify(status?.optics ?? null)
  const binning = status?.camera?.binning
  const camera = status?.camera?.id
  useEffect(() => { api<Setup>('GET', '/sky/setup').then(setSetup).catch((e) => reportError(e, t('deepsky.ws_frame'))) }, [optics, binning, camera])
  const f = setup?.field
  return (
    <Bench picture={picture}>
      <Section title={t('deepsky.solve')}>
        <div className="btnrow"><button type="button" className="grow" data-testid="ds-solve" disabled={!status?.camera} aria-describedby={status?.camera ? undefined : 'ds-solve-why'} onClick={() => openCard('solve')}>{t('deepsky.open_solve')}</button></div>
        {!status?.camera && <p className="hint-text" id="ds-solve-why" role="note">{t('deepsky.why_no_camera')}</p>}
        {status?.solver && !status.solver.ready && <p className="hint-text" role="note">{t('deepsky.solver_not_ready')}</p>}
      </Section>
      <Section title={t('deepsky.field')}>
        {f ? <p className="ds-facts" data-testid="ds-field">{t('deepsky.field_value', { width: f.width_deg.toFixed(2), height: f.height_deg.toFixed(2), scale: f.scale_arcsec_px.toFixed(2), focal: Math.round(f.focal_mm) })}</p> : <p className="hint-text" role="note">{t('deepsky.field_unknown')}</p>}
        <div className="btnrow">
          <button type="button" className="grow" onClick={openOptics}>{t('deepsky.optics')}</button>
          <button type="button" className="grow" onClick={() => openSky()}>{t('deepsky.find_target')}</button>
        </div>
        <p className="hint-text">{t('deepsky.framing_note')}</p>
        <div className="btnrow"><button type="button" className="grow" disabled aria-describedby="ds-mosaic-why">{t('deepsky.mosaic')}</button></div>
        <p className="hint-text" id="ds-mosaic-why" role="note">{t('deepsky.mosaic_why')}</p>
      </Section>
    </Bench>
  )
}

/** Plan: tonight's objects from the box, and the sky sheet for search and the object's card. */
export function Plan({ tz }: { tz?: string }) {
  return (
    <div className="ds-page" data-testid="ds-plan">
      <div className="btnrow"><button type="button" className="grow" onClick={() => openSky()}>{t('deepsky.find_target')}</button></div>
      <TonightList tz={tz} onPick={(id) => openSky(id)} />
    </div>
  )
}

export function Review({ status, openFiles, openCalibration }: { status: Status | null; openFiles: () => void; openCalibration: () => void }) {
  const last = status?.capture.last_file
  return (
    <div className="ds-page" data-testid="ds-review">
      <Section title={t('deepsky.recordings')}>
        {last && <p className="ds-facts">{t('deepsky.last_file', { file: last })}</p>}
        <div className="btnrow">
          <button type="button" className="grow" onClick={openFiles}>{t('app.files')}</button>
          <button type="button" className="grow" disabled={!status?.camera} onClick={openCalibration}>{t('deepsky.darks_flats')}</button>
        </div>
      </Section>
      <Section title={t('deepsky.grading')}>
        <div className="btnrow"><button type="button" className="grow" disabled aria-describedby="ds-grade-why">{t('deepsky.grade')}</button></div>
        <p className="hint-text" id="ds-grade-why" role="note">{t('deepsky.grade_why')}</p>
      </Section>
    </div>
  )
}

/** Logs: the box's journal, newest first. The names of the events are the box's own words. */
export function Logs({ head }: { head: number | undefined }) {
  const [events, setEvents] = useState<JournalEvent[] | null>(null)
  // the journal keeps a ring: the last 100 of it, asked again when the status says there is something newer
  useEffect(() => {
    api<{ events: JournalEvent[] }>('GET', `/events?since=${Math.max(0, (head ?? 0) - 100)}&limit=100`).then((r) => setEvents(r.events)).catch((e) => reportError(e, t('deepsky.ws_logs')))
  }, [head])
  const at = (iso: string) => { const d = new Date(iso); return Number.isNaN(d.getTime()) ? iso : d.toLocaleTimeString() }
  return (
    <div className="ds-page" data-testid="ds-logs">
      {events && !events.length && <p className="hint-text">{t('deepsky.no_events')}</p>}
      <ul className="ds-events">
        {[...(events ?? [])].reverse().map((e) => (
          <li key={e.seq} data-severity={e.severity}><span>{at(e.t)}</span> <b>{e.event}</b>{e.detail && <small>{JSON.stringify(e.detail)}</small>}</li>
        ))}
      </ul>
    </div>
  )
}
