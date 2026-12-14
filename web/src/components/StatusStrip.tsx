import React, { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { api, Status, StorageInfo, reportError } from '../api'
import { endsText, ToneIcon, afterText, drainOf, stackingNote } from './ui'
import { recipeLabel, recordRequest, savedRecipe } from '../recipe'
import { clipping, isSun, noun, profileOf } from '../profile'
import { AFTER_MODE_NAME } from '../vocab'
import { clockNote, clockShort, sendReason } from '../mountclock'
import { RecordGlyph } from './RecordButton'
import { ModeSwitch, useExposureProgress } from './LongExposure'
import { useExposureMode } from '../exposureMode'

export type TabId = 'camera' | 'focus' | 'aim' | 'track' | 'record' | 'more'

type ChipTone = 'ok' | 'warn' | 'bad' | 'info' | 'off'
/** `value` is the big numeral (readable at arm's length in sunlight); `label` says what it is. */
interface ChipSpec { key: string; tone: ChipTone; value?: string; label: string; tab: TabId; title: string; /** a tap does this instead of opening the tab */ action?: 'pointing' }
/**
 * Something worth knowing, collected under one chip. `level` is how serious it is (the chip takes the highest), `short` leads the chip when it is
 * the only one, `word` names it in "2 notes: clock, sun".
 */
interface NoteSpec { key: string; text: string; short: string; word: string; level: 'info' | 'warn'; tab?: TabId; focus?: string; tabLabel?: string; send?: boolean; saved?: boolean }

/** "Resuming in 8 s", or what the sequence waits for first. */
export function resumeText(rp: NonNullable<Status['capture']['resume_pending']>): string {
  return rp.in_s != null ? `Resuming in ${Math.ceil(rp.in_s)} s` : `Resuming: waiting for ${rp.waiting_for ?? 'the camera'}`
}

/** Warnings that matter, kept visible as chips that jump to the place that fixes them (clipping, no target, parked, calibrating). */
export function chipsFor(status: Status | null): ChipSpec[] {
  const cam = status?.camera
  if (!status || !cam) return []
  const chips: ChipSpec[] = []
  const g = status.guiding
  const clip = clipping(cam, profileOf(status))
  if (clip.clipped) chips.push({ key: 'clip', tone: 'bad', value: clip.value, label: clip.label, tab: 'camera', title: clip.help })
  // not finding the Sun is a problem; not finding a planet before anything is aimed or tracked is only a fact
  if (!status.sun && !status.tracking?.lost && (isSun(profileOf(status)) || !!status.tracking)) chips.push({ key: 'sun', tone: 'warn', label: `No ${noun(profileOf(status))} found`, tab: 'camera', title: 'Too dark? Try more exposure' })
  if (status.mount?.park === 'parked' || status.mount?.park === 'parking') chips.push({ key: 'park', tone: 'warn', label: 'Mount parked', tab: 'aim', title: 'Parked on the mount: motion is disabled' })
  // a lost target is shown once, in the status bar at the bottom
  // the Pi is going to power off: always visible, until it is cancelled
  const po = status.power_off
  if (po) chips.push({ key: 'poweroff', tone: po.phase === 'armed' ? 'info' : 'warn', label: po.phase === 'countdown' ? `Power off in ${po.seconds_left} s` : po.phase === 'armed' ? 'Will power off after the recording' : 'Waiting to power off', tab: 'record', title: `${po.message} Switch it off in the Record tab to cancel.` })
  // the supply and the battery: shown only when something is wrong or being done about it
  const pw = status.power
  if (pw?.pi?.undervoltage_now) chips.push({ key: 'undervoltage', tone: 'warn', label: pw.pi.input_v != null ? `Under-voltage ${pw.pi.input_v.toFixed(2)} V` : 'Under-voltage', tab: 'more', title: 'The power supply is too weak right now. Use the official supply and a good cable; recordings made now can be damaged.' })
  if (pw?.battery && !pw.battery.charging && !pw.battery.on_ac && pw.battery.percent <= 15) chips.push({ key: 'battery', tone: pw.battery.percent <= 10 ? 'bad' : 'warn', label: `Battery ${Math.round(pw.battery.percent)}%`, tab: 'more', title: pw.settings.low_battery_stop ? `Not charging. A recording is stopped and saved at ${pw.settings.low_battery_percent}%.` : 'Not charging. The stop at a low battery is switched off (More, Power and computer).' })
  // a sequence that was cut off starts again by itself: say so while it waits (the recording bar has the Cancel)
  const rp = status.capture.resume_pending
  if (rp) chips.push({ key: 'resume', tone: 'info', label: resumeText(rp), tab: 'record', title: `The sequence carries on with burst ${rp.burst}${rp.bursts_total ? ` of ${rp.bursts_total}` : ''}, same name and folder. Cancel it on the recording bar, or switch it off in More, Sequences.` })
  if (pw?.awake_held) chips.push({ key: 'awake', tone: 'info', label: 'Kept awake', tab: 'more', title: 'The computer is being kept from sleeping while it records, tracks or guides (More, Power and computer).' })
  // what we believe about an eclipse, and on what grounds (the ephemeris and the picture), so it is never a silent assumption
  const ec = status.eclipse
  if (ec) {
    const pct = (f: number | null) => (f == null ? '' : `${Math.round(f * 100)}%`)
    const how = [
      ec.separation_deg != null ? `The ephemeris puts the Moon ${ec.separation_deg.toFixed(1)} degrees from the Sun${ec.expected_obscuration ? `, covering about ${pct(ec.expected_obscuration)}` : ''} (good to about 0.01 degree).` : 'The site is not set, so there is no ephemeris check: set it in More, Site.',
      ec.measured_obscuration != null ? `The picture shows the Moon covering about ${pct(ec.measured_obscuration)} of the Sun.` : '',
    ].filter(Boolean).join(' ')
    const t = ec.carried_s != null ? `${Math.floor(ec.carried_s / 60)}:${String(Math.floor(ec.carried_s % 60)).padStart(2, '0')}` : ''
    const label = ec.state === 'possible' ? `Eclipse possible${ec.expected_obscuration ? ` (about ${pct(ec.expected_obscuration)})` : ''}`
      : ec.state === 'carried' ? `Eclipse: Moon carried on ${t}`
      : ec.state === 'annular' ? `Annular eclipse ${pct(ec.measured_obscuration)} covered`
      : `Eclipse ${pct(ec.measured_obscuration)} covered`
    const what = ec.state === 'carried' ? 'The Moon has not been measured for a while (totality, or the bite is out of sight): its place is carried on at its speed.' : ec.state === 'partial' ? 'The Moon is measured across the Sun.' : ec.state === 'annular' ? 'The Moon is measured inside the Sun\'s outline: a ring of the Sun is left (annular).' : 'An eclipse can be going on, but no Moon is seen across the Sun yet.'
    const trace = status.eclipse_settings?.trace_running ? 'A debug trace is being collected for the post-mortem: keep it (More, Eclipse).' : status.eclipse_settings?.trace === false ? 'The debug trace is off: switch it on in More, Eclipse, to be able to look back at what happened.' : ''
    chips.push({ key: 'eclipse', tone: ec.warning ? 'warn' : 'info', label, tab: 'more', title: [what, how, ec.warning ?? '', trace].filter(Boolean).join(' ') })
  }
  if (status.mount?.pointing_prompt) chips.push({ key: 'pointing', tone: 'info', label: `Frame the ${noun(profileOf(status))}, then tap here`, tab: 'aim', action: 'pointing', title: `Frame the ${noun(profileOf(status))} in the picture as you like (the slew pad), then tap: RustFlare keeps how far the mount's own position is from the sky's, so the next Go to and the meridian flip land it in the picture. On a ZWO mount any framing works (the app corrects for the distance from the centre); on other mounts centre it first.` })
  if (g.state === 'calibrating') chips.push({ key: 'trk', tone: 'warn', label: 'Calibrating', tab: 'track', title: 'The mount is moving the picture while it calibrates' })
  return chips
}

/** The notes folded into one chip: a target not found yet, a mount clock that differs. (What is being imaged is said in the profile line on the Camera tab, not here.) */
export function notesFor(status: Status | null): NoteSpec[] {
  const cam = status?.camera
  if (!status || !cam) return []
  const notes: NoteSpec[] = []
  const p = profileOf(status)
  if (!status.sun && !status.tracking?.lost && !(isSun(p) || !!status.tracking)) notes.push({ key: 'sun', text: `No ${noun(p)} found yet. Too dark? Try more exposure.`, short: `No ${noun(p)} found yet`, word: noun(p), level: 'info', tab: 'camera', tabLabel: 'Camera' })
  const clock = clockNote(status)
  if (clock) notes.push({ key: 'mountclock', text: clock, short: clockShort(status) ?? 'Mount clock differs', word: 'clock', level: 'warn', tab: 'aim', focus: 'clock', tabLabel: 'Aim', send: true })
  return notes
}

/** How big the quick recording is, so one tap's consequence is visible: "· 100 frames" or "· 30 s". */
const quickSize = (r: ReturnType<typeof savedRecipe>) => (r.kind === 'hdr' ? '' : r.frames?.trim() ? ` · ${r.frames.trim()} frames` : r.seconds?.trim() ? ` · ${r.seconds.trim()} s` : '')

/** What happens to the frames, said where you press Start: the after-burst mode (same names as the cards), and a stacker that is not there. */
function keepText(status: Status, storage?: StorageInfo | null): { text: string; warn: boolean } {
  // a drive that needs attention first: the one short reason (the status bar has the rest)
  if (storage && !storage.available) return { text: 'Drive not available: see the status bar', warn: true }
  const a = status.after_burst
  if (!a || a.mode === 'video') return { text: AFTER_MODE_NAME.video, warn: false }
  if (!a.stacker_connected) return { text: 'Stacker off, saves video', warn: true }
  return { text: AFTER_MODE_NAME[a.mode], warn: a.mode === 'stack_only' }
}

/** The one Start button: always visible when the camera is open and idle, and says what one tap will do. */
/** A phone narrower than 441 CSS px (an enlarged display, a small phone): the Start label drops the word "recording" so its size stays on screen. */
const NARROW = '(max-width: 440px)'
const subscribeNarrow = (cb: () => void) => { const m = matchMedia(NARROW); m.addEventListener('change', cb); return () => m.removeEventListener('change', cb) }
const useNarrow = () => useSyncExternalStore(subscribeNarrow, () => matchMedia(NARROW).matches, () => false)

export function StatusStrip({ status, storage, goto, onStop, hide = [], clockOpen, noQuick, setup }: { status: Status | null; storage?: StorageInfo | null; goto: (t: TabId, focus?: string) => void; onStop: () => void; hide?: string[]; /** the Mount time and place section on Aim is open: it has the Send control */ clockOpen?: boolean; noQuick?: boolean; /** the collapsed set-up chip, shown with the other chips */ setup?: React.ReactNode; }) {
  const [mode] = useExposureMode()
  const expProgress = useExposureProgress(status)
  const exposing = !!status?.camera?.exposing
  const longExpose = mode === 'long' && !!status?.camera?.manual_exposure
  const expSeconds = status?.camera?.controls.find((c) => c.id === 'exposure_us')?.value
  const quick = !!status?.camera && status.capture.state === 'idle' && !status.capture.paused && !status.capture.stopping && !noQuick
  const [qerr, setQerr] = useState('')
  const quickCall = (path: string, body?: unknown) => { setQerr(''); api('POST', path, body).catch((e: Error) => setQerr(e.message)) }
  const startQuick = () => { const r = savedRecipe(); const q = recordRequest(r, status!.camera!); quickCall(q.path, q.body) }
  const chips = chipsFor(status).filter((x) => !hide.includes(x.key))
  const notes = notesFor(status).filter((x) => !hide.includes(x.key))
  // a chip can be discarded; it comes back when its condition has ended and happens again, or (the notes chip) when a different note arrives
  const [gone, setGone] = useState<string[]>(() => { try { return JSON.parse(sessionStorage.getItem('rf.chipsGone') ?? '[]') } catch { return [] } })
  const noteSig = 'notes:' + notes.map((n) => n.key).sort().join(',')
  const live = [...chips.map((x) => x.key), ...(notes.length ? [noteSig] : [])]
  useEffect(() => {
    // forget what no longer shows, so it can be seen again next time
    if (!status) return
    const keep = gone.filter((g) => live.includes(g))
    if (keep.length !== gone.length) { setGone(keep); sessionStorage.setItem('rf.chipsGone', JSON.stringify(keep)) }
  }, [live.join('|'), !!status]) // eslint-disable-line react-hooks/exhaustive-deps
  const discard = (key: string) => { const next = [...gone, key]; setGone(next); sessionStorage.setItem('rf.chipsGone', JSON.stringify(next)); setSheet(false) }
  const [sheet, setSheet] = useState(false)
  const shownChips = chips.filter((x) => !gone.includes(x.key))
  const showNotes = notes.length > 0 && !gone.includes(noteSig)
  const box = useRef<HTMLElement>(null)
  const noteBtn = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (!sheet) return
    const away = (e: Event) => { if (!box.current?.contains(e.target as Node)) setSheet(false) }
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') { setSheet(false); noteBtn.current?.focus() } }
    document.addEventListener('pointerdown', away)
    document.addEventListener('keydown', esc)
    return () => { document.removeEventListener('pointerdown', away); document.removeEventListener('keydown', esc) }
  }, [sheet])
  useEffect(() => { if (sheet && !showNotes) setSheet(false) }, [sheet, showNotes])
  const [sending, setSending] = useState(false)
  const c = status?.capture
    const alerts = chips.filter((x) => x.tone === 'bad').map((x) => `${x.value ?? ''} ${x.label}`.trim()).join('. ')
  const calibrating = status?.guiding.state === 'calibrating'
  const narrow = useNarrow()
  const keep = quick ? keepText(status!, storage) : null
  const sendWhy = status ? sendReason(status) : null
  // the notes chip is as serious as its most serious note and leads with the key words ("Clock off 3 min"), not with a count
  const noteLevel: 'warn' | 'info' = notes.some((n) => n.level === 'warn') ? 'warn' : 'info'
  const noteLabel = notes.length === 1 ? notes[0].short : `${notes.length} notes: ${notes.map((n) => n.word).join(', ')}`
  return (
    <div className="strip">
      <span className="sr-only" role="status" aria-live="polite">{alerts}</span>
      {!!status?.camera && (shownChips.length > 0 || showNotes || !!setup) && (
        <div className="chips-wrap">
          <ul className="chips" aria-label="Warnings and notes">
            {!!setup && <li>{setup}</li>}
            {shownChips.map((x) => (
              <li key={x.key} className="chip-item">
                <button type="button" className={`chip ${x.tone} ${x.key}`} title={x.title} onClick={() => x.action === 'pointing' ? void api('POST', '/mount/pointing-offset', { learn: true }).catch((e) => reportError(e, 'Remembering where the object is')) : goto(x.tab)}>
                  <ToneIcon tone={x.tone} />
                  {x.value && <span className="cv">{x.value}</span>}
                  <span className="cl">{x.label}</span>
                </button>
                <button type="button" className="chip-x" aria-label={`Hide the ${x.key.replace(/_/g, ' ')} chip`} title="Discard this (it comes back if it happens again)" onClick={() => discard(x.key)}>×</button>
              </li>
            ))}
            {showNotes && (
              <li ref={box as React.RefObject<HTMLLIElement>} className="chip-item">
                <button ref={noteBtn} type="button" className={`chip ${noteLevel} notes`} aria-expanded={sheet} aria-controls="notes-sheet" onClick={() => setSheet(!sheet)}>
                  <ToneIcon tone={noteLevel} />
                  <span className="cl">{noteLabel}</span>
                </button>
                <button type="button" className="chip-x" aria-label="Hide the notes chip" title="Discard (a new note brings it back)" onClick={() => discard(noteSig)}>×</button>
                {sheet && notes.length > 0 && (
            <div className="notes-sheet" id="notes-sheet" role="region" aria-label="Notes">
              <ul>
                {notes.map((n) => (
                  <li key={n.key}>
                    <p>{n.text}</p>
                    <div className="btnrow tight wrap">
                      {n.send && !clockOpen && <button type="button" className="small" disabled={sending || !!sendWhy} aria-describedby={sendWhy ? 'notes-send-why' : undefined} onClick={() => { setSending(true); api('POST', '/mount/sync-site-time').catch((e) => reportError(e, 'Sending the site and time')).finally(() => setSending(false)) }}>{sending ? 'Sending…' : 'Send now'}</button>}
                      {n.focus && n.tab && !(n.send && clockOpen) && <button type="button" className="small" onClick={() => { setSheet(false); goto(n.tab!, n.focus) }}>{n.focus ? `Show on ${n.tabLabel}` : `Open ${n.tabLabel}`}</button>}
                    </div>
                    {n.send && clockOpen && <p className="hint-text">Send the site and time from Mount time and place, open below.</p>}
                    {n.send && !clockOpen && sendWhy && <p className="hint-text gate-why" id="notes-send-why">{sendWhy}</p>}
                  </li>
                ))}
              </ul>
            </div>
          )}
              </li>
            )}
          </ul>
        </div>
      )}
      {qerr && <div className="err" role="alert">{qerr}</div>}
      {quick && keep && (
        <div className="quick" role="group" aria-label="Quick capture">
          <ModeSwitch status={status} />
          {longExpose ? (
            <button type="button" className="quick-rec" disabled={exposing || calibrating} title="One picture at the current exposure. It is shown here and used by Plate solve; it is not saved." onClick={() => quickCall('/camera/expose')}>
              <RecordGlyph fraction={expProgress ? expProgress.into / expProgress.total : null} />
              <span className="qr-text">
                <span className="qr-main">{exposing ? 'Exposing…' : 'Expose'} <span className="muted">{expSeconds != null ? (expSeconds >= 1e6 ? `${(expSeconds / 1e6).toFixed(expSeconds < 1e7 ? 1 : 0)} s` : `${(expSeconds / 1000).toFixed(0)} ms`) : ''}</span></span>
                <span className="qr-keep">Shown here, not saved: Save keeps it</span>
              </span>
            </button>
          ) : (
          <button type="button" title={`Start ${recipeLabel(savedRecipe())}${quickSize(savedRecipe())}. ${keep.text}`} className={`quick-rec ${keep.warn && !calibrating ? 'warn' : ''}`} disabled={calibrating} aria-describedby={calibrating ? 'start-why' : undefined} onClick={startQuick}>
            <RecordGlyph />
            <span className="qr-text">
              <span className="qr-main">Start <span className="muted">{narrow && quickSize(savedRecipe()) ? quickSize(savedRecipe()).trim() : `${recipeLabel(savedRecipe())}${quickSize(savedRecipe())}`}</span></span>
              <span className="qr-keep" id={calibrating ? 'start-why' : undefined}>{calibrating ? 'Calibrating: the mount is moving the picture' : keep.text}</span>
            </span>
          </button>
          )}
          {mode === 'video' && <button type="button" onClick={() => quickCall('/capture/single', {})}>Snap</button>}
          {longExpose && <button type="button" disabled={exposing} title="Save the picture of the last exposure as a FITS file (no new exposure)" onClick={() => quickCall('/capture/last-exposure', { format: 'fits' })}>Save</button>}
        </div>
      )}
      {c && <RecBar status={status!} onStop={onStop} />}
    </div>
  )
}

/** The bar's share of the whole plan: the bursts done plus the fraction of this one, when the number of bursts is known; else the frames of this run. */
function planFraction(c: Status['capture']): number | null {
  if (c.bursts_total && c.burst != null) return Math.min(1, (c.burst - 1 + (c.total ? c.done / c.total : 0)) / c.bursts_total)
  return c.total ? c.done / c.total : null
}

/** Whatever asks "are you sure?" about a recording goes back to running after 8 s: a missed answer is never a Stop. */
export function useAskTimeout(asking: unknown, back: () => void) {
  useEffect(() => {
    if (!asking) return
    const t = window.setTimeout(back, 8000)
    return () => window.clearTimeout(t)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asking])
}

/** The inline question before a stop (or before discarding a paused recording): Keep recording is the default focus. Used by the bar and by Hide controls. */
export function StopAsk({ status, discard, onKeep, onConfirm }: { status: Status; discard: boolean; onKeep: () => void; onConfirm: () => void }) {
  const c = status.capture
  const after = afterText(status)
  const left = c.bursts_total && c.burst != null ? c.bursts_total - c.burst : 0
  return (
    <div className="recbar confirm" role="alertdialog" aria-label={discard ? 'Discard the rest of the recording?' : 'Stop recording?'}>
      <div className="rec-text">
        <b>{discard ? 'Discard the rest?' : 'Stop recording?'}</b>
        <span className="muted rec-sub">{discard ? 'What was recorded is kept; the rest of the plan is dropped.' : `The frames so far are saved.${left > 0 ? ` The ${left} burst${left === 1 ? '' : 's'} to come ${left === 1 ? 'is' : 'are'} not taken.` : ''}`}{after || c.home_when_done ? ' A stop does not do what is set for the end.' : ''}</span>
      </div>
      <button type="button" className="quick-rec" autoFocus onClick={onKeep}>Keep recording</button>
      <button type="button" className="danger" onClick={onConfirm}>{discard ? 'Discard' : 'Stop'}</button>
    </div>
  )
}

/** Whether a Stop on this recording asks first (a sequence or a series of bursts; a single frame or flats stop at once). */
export const stopAsks = (status: Status) => status.capture.state === 'sequence' || status.capture.state === 'bursts'

/** The Stop of Hide controls: the same question as the bar's, where the button sits. */
export function FullRecStop({ status, onStop }: { status: Status; onStop: () => void }) {
  const c = status.capture
  const [asking, setAsking] = useState(false)
  useAskTimeout(asking, () => setAsking(false))
  useEffect(() => { if (c.state === 'idle') setAsking(false) }, [c.state])
  if (asking) return <div className="fullrec-ask"><StopAsk status={status} discard={false} onKeep={() => setAsking(false)} onConfirm={() => { setAsking(false); onStop() }} /></div>
  return (
    <button type="button" className="fullrec" onClick={() => (stopAsks(status) ? setAsking(true) : onStop())}><ToneIcon tone="rec" size={12} /> {c.state === 'flushing' ? 'Saving' : 'Recording'}{c.total ? ` ${c.done}/${c.total}` : ` ${c.done}`} · Stop</button>
  )
}

/**
 * The recording bar, under the picture on every tab: the ring is Stop (it asks first, on the bar itself, and goes back to running after 8 s),
 * Pause and Resume sit beside it. While a stop is being carried out (the buffer is still writing, stacks are still queued) it says what it waits for.
 */
function RecBar({ status, onStop }: { status: Status; onStop: () => void }) {
  const c = status.capture
  const [asking, setAsking] = useState<'stop' | 'discard' | null>(null)
  useAskTimeout(asking, () => setAsking(null))
  const stopping = c.stopping ?? null
  const running = ['single', 'sequence', 'bursts', 'flats'].includes(c.state)
  useEffect(() => { if (!running && !c.paused) setAsking(null) }, [running, c.paused])
  const pause = () => { api('POST', '/capture/pause').catch((e) => reportError(e, 'Pause')) }
  const after = afterText(status)
  const burstText = c.burst != null ? `Burst ${c.burst}${c.bursts_total ? ` of ${c.bursts_total}` : ''}` : ''

  if (asking) return <StopAsk status={status} discard={asking === 'discard'} onKeep={() => setAsking(null)} onConfirm={() => { setAsking(null); onStop() }} />
  const rp = c.resume_pending
  if (rp && !running && !stopping && c.state !== 'flushing') {
    return (
      <div className="recbar paused" role="status">
        <div className="rec-text"><b>{resumeText(rp)}</b> <span className="muted rec-sub">{rp.after === 'camera_drop' ? 'The camera dropped' : 'The app restarted'} · burst {rp.burst}{rp.bursts_total ? ` of ${rp.bursts_total}` : ''}, same name</span></div>
        <button type="button" onClick={() => api('POST', '/capture/resume-pending/cancel').catch((e) => reportError(e, 'Cancel'))}>Cancel</button>
      </div>
    )
  }
  if (!running && !stopping && c.state !== 'flushing' && c.paused) {
    return (
      <div className="recbar paused" role="status">
        <div className="rec-text"><b>Recording paused</b> <span className="muted rec-sub">{c.paused_reason ?? ''}{c.paused_reason === 'paused by you' ? ' · Resume carries on with the next burst, same names' : ' · starts again by itself when the flip is done'}</span></div>
        {c.paused_reason === 'paused by you' && <button type="button" className="quick-rec" onClick={() => api('POST', '/capture/resume').catch((e) => reportError(e, 'Resume'))}>Resume</button>}
        <button type="button" className="danger" onClick={() => setAsking('discard')}>Discard</button>
      </div>
    )
  }
  if (!running && !stopping && c.state !== 'flushing') return null
  const drain = drainOf(status)
  if (drain) {
    const lead = drain.stopping ? 'Stopping: ' : 'Saving: '
    let line: string
    let sub: string
    if (drain.kind === 'writing') {
      line = `${lead}writing ${drain.frames} frame${drain.frames === 1 ? '' : 's'}`
      sub = 'Finishing the files · nothing is lost · safe to unplug when this is done'
    } else if (drain.kind === 'stacking') {
      // a stack from memory is running: say so, with what is left when the stacker can estimate it (the drive is not safe to unplug before the stack is saved)
      const what = drain.stopping ? `stacking ${drain.bursts} burst${drain.bursts === 1 ? '' : 's'}` : drain.burst != null ? `Stacking burst ${drain.burst} from memory` : `Stacking ${drain.bursts} burst${drain.bursts === 1 ? '' : 's'} from memory`
      line = `${drain.stopping ? lead : ''}${what}${drain.left ? ` · ${drain.left}` : ''}`
      sub = drain.stopping ? 'The video is written · no new bursts will start · wait before unplugging, the stack is still being made' : 'The video is written · nothing is lost · wait before unplugging, the stack is still being made'
    } else {
      line = `${lead}finishing the files`
      sub = 'Nothing is queued · nothing is lost · safe to unplug when this is done'
    }
    return (
      <div className="recbar stopping" role="status">
        <span className="rec-stop" aria-hidden="true"><RecordGlyph stop fraction={null} pulse /></span>
        <div className="rec-text">
          <b>{line}</b>
          <span className="muted rec-sub">{sub}</span>
        </div>
      </div>
    )
  }
  const confirms = stopAsks(status)
  const fraction = planFraction(c)
  return (
    <div className="recbar">
      <button type="button" className="rec-stop" aria-label="Stop" onClick={() => (confirms ? setAsking('stop') : onStop())}><RecordGlyph stop fraction={fraction} pulse /></button>
      <div className="rec-text">
        <b>{c.state === 'flats' ? 'Flats' : 'Recording'}</b>
        <span className="cv">{c.done}{c.total != null ? `/${c.total}` : ''}</span><span className="cl">frames</span>
        <span className="muted rec-sub">
          {burstText}{c.resumes ? ` · resumed ${c.resumes}× this hour` : ''}{c.next_in_s != null ? ` · next in ${c.next_in_s.toFixed(0)} s` : ''}{c.eta_s != null && c.eta_s > 0 ? ` · ends ${endsText(c.eta_s)}` : ''}{stackingNote(status)}{after}
        </span>
        {c.total != null && <progress max={c.total} value={c.done} aria-label="Frames captured" />}
      </div>
      {['sequence', 'bursts'].includes(c.state) && <button type="button" onClick={pause}>Pause</button>}
    </div>
  )
}
