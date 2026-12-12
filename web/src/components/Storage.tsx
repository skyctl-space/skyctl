import { useEffect, useState } from 'react'
import { api, Status, StorageInfo, reportError } from '../api'
import { ErrorLine, Field, Switch, useAction } from './ui'

export const gb = (b: number | null) => (b == null ? '?' : b >= 1e12 ? `${(b / 1e12).toFixed(2)} TB` : `${(b / 1e9).toFixed(b >= 1e10 ? 0 : 1)} GB`)

export interface StorageData { current: StorageInfo; candidates: StorageInfo[] }

/** Current storage location and candidate drives, refreshed every few seconds while mounted. */
export function useStorage() {
  const [data, setData] = useState<StorageData | null>(null)
  const load = () => api<StorageData>('GET', '/storage').then(setData).catch((e) => reportError(e, 'Reading the storage state'))
  useEffect(() => {
    load()
    const t = window.setInterval(load, 4000)
    return () => window.clearInterval(t)
  }, [])
  return { data, load }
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

/** The Pi's own SD card: fine for a short burst at full speed, slow for a long recording; always keeps a reserve free. */
function InternalNote({ cur }: { cur: StorageInfo }) {
  if (!cur.internal) return null
  return (
    <details className="hint-text" role="note">
      <summary>SD card: short bursts only. More</summary>
      It writes at roughly 30 to 90 MB/s, so a full-rate recording fills the RAM buffer in seconds and then drops frames (or slows the camera, if you chose to wait for the disk). It suits a short, fast event up to the buffer size, and the stack-only and best-frames modes. {gb(cur.reserve_bytes ?? 0)} always stay free for the system: a recording stops before it would use them.
    </details>
  )
}

function Fat32Warning({ cur, limit }: { cur: StorageInfo; limit: number | null }) {
  if (cur.max_file_bytes == null) return null
  return (
    <div className="warn" role="alert">
      FAT32: files split at 4 GB{limit != null ? ` (≈ ${limit.toFixed(1)} min at this rate)` : ''}. exFAT or ext4 avoids it.
    </div>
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
        <span><b>Saving to {cur.label}</b>{' '}
          {cur.available
            ? <span className="muted">{cur.link_mbps != null ? <b className="tag">{cur.link_mbps >= 5000 ? 'USB 3' : cur.link_mbps > 0 ? 'USB 2' : ''}</b> : null} {gb(cur.free)} free{minutes != null ? ` · ≈ ${minutes >= 120 ? `${(minutes / 60).toFixed(1)} h` : `${minutes.toFixed(0)} min`} at ${cam!.fps.toFixed(0)} fps` : ''}</span>
            : <span className="bad-text">not available: {cur.problem}</span>}
        </span>
        <button type="button" className="quiet small" onClick={onChange}>Change</button>
      </div>
    </div>
  )
}

/** Where captures are written: pick a USB drive, see free space and recording time left. */
export function StorageSettings({ status }: { status: Status | null }) {
  const { data, load } = useStorage()
  const [sel, setSel] = useState('')
  const [folder, setFolder] = useState('')
  const { err, run } = useAction()
  const [ejected, setEjected] = useState<string | null>(null)
  const busy = status?.capture.state !== 'idle' && status?.capture.state !== undefined
  if (!data) return <div className="muted">Loading…</div>
  const cur = data.current
  const cam = status?.camera
  const { minutes, limit } = recordingMinutes(cur, status)
  const used = cur.total && cur.free != null ? 1 - cur.free / cur.total : 0
  const canEject = !!cur.mount_point && !cur.fixed && cur.available && data.candidates.some((c) => c.mount_point === cur.mount_point)
  const others = data.candidates.filter((c) => c.path !== cur.path)
  return (
    <div>
      <div className="store-main">
        <span><b>{cur.label}</b>{cur.available ? <span className="muted"> · {gb(cur.free)} free</span> : null}{cur.link_mbps != null ? <b className="tag">{cur.link_mbps >= 5000 ? 'USB 3' : 'USB 2'}</b> : null}</span>
        {canEject && <button type="button" className="small" disabled={busy} aria-describedby="eject-what" onClick={() => run(async () => { const r = await api<{ message: string }>('POST', '/storage/eject', { mount_point: cur.mount_point }); setEjected(r.message); await load() })}>Eject drive</button>}
      </div>
      {canEject && <div className="hint-text" id="eject-what">{busy ? 'Eject is off while a recording or stacking runs.' : 'Eject flushes and unmounts the drive so you can unplug it.'}</div>}
      {ejected && !cur.available && <div className="hint-text" role="status"><b>Safe to unplug.</b> {ejected.replace(/^Safe to remove the drive\.|^Unmounted: safe to remove the drive\./, '').trim()} Storage stays on this drive: plug it in again, or choose another below.</div>}
      {cur.available ? (
        <>
          <progress max={1} value={used} aria-label="Used" />
          {cur.folder_used != null && <div className="hint-text">This folder holds {gb(cur.folder_used)}.</div>}
          <div className="hint-text">{gb(cur.free)} free of {gb(cur.total)}{cur.fstype ? ` · ${cur.fstype}` : ''}{minutes != null ? ` · ≈ ${minutes >= 120 ? `${(minutes / 60).toFixed(1)} h` : `${minutes.toFixed(0)} min`} of recording at ${cam!.fps.toFixed(0)} fps` : ''}</div>
        </>
      ) : (
        !ejected && <div className="err">Not available: {cur.problem}</div>
      )}
      <Fat32Warning cur={cur} limit={limit} />
      <InternalNote cur={cur} />
      {cur.internal && (
        <Field label="Keep this much free (GB)" hint="What a recording to the SD card may never use: the system, the logs and the settings live there too.">
          {(id) => <input id={id} type="number" inputMode="numeric" min={2} max={100} step={1} defaultValue={Math.round((cur.reserve_bytes ?? 8e9) / 1e9)} key={cur.reserve_bytes} onBlur={(e) => { const n = parseFloat(e.target.value); if (n >= 2 && n <= 100 && Math.abs(n * 1e9 - (cur.reserve_bytes ?? 0)) > 1e6) run(async () => { await api('PUT', '/storage/reserve', { gb: n }); await load() }) }} />}
        </Field>
      )}
      <div className="field">
        <label htmlFor="store-sel">Save to</label>
        <select id="store-sel" value={sel} onChange={(e) => setSel(e.target.value)}>
          <option value="">{others.length ? 'choose a drive…' : 'no other drives found'}</option>
          {others.map((c) => (
            <option key={c.path} value={c.path} disabled={!c.available}>
              {c.label} · {c.fstype ?? '?'} · {gb(c.free)} free{c.internal ? ` (${gb(c.reserve_bytes ?? 0)} kept)` : ''}{c.problem ? ` · ${c.problem}` : ''}
            </option>
          ))}
        </select>
      </div>
      <button type="button" className="wide" disabled={!sel || busy} aria-describedby={!sel || busy ? 'why-use-drive' : undefined} onClick={() => run(async () => { await api('PUT', '/storage', { path: sel }); setSel(''); await load() })}>Use this drive</button>
      {(!sel || busy) && <div className="hint-text gate-why" id="why-use-drive" role="note">{busy ? "Can't change storage while capturing or writing." : 'Choose a drive in the list first.'}</div>}
      <Field label="Or a folder on this computer" hint="For example /home/rustflare on a big second partition. The service must be allowed to write there; it is created if missing.">
        {(id) => <input id={id} type="text" inputMode="url" autoCapitalize="off" autoCorrect="off" spellCheck={false} placeholder="/home/rustflare" value={folder} onChange={(e) => setFolder(e.target.value)} />}
      </Field>
      <button type="button" className="wide" disabled={!folder.trim().startsWith('/') || busy} onClick={() => run(async () => { await api('PUT', '/storage', { path: folder.trim() }); setFolder(''); await load() })}>Use this folder</button>
      <Switch label="Write recordings directly to the drive" checked={!!status?.capture.direct_io?.wanted} disabled={busy} onChange={(v) => run(async () => { await api('PUT', '/capture/direct-io', { enabled: v }) })}
        hint="Try it if recordings drop frames on a slow stick. Next recording on." />
      {status?.capture.direct_io?.problem && <div className="warn-text" role="status">Not used for the last recording: {status.capture.direct_io.problem}</div>}
      <div className="hint-text">Captures go in a <code>rustflare</code> folder on the drive.</div>
      <ErrorLine error={err} />
    </div>
  )
}
