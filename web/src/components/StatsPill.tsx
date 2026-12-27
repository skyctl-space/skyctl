import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { useStatsPref } from '../statsPref'
import { ToneIcon } from './ui'
import { rich, t } from '../i18n'

/** The disk is behind for this long before the pill says so: a single slow write is not news. */
const BEHIND_MS = 2000
/** The share of the RAM buffer that is queued before the drive is said to be in trouble (as the status bar's buffer message). */
const BUFFER_HIGH = 0.85

/** Frames a second the writer is getting onto the drive, and whether it is falling behind the camera. Null while nothing is being written. */
function diskRate(status: Status): { fps: number | null; mbs: number | null; behind: boolean } {
  const c = status.capture
  const cam = status.camera
  const writing = (['sequence', 'bursts'].includes(c.state) && c.next_in_s == null) || c.state === 'flushing'
  const frameBytes = cam ? cam.width * cam.height * (cam.bits / 8) : 0
  if (!cam || !writing || !frameBytes || !(c.disk_mb_s > 0)) return { fps: null, mbs: null, behind: false }
  const fps = (c.disk_mb_s * 1e6) / frameBytes
  const cap = c.buffer_capacity
  // The rule (the status bar's `buffer.high` message uses the same 85 %):
  // - a continuous recording ("sequence") has no gap for the drive to catch up in, so a drive slower than the camera with frames piling up is a real threat;
  // - a burst or lane recording ("bursts") fills the RAM buffer during a burst and the drive empties it in the gap between bursts, so a drive slower than the camera is normal
  //   (also when only the stacks are kept: the raw bursts are still written, then stacked and deleted). It warns only when the buffer is nearly full, where frames would be dropped.
  const nearlyFull = cap > 0 && c.buffer_queued >= cap * BUFFER_HIGH
  const piling = c.state === 'sequence' && fps < cam.fps * 0.9 && c.buffer_queued > Math.max(3, cap * 0.05)
  const behind = c.state !== 'flushing' && (piling || nearlyFull)
  return { fps, mbs: c.disk_mb_s, behind }
}

function useSustained(now: boolean): boolean {
  const [held, setHeld] = useState(false)
  useEffect(() => {
    if (!now) { setHeld(false); return }
    const id = window.setTimeout(() => setHeld(true), BEHIND_MS)
    return () => window.clearTimeout(id)
  }, [now])
  return now && held
}

/** What this page's live view is getting from the server, asked every second while the pill is shown. */
function useScreenFps(view: string, on: boolean): number | null {
  const [fps, setFps] = useState<number | null>(null)
  useEffect(() => {
    if (!on) return
    let gone = false
    const ask = () => api<{ fps: number | null }>('GET', `/preview/rate?view=${view}`).then((r) => { if (!gone) setFps(r.fps) }).catch(() => { if (!gone) setFps(null) })
    void ask()
    const id = window.setInterval(() => { if (document.visibilityState !== 'hidden') void ask() }, 1000)
    return () => { gone = true; window.clearInterval(id) }
  }, [view, on])
  return on ? fps : null
}

/** The camera's, the drive's and the screen's rates, the frame and (opened) the region and the queue, at the top right of the picture. */
export function StatsPill({ status, view }: { status: Status; view: string }) {
  const [pref, setPref] = useStatsPref()
  const cam = status.camera
  const ref = useRef<HTMLDivElement>(null)
  const disk = diskRate(status)
  const behind = useSustained(disk.behind)
  const screen = useScreenFps(view, pref.on)
  // the chips (top left) and the meridian flip pill (top middle) come first: where one reaches under this pill, the pill steps down
  useLayoutEffect(() => {
    const el = ref.current
    const host = el?.parentElement
    if (!el || !host) return
    const place = () => {
      const base = host.getBoundingClientRect()
      const mine = el.getBoundingClientRect()
      let top = 6
      const boxes = [...document.querySelectorAll('.chips-wrap .chip-item, .fpill')].map((n) => n.getBoundingClientRect())
        .filter((b) => b.width > 0 && b.right > mine.left && b.left < mine.right).sort((a, b) => a.top - b.top)
      // opened, it was asked for: it stays at the top, over whatever is there
      for (const b of pref.open ? [] : boxes) if (b.top < base.top + top + mine.height && b.bottom > base.top + top) top = b.bottom - base.top + 4
      el.style.top = `${Math.min(top, Math.max(6, base.height - mine.height - 6))}px`
    }
    place()
    const id = requestAnimationFrame(place)
    return () => cancelAnimationFrame(id)
  })
  if (!pref.on || !cam || !cam.width) return null
  const size = `${cam.width}×${cam.height}`
  const fps = cam.fps >= 10 ? cam.fps.toFixed(0) : cam.fps.toFixed(1)
  const diskFps = disk.fps != null ? (disk.fps >= 10 ? disk.fps.toFixed(0) : disk.fps.toFixed(1)) : ''
  const roi = status.roi
  const stop = { onPointerDown: (e: React.PointerEvent) => e.stopPropagation(), onPointerUp: (e: React.PointerEvent) => e.stopPropagation(), onDoubleClick: (e: React.MouseEvent) => e.stopPropagation(), onWheel: (e: React.WheelEvent) => e.stopPropagation() }
  const warn = <ToneIcon tone="warn" size={12} />
  const row = (id: string, label: string, value: React.ReactNode, bad?: boolean) => (
    <div className={bad ? 'st-row warn' : 'st-row'} data-stat={id}><dt>{label}</dt><dd>{bad && warn}{value}</dd></div>
  )
  return (
    <div ref={ref} className={`stats ${pref.open ? 'open' : ''} ${behind ? 'behind' : ''}`} data-testid="stats" {...stop}>
      <button type="button" className="st-head" aria-expanded={pref.open} aria-label={t(pref.open ? 'stats.fold' : 'stats.open')} onClick={() => setPref({ open: !pref.open })}>
        {pref.open ? (
          <>
            <span className="st-title">{t('stats.title')}</span>
            <svg className="chev" viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M2 8l4-4 4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
          </>
        ) : (
          <span className="st-line">
            {pref.phone ? (
              <>
                <span>{rich('stats.fps', { n: fps })}</span>
                {behind ? <span className="st-warn">{warn}{rich('stats.disk_fps_short', { n: diskFps })}</span> : <><span>{size}</span><span className="st-dim">{t('stats.bits', { bits: cam.bits })}</span></>}
              </>
            ) : (
              <>
                <span><i>{t('stats.cam')}</i> {rich('stats.fps', { n: fps })}</span>
                {disk.fps != null && <span className={behind ? 'st-warn' : ''}>{behind && warn}<i>{t('stats.disk')}</i> {rich('stats.fps_mbs', { n: diskFps, mbs: disk.mbs!.toFixed(0) })}</span>}
                {screen != null && <span><i>{t('stats.screen')}</i> {rich('stats.fps', { n: screen.toFixed(0) })}</span>}
                <span>{size} <span className="st-dim">{t('stats.bits', { bits: cam.bits })}</span></span>
              </>
            )}
          </span>
        )}
      </button>
      {pref.open && (
        <dl className="st-grid">
          {row('camera', t('stats.camera'), rich('stats.fps', { n: cam.fps.toFixed(1) }))}
          {row('disk', t('stats.disk'), disk.fps != null ? rich('stats.fps_mbs', { n: disk.fps.toFixed(1), mbs: disk.mbs!.toFixed(0) }) : '—', behind)}
          {row('screen', t('stats.screen'), screen != null ? rich('stats.fps', { n: screen.toFixed(0) }) : '—')}
          {row('frame', t('stats.frame'), <><b>{size}</b> {t('stats.bits', { bits: cam.bits })}</>)}
          {row('roi', t('stats.roi'), roi ? rich('stats.roi_at', { x: roi.x, y: roi.y, size: `${roi.sensor_width}×${roi.sensor_height}` }) : '—')}
          {row('queued', t('stats.queued'), rich('stats.queued_of', { n: status.capture.buffer_queued, cap: status.capture.buffer_capacity }))}
        </dl>
      )}
    </div>
  )
}
