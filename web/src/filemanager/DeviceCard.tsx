// rustflare-legacy:file (the drive folder from before the rename stays in use, so the page names it)
import { rich, t } from '../i18n'
import { bytes, clock, kindWords, shortId } from './format'
import type { Device } from './types'
import type { Ejected } from './hooks'

const Icon = ({ d }: { d: Device }) => {
  const stick = d.kind === 'sd_card' || (d.kind === 'usb' && (d.fstype ?? '').toLowerCase() === 'vfat')
  return (
    <svg className="fmx-ico" viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      {d.kind === 'internal' ? <><rect x="6" y="6" width="12" height="12" rx="2" /><path d="M9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3" /></>
        : stick ? <><rect x="8" y="9" width="8" height="12" rx="2" /><path d="M10 9V4h4v5" /></>
        : <><rect x="3" y="7" width="18" height="10" rx="2.5" /><path d="M7 12h.01M10 12h5" /></>}
    </svg>
  )
}

/** The reason a device cannot be ejected now, or null. */
export function ejectBlock(d: Device): string | null {
  const by = d.in_use_by[0]
  return by ? t(`fm.eject_busy_${by}`) : null
}

/** The line about the SkyCtl folder of a device (the folder rule: the folder a drive has is kept as it is). */
function FolderLine({ d }: { d: Device }) {
  if (d.read_only) return <>{t('fm.folder_read_only')}</>
  if (d.problem) return <>{d.problem}</>
  if (d.folder == null) return <>{rich('fm.folder_none', { folder: 'skyctl' })}</>
  const used = d.folder_used != null ? bytes(d.folder_used) : t('filemanager.not_counted')
  if (d.folder === 'rustflare') return <>{rich('fm.folder_legacy', { folder: `${d.folder}/`, size: used })}</>
  return <>{rich(d.reserve_bytes > 0 ? 'fm.folder_in_reserve' : 'fm.folder_in', { folder: `${d.folder}/`, size: used, reserve: bytes(d.reserve_bytes) })}</>
}

interface Props {
  d: Device
  /** the narrow card of the desktop's left column: name, bar and free space only */
  mini?: boolean
  selected?: boolean
  recording: boolean
  ejected?: Ejected
  onOpen: () => void
  onUse?: () => void
  onEject?: () => void
}

/** One storage device (design 2.2): what it is, how full, its SkyCtl folder, badges and the three buttons. */
export function DeviceCard({ d, mini, selected, recording, ejected, onOpen, onUse, onEject }: Props) {
  const used = d.total && d.free != null ? Math.max(0, Math.min(1, 1 - d.free / d.total)) : 0
  const copying = d.in_use_by.includes('transfer')
  const badges = (
    <span className="fmx-badges">
      {ejected ? <span className="fmx-badge ok">{t(mini ? 'fm.badge_ejected' : 'fm.badge_safe')}</span> : null}
      {d.capture ? <span className="fmx-badge run">{t('fm.badge_capture')}</span> : null}
      {copying ? <span className="fmx-badge run">{t('fm.badge_copying')}</span> : null}
      {d.max_file_bytes != null ? <span className="fmx-badge warn">{t('fm.badge_4gb')}</span> : null}
      {d.read_only ? <span className="fmx-badge bad">{t('fm.badge_read_only')}</span> : null}
    </span>
  )
  const cls = `fmx-card${mini ? ' mini' : ''}${d.capture ? ' cap' : ''}${selected ? ' sel' : ''}${ejected ? ' gone' : ''}`
  if (mini) {
    return (
      <button type="button" className={cls} aria-pressed={selected} aria-label={t('fm.open_place', { name: d.label })} onClick={onOpen} data-testid="fm-device-mini">
        <span className="fmx-h"><Icon d={d} /><b>{d.label}</b>{badges}</span>
        <span className="fmx-bar"><i style={{ width: `${used * 100}%` }} /></span>
        <span className="fmx-f">{t('fm.free_of', { free: bytes(d.free), total: bytes(d.total) })}</span>
      </button>
    )
  }
  const useBlock = recording ? t('fm.use_busy_recording') : null
  const ejBlock = d.removable ? (recording ? t('fm.eject_busy_recording') : ejectBlock(d)) : null
  return (
    <section className={cls} aria-label={d.label} data-testid="fm-device" data-device={d.id}>
      <div className="fmx-h"><Icon d={d} /><b>{d.label}</b>{badges}</div>
      {ejected ? (
        <>
          <div className="fmx-k">{t('fm.ejected_at', { time: clock(ejected.at), id: shortId(d.id) })}</div>
          <div className="fmx-f">{t('fm.ejected_plug_again')}</div>
        </>
      ) : (
        <>
          <div className="fmx-k">{kindWords(d)}{d.fstype ? ` · ${d.fstype}` : ''} · {bytes(d.total)}{shortId(d.id) ? ` · ${t('fm.id_short', { id: shortId(d.id) })}` : ''}</div>
          <span className="fmx-bar"><i style={{ width: `${used * 100}%` }} /></span>
          <div className="fmx-k">{t('fm.free_of', { free: bytes(d.free), total: bytes(d.total) })}</div>
          <div className="fmx-f"><FolderLine d={d} /></div>
          <div className="fmx-row">
            <button type="button" onClick={onOpen}>{t('fm.open')}</button>
            {!d.capture && !d.read_only && onUse ? <button type="button" disabled={!!useBlock} className={useBlock ? 'fmx-dis' : ''} aria-describedby={useBlock ? `why-use-${cssId(d.id)}` : undefined} onClick={onUse}>{t('fm.use_for_captures')}</button> : null}
            <span className="fmx-grow" />
            {d.removable ? <button type="button" disabled={!!ejBlock} className={ejBlock ? 'fmx-dis' : ''} aria-describedby={ejBlock ? `why-eject-${cssId(d.id)}` : undefined} onClick={onEject}>{t('fm.eject')}</button> : <span className="fmx-f">{t('fm.nothing_to_eject')}</span>}
          </div>
          {useBlock && !d.capture && !d.read_only ? <div className="fmx-why" id={`why-use-${cssId(d.id)}`}>{useBlock}</div> : null}
          {ejBlock ? <div className="fmx-why" id={`why-eject-${cssId(d.id)}`}>{ejBlock}</div> : null}
        </>
      )}
    </section>
  )
}

const cssId = (id: string) => id.replace(/[^A-Za-z0-9]/g, '_')
