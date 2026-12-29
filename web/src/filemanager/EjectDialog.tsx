import { useState } from 'react'
import { api } from '../api'
import { ErrorLine } from '../components/ui'
import { rich, t } from '../i18n'
import { ejectBlock } from './DeviceCard'
import { bytes, kindWords, shortId } from './format'
import type { Device } from './types'

/** Eject… (design 2.9): asked once, with what is true now; the card then says EJECTED · Safe to unplug. */
export function EjectDialog({ device, recording, onClose, onDone }: { device: Device; recording: boolean; onClose: () => void; onDone: (message: string) => void }) {
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const block = recording ? t('fm.eject_busy_recording') : ejectBlock(device)
  const used = device.total && device.free != null ? 1 - device.free / device.total : 0
  const go = async () => {
    setErr(null); setBusy(true)
    try { const r = await api<{ message?: string }>('POST', '/storage/eject', { device: device.id }); onDone(r.message ?? '') }
    catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
    setBusy(false)
  }
  const title = t('fm.eject_title', { name: device.label })
  return (
    <div className="fmx-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className="fmx-sheet narrow" role="dialog" aria-modal="true" aria-label={title} data-testid="fm-eject">
        <div className="fmx-sh"><h3>{title}</h3><button type="button" className="fmx-x" aria-label={t('fm.close')} onClick={onClose}>✕</button></div>
        <div className="fmx-sb">
          <section className="fmx-card">
            <div className="fmx-h"><b>{device.label}</b></div>
            <div className="fmx-k">{kindWords(device)}{device.fstype ? ` · ${device.fstype}` : ''} · {bytes(device.total)}{shortId(device.id) ? ` · ${t('fm.id_short', { id: shortId(device.id) })}` : ''}</div>
            <span className="fmx-bar"><i style={{ width: `${used * 100}%` }} /></span>
            <div className="fmx-k">{t('fm.free_of', { free: bytes(device.free), total: bytes(device.total) })}</div>
          </section>
          <ul className="fmx-chk">
            {block ? <li className="block"><span className="fmx-mk" aria-hidden="true">◆</span><span>{block}</span></li>
              : <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{device.capture ? t('fm.eject_free_capture') : t('fm.eject_free')}</span></li>}
            {device.capture && !block ? <li className="warn"><span className="fmx-mk" aria-hidden="true">▲</span><span>{rich('fm.eject_capture_warn')}</span></li> : null}
            <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{t('fm.eject_flush')}</span></li>
            <li className="info"><span className="fmx-mk" aria-hidden="true">●</span><span>{rich('fm.eject_unplug')}</span></li>
          </ul>
          <ErrorLine error={err} />
        </div>
        <div className="fmx-sf">
          <div className="fmx-row">
            <button type="button" className="fmx-cancel" onClick={onClose}>{t('fm.cancel')}</button>
            <button type="button" className={`primary fmx-grow${block ? ' fmx-dis' : ''}`} disabled={!!block || busy} data-testid="fm-eject-go" onClick={go}>{t('fm.eject_named', { name: device.label })}</button>
          </div>
        </div>
      </div>
    </div>
  )
}
