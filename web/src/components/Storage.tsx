import { useEffect, useRef, useState } from 'react'
import { api, Status, StorageInfo, reportError } from '../api'
import { ErrorLine, Field, Switch, useAction } from './ui'
import { t as tx, rich } from '../i18n'
import { onWindows, onDesktop, onMac } from '../platform'

export const gb = (b: number | null) => (b == null ? '?' : b >= 1e12 ? tx('storage.b_tb', { b: (b / 1e12).toFixed(2) }) : tx('storage.b_gb', { b: (b / 1e9).toFixed(b >= 1e10 ? 0 : 1) }))

export interface StorageData { current: StorageInfo; candidates: StorageInfo[]; /** the server's answer is older than a moment (the drive is busy writing) */ stale?: boolean; age_s?: number }

/** Current storage location and candidate drives, refreshed every few seconds while mounted. */
export function useStorage() {
  const [data, setData] = useState<StorageData | null>(null)
  // how old what is shown is, in seconds: the server's own age when it answers from its last reading, the time since the last answer when it does not
  const [behind, setBehind] = useState(0)
  const lastOk = useRef(0)
  const failures = useRef(0)
  const serverAge = useRef(0)
  const load = () => api<StorageData>('GET', '/storage').then((d) => {
    lastOk.current = Date.now()
    failures.current = 0
    serverAge.current = d.stale ? (d.age_s ?? 0) : 0
    setData(d)
    setBehind(Math.round(serverAge.current))
  }).catch((e) => {
    // while a recording saturates the drive the answer can be late: what was read last stays on the screen with its age, and only a
    // box that stays silent for a while (or never answered) is an error
    failures.current += 1
    if (lastOk.current) setBehind(Math.round(serverAge.current + (Date.now() - lastOk.current) / 1000))
    if (!lastOk.current || failures.current >= 5) reportError(e, tx('storage.reading_the_storage_state'))
  })
  useEffect(() => {
    load()
    const t = window.setInterval(load, 4000)
    return () => window.clearInterval(t)
  }, [])
  return { data, load, behind }
}

function recordingMinutes(cur: StorageInfo, status: Status | null) {
  const cam = status?.camera
  const bytesPerSec = cam && cam.fps > 0 ? cam.width * cam.height * (cam.bits / 8) * cam.fps : 0
  return {
    bytesPerSec,
    // the internal disk keeps a reserve for the system: only what is above it can be recorded
    minutes: cur.free != null && bytesPerSec > 0 ? Math.max(0, cur.free - (cur.reserve_bytes ?? 0)) / bytesPerSec / 60 : null,
    limit: cur.max_file_bytes != null && bytesPerSec > 0 ? cur.max_file_bytes / bytesPerSec / 60 : null,
  }
}

/**
 * What is left in frames of the camera's current exposure (the deep-sky screen's way: a night is many long frames, not video at the live view's rate).
 * A frame is the sensor's full size as raw data; null with no camera or no exposure, so no line is better than a wrong one.
 */
export function framesLeft(cur: StorageInfo, status: Status | null) {
  const cam = status?.camera
  const us = cam?.controls.find((c) => c.id === 'exposure_us')?.value
  if (!cam || cur.free == null || !us || us <= 0 || !(cam.width * cam.height > 0)) return null
  const frames = Math.floor(Math.max(0, cur.free - (cur.reserve_bytes ?? 0)) / (cam.width * cam.height * (cam.bits / 8)))
  const seconds = frames * us / 1e6
  const exposure = us >= 1e6 ? tx('storage.seconds_short', { value: +(us / 1e6).toFixed(1) }) : tx('storage.ms_short', { value: +(us / 1e3).toFixed(1) })
  const duration = seconds >= 7200 ? tx('storage.hours_short', { hours: (seconds / 3600).toFixed(1) }) : tx('storage.minutes_min', { minutes: Math.round(seconds / 60) })
  return { frames, exposure, duration }
}

/** The Pi's own SD card: fine for a short burst at full speed, slow for a long recording; always keeps a reserve free. */
function InternalNote({ cur }: { cur: StorageInfo }) {
  if (!cur.internal) return null
  return (
    <details className="hint-text" role="note">
      <summary>{cur.sd_card ? tx('storage.sd_card_short_bursts_only') : tx('storage.internal_storage_a_reserve_stays_free')}</summary>
      {cur.sd_card ? tx('storage.it_writes_at_roughly_30', { reserve_bytes: gb(cur.reserve_bytes ?? 0) }) : tx('storage.internal_storage_shares_the_disk', { reserve_bytes: gb(cur.reserve_bytes ?? 0) })}</details>
  )
}

function Fat32Warning({ cur, limit }: { cur: StorageInfo; limit: number | null }) {
  if (cur.max_file_bytes == null) return null
  return (
    <div className="warn" role="alert">
      {tx('storage.fat32_files_split_at_4')}{limit != null ? tx('storage.limit_min_at_this_rate', { limit: limit.toFixed(1) }) : ''}{tx('storage.exfat_or_ext4_avoids_it')}</div>
  )
}

/** One read-only line on the Record tab: where it is saving, how much room is left, and any warning. */
export function StorageLine({ status, onChange }: { status: Status | null; onChange: () => void }) {
  const { data } = useStorage()
  if (!data) return null
  const cur = data.current
  const { minutes } = recordingMinutes(cur, status)
  const cam = status?.camera
  return (
    <div className="store-line">
      <div className="store-main">
        <span>{rich('storage.saving_to_label', { label: cur.label })}{' '}
          {cur.available
            ? <span className="muted">{cur.link_mbps != null ? <b className="tag">{cur.link_mbps >= 5000 ? tx('storage.usb_3') : cur.link_mbps > 0 ? tx('storage.usb_2') : ''}</b> : null}{' '}{tx('storage.free_free', { free: gb(cur.free) })}{minutes != null ? ` · ≈ ${minutes >= 120 ? `${(minutes / 60).toFixed(1)} h` : tx('storage.minutes_min', { minutes: minutes.toFixed(0) })} at ${cam!.fps.toFixed(0)} fps` : ''}</span>
            : <span className="bad-text">{tx('storage.not_available_problem', { problem: cur.problem })}</span>}
        </span>
        <button type="button" className="quiet small" onClick={onChange}>{tx('storage.change')}</button>
      </div>
    </div>
  )
}

/** Where captures are written: pick a USB drive, see free space and recording time left. */
export function StorageSettings({ status, deepSky }: { status: Status | null; /** the deep-sky screen counts frames of the current exposure, not minutes of video at the live view's rate */ deepSky?: boolean }) {
  const { data, load, behind } = useStorage()
  const [sel, setSel] = useState('')
  const [folder, setFolder] = useState('')
  const { err, run } = useAction()
  const [ejected, setEjected] = useState<string | null>(null)
  const busy = status?.capture.state !== 'idle' && status?.capture.state !== undefined
  if (!data) return <div className="muted">{tx('storage.loading')}</div>
  const cur = data.current
  const cam = status?.camera
  const { minutes: videoMinutes, limit } = recordingMinutes(cur, status)
  const minutes = deepSky ? null : videoMinutes
  const left = deepSky ? framesLeft(cur, status) : null
  const used = cur.total && cur.free != null ? 1 - cur.free / cur.total : 0
  const canEject = !!cur.mount_point && !cur.fixed && cur.available && data.candidates.some((c) => c.mount_point === cur.mount_point)
  const others = data.candidates.filter((c) => c.path !== cur.path)
  // the computer's own folder the app already uses (the first candidate the server lists): offered by name, not only inside the drive list
  const own = data.candidates.find((c) => c.internal)
  return (
    <div>
      <div className="store-main">
        <span><b>{cur.label}</b>{cur.available ? <span className="muted">{' '}{tx('storage.free_free_2', { free: gb(cur.free) })}</span> : null}{cur.link_mbps != null ? <b className="tag">{cur.link_mbps >= 5000 ? tx('storage.usb_3') : tx('storage.usb_2')}</b> : null}</span>
        {canEject && <button type="button" className="small" disabled={busy} aria-describedby="eject-what" onClick={() => run(async () => { const r = await api<{ message: string }>('POST', '/storage/eject', { mount_point: cur.mount_point }); setEjected(r.message); await load() })}>{tx('storage.eject_drive')}</button>}
      </div>
      {canEject && <div className="hint-text" id="eject-what">{busy ? tx('storage.eject_is_off_while_a') : tx('storage.eject_flushes_and_unmounts_the')}</div>}
      {onDesktop(status) && cur.fixed && cur.available && <>
        <button type="button" className="small" disabled aria-describedby="eject-fixed">{tx('storage.eject_drive')}</button>
        <div className="hint-text gate-why" id="eject-fixed">{tx(onMac(status) ? 'macos.eject_fixed' : 'windows.eject_fixed')}</div>
      </>}
      {ejected && !cur.available && <div className="hint-text" role="status">{rich('storage.safe_to_unplug_ejected_storage', { ejected: ejected.replace(/^Safe to remove the drive\.|^Unmounted: safe to remove the drive\./, '').trim() })}</div>}
      {cur.available ? (
        <>
          <progress max={1} value={used} aria-label={tx('storage.used')} />
          {cur.folder_used != null && <div className="hint-text">{tx('storage.this_folder_holds_folder_used', { folder_used: gb(cur.folder_used) })}</div>}
          {behind >= 10 && <div className="hint-text" data-testid="storage-age" role="status">{tx('storage.updated_ago', { seconds: behind })}</div>}
          <div className="hint-text">{tx('storage.free_free_of_total', { free: gb(cur.free), total: gb(cur.total) })}{cur.fstype ? ` · ${cur.fstype}` : ''}{minutes != null ? ` · ≈ ${minutes >= 120 ? `${(minutes / 60).toFixed(1)} h` : tx('storage.minutes_min', { minutes: minutes.toFixed(0) })} of recording at ${cam!.fps.toFixed(0)} fps` : ''}</div>
          {left && <div className="hint-text" data-testid="storage-frames-left">{tx('storage.frames_left', { count: left.frames, exposure: left.exposure, duration: left.duration })}</div>}
        </>
      ) : (
        !ejected && <div className="err">{tx('storage.not_available_problem_2', { problem: cur.problem })}</div>
      )}
      <Fat32Warning cur={cur} limit={limit} />
      <InternalNote cur={cur} />
      {cur.internal && (
        <Field label={tx('storage.keep_this_much_free_gb')} hint={cur.sd_card ? tx('storage.what_a_recording_to_the') : tx('storage.what_a_recording_to_the_disk')}>
          {(id) => <input id={id} type="number" inputMode="numeric" min={2} max={100} step={1} defaultValue={Math.round((cur.reserve_bytes ?? 8e9) / 1e9)} key={cur.reserve_bytes} onBlur={(e) => { const n = parseFloat(e.target.value); if (n >= 2 && n <= 100 && Math.abs(n * 1e9 - (cur.reserve_bytes ?? 0)) > 1e6) run(async () => { await api('PUT', '/storage/reserve', { gb: n }); await load() }) }} />}
        </Field>
      )}
      <div className="field">
        <label htmlFor="store-sel">{tx('storage.save_to')}</label>
        <select id="store-sel" value={sel} onChange={(e) => setSel(e.target.value)}>
          <option value="">{others.length ? tx('storage.choose_a_drive') : tx('storage.no_other_drives_found')}</option>
          {others.map((c) => (
            <option key={c.path} value={c.path} disabled={!c.available}>
              {tx('storage.label_fstype_free_free', { label: c.label, fstype: c.fstype ?? '?', free: gb(c.free) })}{c.internal ? tx('storage.reserve_bytes_kept', { reserve_bytes: gb(c.reserve_bytes ?? 0) }) : ''}{c.problem ? ` · ${c.problem}` : ''}
            </option>
          ))}
        </select>
      </div>
      <button type="button" className="wide" disabled={!sel || busy} aria-describedby={!sel || busy ? 'why-use-drive' : undefined} onClick={() => run(async () => { await api('PUT', '/storage', { path: sel }); setSel(''); await load() })}>{tx('storage.use_this_drive')}</button>
      {(!sel || busy) && <div className="hint-text gate-why" id="why-use-drive" role="note">{busy ? tx('storage.can_t_change_storage_while') : tx('storage.choose_a_drive_in_the')}</div>}
      {own && own.path !== cur.path && (
        <>
          <button type="button" className="wide" data-testid="use-internal" disabled={busy || !own.available} aria-describedby="use-internal-what" onClick={() => run(async () => { await api('PUT', '/storage', { path: own.path }); setSel(''); await load() })}>{own.sd_card ? tx('storage.use_the_sd_card') : tx('storage.use_internal_storage')}</button>
          <div className={busy || !own.available ? 'hint-text gate-why' : 'hint-text'} id="use-internal-what" role="note">
            {busy ? tx('storage.can_t_change_storage_while') : !own.available ? own.problem : tx('storage.internal_free_and_kept', { free: gb(own.free), reserve: gb(own.reserve_bytes ?? 0), folder: own.path })}
          </div>
        </>
      )}
      <Field label={tx('storage.or_a_folder_on_this')} hint={tx(onDesktop(status) ? (onMac(status) ? 'macos.storage_folder' : 'windows.storage_folder') : 'storage.folder_the_service_may_write')}>
        {(id) => <input id={id} type="text" inputMode="url" autoCapitalize="off" autoCorrect="off" spellCheck={false} placeholder={own?.path ?? ''} value={folder} onChange={(e) => setFolder(e.target.value)} />}
      </Field>
      <button type="button" className="wide" disabled={!(onWindows(status) ? /^([a-z]:[\\/]|\\\\)/i : /^\//).test(folder.trim()) || busy} onClick={() => run(async () => { await api('PUT', '/storage', { path: folder.trim() }); setFolder(''); await load() })}>{tx('storage.use_this_folder')}</button>
      <Switch label={tx('storage.write_recordings_directly_to_the')} checked={!!status?.capture.direct_io?.wanted} disabled={busy || onDesktop(status)} describedBy={onDesktop(status) ? 'why-direct-io' : undefined} onChange={(v) => run(async () => { await api('PUT', '/capture/direct-io', { enabled: v }) })}
        hint={tx('storage.try_it_if_recordings_drop')} />
      {onDesktop(status) && <div className="hint-text gate-why" id="why-direct-io" role="note">{tx(onMac(status) ? 'macos.direct_io' : 'windows.direct_io')}</div>}
      {status?.capture.direct_io?.problem && <div className="warn-text" role="status">{tx('storage.not_used_for_the_last', { problem: status.capture.direct_io.problem })}</div>}
      <div className="hint-text">{rich('storage.captures_go_in_a_skyctl')}</div>
      <ErrorLine error={err} />
    </div>
  )
}
