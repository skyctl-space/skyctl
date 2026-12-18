import { useEffect, useRef, useState } from 'react'
import { api, Status } from '../api'
import { useSetting } from '../settings'
import { useCard } from '../pictureCard'
import { ErrorLine } from './ui'
import { PictureCard } from './PictureCard'
import { t as tx } from '../i18n'

// Speeds the ZWO AM3/AM5 supports, as multiples of the sidereal rate.
const SPEEDS = [0.25, 0.5, 1, 2, 4, 8, 20, 60, 720, 1440]

type Axis = 'primary' | 'secondary'

/** A held move is leased (issue #446): the server stops the axis when no renewal comes within LEASE_MS; the page renews every RENEW_MS while a button is held. */
export const PAD_LEASE_MS = 1000
export const PAD_RENEW_MS = 300

/** Does something else own the arrow keys where the focus is, or on top of the page? */
function keyTaken(target: EventTarget | null): boolean {
  if (document.querySelector('[aria-modal="true"], .tour, .fm-peek, .settings-back, .term-bubble')) return true
  return target instanceof Element && !!target.closest('input, select, textarea, [contenteditable], [role=tablist], [role=separator], [role=slider], [role=spinbutton], [role=listbox], [role=combobox], [role=menu], [role=menubar], [role=tree], [role=grid], [role=radiogroup], .card-handle, .tour, [data-own-arrows]')
}
const visible = (el: HTMLElement | null) => !!el && el.getClientRects().length > 0

/** The hold-to-move slew pad: pointer down starts the slew, pointer up (or cancel, or leaving the tab) stops it. */
/**
 * `keys`: the arrow keys of the page drive the pad. OFF unless the caller says so, and the caller says so only while the pad is open and visible (issue #767: a pad that
 * was closed but mounted moved the real mount from the arrow keys of the Files viewer). Without it only a focused button does.
 * `onKeyboard`: told whether a move started from the keyboard is running (the chip on the picture).
 */
export function Pad({ status, locked, keys: arrows = false, onKeyboard }: { status: Status; locked: boolean; keys?: boolean; onKeyboard?: (running: boolean) => void }) {
  const root = useRef<HTMLDivElement>(null)
  const kb = useRef(new Set<string>())
  const tell = useRef(onKeyboard)
  tell.current = onKeyboard
  const [saved, setSpeed] = useSetting('mount.slew_speed', 8)
  // the speeds come from the mount's driver (mounts differ); the saved choice snaps to the nearest one this mount has
  const speeds = status.mount?.slew_speeds?.length ? status.mount.slew_speeds : SPEEDS
  const speed = speeds.reduce((best, s) => (Math.abs(Math.log(s / saved)) < Math.abs(Math.log(best / saved)) ? s : best), speeds[0])
  const [err, setErr] = useState<string | null>(null)
  const [active, setActive] = useState<string | null>(null)
  const held = useRef(new Map<string, { axis: Axis; speed: number; timer: number }>())
  const speedRef = useRef(speed)
  speedRef.current = speed
  const m = status.mount

  const send = (axis: Axis, s: number, renew = false) => api('POST', '/mount/slew', s === 0 ? { axis, speed: s } : renew ? { axis, speed: s, lease_ms: PAD_LEASE_MS, renew: true } : { axis, speed: s, lease_ms: PAD_LEASE_MS }).then(() => setErr(null)).catch((e: Error) => setErr(e.message))
  const start = (key: string, axis: Axis, dir: 1 | -1) => {
    if (held.current.has(key)) return
    const speed = dir * speedRef.current
    // renew the lease while the button is held, and never while the page is hidden
    const timer = window.setInterval(() => { if (!document.hidden) send(axis, speed, true) }, PAD_RENEW_MS)
    held.current.set(key, { axis, speed, timer })
    setActive(key)
    send(axis, speed)
  }
  const stop = (key: string) => {
    if (kb.current.delete(key) && !kb.current.size) tell.current?.(false)
    const h = held.current.get(key)
    if (!h) return
    window.clearInterval(h.timer)
    held.current.delete(key)
    setActive((a) => (a === key ? null : a))
    send(h.axis, 0)
  }
  const stopAll = () => { for (const k of Array.from(held.current.keys())) stop(k) }

  useEffect(() => {
    window.addEventListener('blur', stopAll)
    document.addEventListener('visibilitychange', stopAll)
    window.addEventListener('pagehide', stopAll)
    return () => {
      window.removeEventListener('blur', stopAll)
      document.removeEventListener('visibilitychange', stopAll)
      window.removeEventListener('pagehide', stopAll)
      stopAll() // never leave the mount running when this tab is left
    }
  }, []) // eslint-disable-line react-hooks/exhaustive-deps

  // the arrow keys: only while `keys` is on (the pad is open), the pad can be seen, nothing else wants the key, and the key is not auto-repeating
  useEffect(() => {
    if (!arrows) return
    const keys: Record<string, [Axis, 1 | -1]> = { ArrowUp: ['secondary', 1], ArrowDown: ['secondary', -1], ArrowLeft: ['primary', -1], ArrowRight: ['primary', 1] }
    const down = (e: KeyboardEvent) => {
      const k = keys[e.key]
      if (!k) return
      // anything that takes the key for itself (a dialog, the Files viewer, a splitter, a menu, the tour, the card's handle) wins; a key we do not take is not prevented
      if (e.defaultPrevented || e.repeat || e.isComposing || e.altKey || e.ctrlKey || e.metaKey || document.hidden || keyTaken(e.target) || !visible(root.current)) return
      e.preventDefault()
      if (kb.current.has(e.key)) return
      kb.current.add(e.key)
      tell.current?.(true)
      start(e.key, k[0], k[1])
    }
    const up = (e: KeyboardEvent) => { if (keys[e.key]) stop(e.key) }
    window.addEventListener('keydown', down)
    window.addEventListener('keyup', up)
    return () => {
      window.removeEventListener('keydown', down)
      window.removeEventListener('keyup', up)
      for (const k of Array.from(kb.current)) stop(k) // the pad was closed or left while a key was down
    }
  }, [arrows]) // eslint-disable-line react-hooks/exhaustive-deps

  const btn = (key: string, label: string, name: string, axis: Axis, dir: 1 | -1) => (
    <button
      type="button"
      className={`pad-btn pad-${name[0].toLowerCase()} ${active === key ? 'held' : ''}`}
      disabled={locked}
      aria-label={tx('slewpad.name_hold_to_move', { name })}
      aria-pressed={active === key}
      onPointerDown={(e) => { e.preventDefault(); try { (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId) } catch { /* synthetic pointer */ } start(key, axis, dir) }}
      onPointerUp={() => stop(key)}
      onPointerCancel={() => stop(key)}
      onLostPointerCapture={() => stop(key)}
      onContextMenu={(e) => e.preventDefault()}
      onKeyDown={(e) => { if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) { e.preventDefault(); start(key, axis, dir) } }}
      onKeyUp={(e) => { if (e.key === ' ' || e.key === 'Enter') stop(key) }}
      onBlur={() => stop(key)}
    >{label}</button>
  )

  return (
    <div ref={root}>
      <div className="pad" role="group" aria-label={tx('slewpad.slew_pad_hold_a_direction')}>
        <span className="pad-gap" />{btn(tx('slewpad.arrowup'), 'N', tx('slewpad.north'), 'secondary', 1)}<span className="pad-gap" />
        {btn(tx('slewpad.arrowleft'), 'W', tx('slewpad.west'), 'primary', -1)}
        <button type="button" className="pad-stop" onClick={() => { stopAll(); api('POST', '/mount/stop').catch((e: Error) => setErr(e.message)) }}>{tx('slewpad.stop')}</button>
        {btn(tx('slewpad.arrowright'), 'E', tx('slewpad.east'), 'primary', 1)}
        <span className="pad-gap" />{btn(tx('slewpad.arrowdown'), 'S', tx('slewpad.south'), 'secondary', -1)}<span className="pad-gap" />
      </div>
      <div className="pad-foot">
        <label htmlFor="slew-speed">{tx('slewpad.slew_speed')}</label>
        <select id="slew-speed" value={speed} onChange={(e) => setSpeed(parseFloat(e.target.value))} disabled={!m}>
          {speeds.map((s) => <option key={s} value={s}>{tx('slewpad.seconds_sidereal', { seconds: s })}</option>)}
        </select>
      </div>
      <div className="hint-text">{tx('slewpad.hold_a_direction_to_move')}</div>
      {arrows && (
        <div className="hint-text pad-keys" data-testid="pad-keys-hint">
          <span>{tx('slewpad.keys_hint')}</span>{' '}
          {([['ArrowLeft', '\u2190'], ['ArrowRight', '\u2192'], ['ArrowUp', '\u2191'], ['ArrowDown', '\u2193']] as const).map(([k, g]) => <kbd key={k} className={active === k ? 'held' : ''} aria-hidden="true">{g}</kbd>)}
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}


/**
 * The slew pad on the picture, on every tab: a Slew button bottom left opens it. The pad stays mounted while closed so that a held move is always
 * stopped when the page is left, but it takes the arrow keys ONLY while it is open (issue #767). While a key moves the mount a chip says so. A Go to has its own card (with STOP); the pad is greyed with the reason while one runs.
 */
export function SlewPad({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('slew')
  const [keyMove, setKeyMove] = useState(false)
  const m = status?.mount
  if (!status || !m) return null
  const parked = m.park === 'parked' || m.park === 'parking'
  const going = !!status.goto
  const why = parked ? tx('slewpad.the_mount_is_parked') : going ? tx('slewpad.a_go_to_is_running') : null
  return (
    <>
      <PictureCard id="slew" title={tx('slewpad.slew')} label={tx('slewpad.slew_pad')} testId="slew-card" home="left" escape={open} hidden={!open} onClose={closeIt}>
        <Pad status={status} locked={!!why} keys={open} onKeyboard={setKeyMove} />
        {why && <p className="gate-why hint-text" role="note">{why}</p>}
      </PictureCard>
      {keyMove && <div className="chip warn pad-key-chip" role="status" data-testid="pad-key-chip"><i />{tx('slewpad.key_move_chip')}</div>}
    </>
  )
}
