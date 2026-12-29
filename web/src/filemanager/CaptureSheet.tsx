// rustflare-legacy:file (the drive folder from before the rename stays in use, so the page names it)
import { useEffect, useState } from 'react'
import './filemanager.css'
import { api } from '../api'
import { ErrorLine } from '../components/ui'
import { rich, t } from '../i18n'
import { bytes, kindWords, shortId } from './format'
import type { Device, Plan } from './types'

/** Record to <drive> (design 2.8): which folder the drive will use, what its filesystem means, and the darks and flats library that goes along. One component, opened from a device card and from Settings > Storage. */
export function CaptureSheet({ device, devices, recording, onClose, onDone }: { device: Device; devices: Device[]; recording: boolean; onClose: () => void; onDone: (libraryCopyStarted: boolean) => void }) {
  const old = devices.find((d) => d.capture)
  const [lib, setLib] = useState<Plan | null | 'none'>(null)
  const [withLib, setWithLib] = useState(true)
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  // the numbers of the library come from a plan (it changes nothing); no library, no option
  useEffect(() => {
    if (!old || old.id === device.id) { setLib('none'); return }
    let alive = true
    api<Plan>('POST', '/transfer/plan', { op: 'copy', from: { device: old.id, paths: ['calibration'] }, to: { device: device.id }, with_stacks: false, with_calibration: false })
      .then((p) => { if (alive) setLib(p.units.length ? p : 'none') })
      .catch(() => { if (alive) setLib('none') })
    return () => { alive = false }
  }, [old?.id, device.id]) // eslint-disable-line react-hooks/exhaustive-deps

  const fs = (device.fstype ?? '').toLowerCase()
  const used = device.total && device.free != null ? 1 - device.free / device.total : 0
  const go = async () => {
    setErr(null); setBusy(true)
    try {
      const r = await api<{ library_copy?: { started?: boolean } }>('PUT', '/storage', { device: device.id, with_calibration: withLib && lib !== null && lib !== 'none' })
      onDone(!!r.library_copy?.started)
    } catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
    setBusy(false)
  }
  const title = t('fm.record_to', { name: device.label })
  const link = kindWords(device)
  return (
    <div className="fmx-scrim" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className="fmx-sheet narrow" role="dialog" aria-modal="true" aria-label={title} data-testid="fm-capture-sheet">
        <div className="fmx-sh"><h3>{title}</h3><button type="button" className="fmx-x" aria-label={t('fm.close')} onClick={onClose}>✕</button></div>
        <div className="fmx-sb">
          <section className="fmx-card">
            <div className="fmx-h"><b>{device.label}</b></div>
            <div className="fmx-k">{link}{device.fstype ? ` · ${device.fstype}` : ''} · {bytes(device.total)}{shortId(device.id) ? ` · ${t('fm.id_short', { id: shortId(device.id) })}` : ''}</div>
            <span className="fmx-bar"><i style={{ width: `${used * 100}%` }} /></span>
            <div className="fmx-k">{t('fm.free_of', { free: bytes(device.free), total: bytes(device.total) })}</div>
            <div className="fmx-f">{device.folder ? rich(device.folder === 'rustflare' ? 'fm.folder_legacy' : 'fm.folder_in', { folder: `${device.folder}/`, size: device.folder_used != null ? bytes(device.folder_used) : '' }) : rich('fm.folder_none', { folder: 'skyctl' })}</div>
          </section>
          <div className="fmx-lbl">{t('fm.from_next_upper')}</div>
          <ul className="fmx-chk">
            <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{device.folder === 'rustflare' ? rich('fm.cap_folder_legacy', { drive: device.label, folder: device.folder }) : device.folder ? rich('fm.cap_folder_have', { drive: device.label, folder: device.folder }) : rich('fm.cap_folder_new', { drive: device.label, folder: 'skyctl' })}</span></li>
            {fs === 'vfat' || fs === 'fat32' || device.max_file_bytes != null
              ? <li className="warn"><span className="fmx-mk" aria-hidden="true">▲</span><span>{rich('fm.cap_fat32', { fs: device.fstype ?? 'FAT32' })}</span></li>
              : fs.startsWith('ext') ? <>
                <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{rich('fm.cap_fs_ok', { fs: device.fstype ?? '', link })}</span></li>
                <li className="warn"><span className="fmx-mk" aria-hidden="true">▲</span><span>{rich('fm.cap_ext_laptop', { fs: device.fstype ?? '' })}</span></li></>
              : <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{rich('fm.cap_fs_ok', { fs: device.fstype ?? '', link })}</span></li>}
            <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{t('fm.cap_writable')}</span></li>
            {device.identity.uuid ? <li className="ok"><span className="fmx-mk" aria-hidden="true">✓</span><span>{rich('fm.cap_by_id', { id: shortId(device.id) })}</span></li> : null}
            {old && old.id !== device.id ? <li className="info"><span className="fmx-mk" aria-hidden="true">●</span><span>{t('fm.cap_old_stays', { old: old.label })}</span></li> : null}
          </ul>
          {lib && lib !== 'none' && old ? (
            <>
              <div className="fmx-lbl">{t('fm.cap_cal_upper')}</div>
              <label className="fmx-opt"><input type="checkbox" checked={withLib} onChange={(e) => setWithLib(e.target.checked)} /><span className="fmx-m">{t('fm.cap_cal', { drive: device.label })}<span>{t('fm.cap_cal_sub', { count: lib.units.length, size: bytes(lib.bytes), old: old.label })}{lib.skipped.length ? ` ${t('fm.cap_cal_skipped', { count: lib.skipped.length })}` : ''}</span></span></label>
            </>
          ) : null}
          <ErrorLine error={err} />
        </div>
        <div className="fmx-sf">
          <div className="fmx-row">
            <button type="button" className="fmx-cancel" onClick={onClose}>{t('fm.cancel')}</button>
            <button type="button" className={`primary fmx-grow${recording ? ' fmx-dis' : ''}`} disabled={recording || busy} aria-describedby="fm-cap-why" data-testid="fm-capture-go" onClick={go}>{title}</button>
          </div>
          <p className="fmx-note" id="fm-cap-why">{recording ? t('fm.cap_busy') : t('fm.cap_between')}</p>
        </div>
      </div>
    </div>
  )
}
