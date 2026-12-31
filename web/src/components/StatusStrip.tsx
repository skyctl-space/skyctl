import React, { useEffect, useRef, useState, useSyncExternalStore } from 'react'
import { named } from '../fleet/scopeName'
import { api, Status, StorageInfo, reportError } from '../api'
import { endsText, ToneIcon, afterText, drainOf, stackLeftText } from './ui'
import { recipeLabel, recordRequest, savedRecipe } from '../recipe'
import { clipping, isSun, noun, profileOf } from '../profile'
import { AFTER_MODE_NAME } from '../vocab'
import { clockNote, clockShort, sendReason } from '../mountclock'
import { RecordGlyph } from './RecordButton'
import { ModeSwitch, useExposureProgress } from './LongExposure'
import { useExposureMode } from '../exposureMode'
import { t as tx, fmtNumber } from '../i18n'
import { openSettings } from '../boxsettings/route'
import { clockText, fileSize, roomTone, spanText } from '../untilStop'
import { runWords } from './FocusOps'

export type TabId = 'camera' | 'focus' | 'aim' | 'track' | 'record' | 'more'

type ChipTone = 'ok' | 'warn' | 'bad' | 'info' | 'off'
/** `value` is the big numeral (readable at arm's length in sunlight); `label` says what it is. */
interface ChipSpec { key: string; tone: ChipTone; value?: string; label: string; tab: TabId; title: string; /** a tap opens this section of Settings instead of a tab */ settings?: string; /** cannot be discarded: true until its cause is gone (a box with no password) */ fixed?: boolean; /** a tap does this instead of opening the tab */ action?: 'pointing' }
/**
 * Something worth knowing, collected under one chip. `level` is how serious it is (the chip takes the highest), `short` leads the chip when it is
 * the only one, `word` names it in "2 notes: clock, sun".
 */
interface NoteSpec { key: string; text: string; short: string; word: string; level: 'info' | 'warn'; tab?: TabId; focus?: string; tabLabel?: string; send?: boolean; saved?: boolean }

/** "Resuming in 8 s", or what the sequence waits for first. */
export function resumeText(rp: NonNullable<Status['capture']['resume_pending']>): string {
  return rp.in_s != null ? tx('statusstrip.resuming_in_in_s_s', { in_s: Math.ceil(rp.in_s) }) : tx('statusstrip.resuming_waiting_for_waiting_for', { waiting_for: rp.waiting_for ?? tx('statusstrip.the_camera') })
}

/** Warnings that matter, kept visible as chips that jump to the place that fixes them (clipping, no target, parked, calibrating). */
export function chipsFor(status: Status | null): ChipSpec[] {
  const cam = status?.camera
  const chips: ChipSpec[] = []
  // a box with no password: the one chip that stays (ADR 0064). It does not depend on a camera and has no discard cross; setting a password removes it
  if (status?.access?.mode === 'open' && status.access.reminder !== false) chips.push({ key: 'access', tone: 'warn', label: tx('access.chip_no_password'), tab: 'more', settings: 'security', fixed: true, title: tx('access.chip_title') })
  if (!status || !cam) return chips
  const g = status.guiding
  const clip = clipping(cam, profileOf(status))
  if (clip.clipped) chips.push({ key: 'clip', tone: 'bad', value: clip.value, label: clip.label, tab: 'camera', title: clip.help })
  // not finding the Sun is a problem; not finding a planet before anything is aimed or tracked is only a fact
  if (!status.sun && !status.tracking?.lost && (isSun(profileOf(status)) || !!status.tracking)) chips.push({ key: 'sun', tone: 'warn', label: tx('statusstrip.no_status_found', { status: noun(profileOf(status)) }), tab: 'camera', title: tx('statusstrip.too_dark_try_more_exposure') })
  if (status.mount?.park === 'parked' || status.mount?.park === 'parking') chips.push({ key: 'park', tone: 'warn', label: tx('statusstrip.mount_parked'), tab: 'aim', title: tx('statusstrip.parked_on_the_mount_motion') })
  // a lost target is shown once, in the status bar at the bottom
  // the Pi is going to power off: always visible, until it is cancelled
  const po = status.power_off
  if (po) chips.push({ key: 'poweroff', tone: po.phase === 'armed' ? 'info' : 'warn', label: po.phase === 'countdown' ? tx('statusstrip.power_off_in_seconds_left', { seconds_left: po.seconds_left }) : po.phase === 'armed' ? tx('statusstrip.will_power_off_after_the') : tx('statusstrip.waiting_to_power_off'), tab: 'record', title: tx('statusstrip.message_switch_it_off_in', { message: po.message }) })
  // the supply and the battery: shown only when something is wrong or being done about it
  const pw = status.power
  if (pw?.pi?.undervoltage_now) chips.push({ key: 'undervoltage', tone: 'warn', label: pw.pi.input_v != null ? tx('statusstrip.under_voltage_input_v_v', { input_v: pw.pi.input_v.toFixed(2) }) : tx('statusstrip.under_voltage'), tab: 'more', settings: 'power', title: tx('statusstrip.the_power_supply_is_too') })
  if (pw?.battery && !pw.battery.charging && !pw.battery.on_ac && pw.battery.percent <= 15) chips.push({ key: 'battery', tone: pw.battery.percent <= 10 ? 'bad' : 'warn', label: tx('statusstrip.battery_percent', { percent: Math.round(pw.battery.percent) }), tab: 'more', settings: 'power', title: pw.settings.low_battery_stop ? tx('statusstrip.not_charging_a_recording_is', { low_battery_percent: pw.settings.low_battery_percent }) : tx('statusstrip.not_charging_the_stop_at') })
  // a sequence that was cut off starts again by itself: say so while it waits (the recording bar has the Cancel)
  // a recording until Stop: the drive is about to be full (amber from 10 minutes, red from 2); it stops by itself and keeps the file
  const room = status.capture.until_stopped ? roomTone(status.capture.space_left_s) : null
  if (room) chips.push({ key: room === 'bad' ? 'drive_full_now' : 'drive_full', tone: room, label: tx('untilstop.chip', { span: spanText(status.capture.space_left_s!) }), tab: 'record', title: tx('untilstop.chip_title') })
  const rp = status.capture.resume_pending
  if (rp) chips.push({ key: 'resume', tone: 'info', label: resumeText(rp), tab: 'record', title: `The sequence carries on with burst ${rp.burst}${rp.bursts_total ? tx('statusstrip.of_bursts_total', { bursts_total: rp.bursts_total }) : ''}, same name and folder. Cancel it on the recording bar, or switch it off in More, Sequences.` })
  if (pw?.awake_held) chips.push({ key: 'awake', tone: 'info', label: tx('statusstrip.kept_awake'), tab: 'more', settings: 'power', title: tx('statusstrip.the_computer_is_being_kept') })
  // what we believe about an eclipse, and on what grounds (the ephemeris and the picture), so it is never a silent assumption
  const ec = status.eclipse
  if (ec) {
    const pct = (f: number | null) => (f == null ? '' : `${Math.round(f * 100)}%`)
    const how = [
      ec.separation_deg != null ? `The ephemeris puts the Moon ${ec.separation_deg.toFixed(1)} degrees from the Sun${ec.expected_obscuration ? tx('statusstrip.covering_about_expected_obscuration', { expected_obscuration: pct(ec.expected_obscuration) }) : ''} (good to about 0.01 degree).` : tx('statusstrip.the_site_is_not_set'),
      ec.measured_obscuration != null ? tx('statusstrip.the_picture_shows_the_moon', { measured_obscuration: pct(ec.measured_obscuration) }) : '',
    ].filter(Boolean).join(' ')
    const t = ec.carried_s != null ? `${Math.floor(ec.carried_s / 60)}:${String(Math.floor(ec.carried_s % 60)).padStart(2, '0')}` : ''
    const label = ec.state === 'possible' ? `Eclipse possible${ec.expected_obscuration ? tx('statusstrip.about_expected_obscuration', { expected_obscuration: pct(ec.expected_obscuration) }) : ''}`
      : ec.state === 'carried' ? tx('statusstrip.eclipse_moon_carried_on_value', { value: t })
      : ec.state === 'annular' ? tx('statusstrip.annular_eclipse_measured_obscuration_covered', { measured_obscuration: pct(ec.measured_obscuration) })
      : tx('statusstrip.eclipse_measured_obscuration_covered', { measured_obscuration: pct(ec.measured_obscuration) })
    const what = ec.state === 'carried' ? tx('statusstrip.the_moon_has_not_been') : ec.state === 'partial' ? tx('statusstrip.the_moon_is_measured_across') : ec.state === 'annular' ? tx('statusstrip.the_moon_is_measured_inside') : tx('statusstrip.an_eclipse_can_be_going')
    const trace = status.eclipse_settings?.trace_running ? tx('statusstrip.a_debug_trace_is_being') : status.eclipse_settings?.trace === false ? tx('statusstrip.the_debug_trace_is_off') : ''
    chips.push({ key: 'eclipse', tone: ec.warning ? 'warn' : 'info', label, tab: 'more', title: [what, how, ec.warning ?? '', trace].filter(Boolean).join(' ') })
  }
  if (status.mount?.pointing_prompt) chips.push({ key: 'pointing', tone: 'info', label: tx('statusstrip.frame_the_status_then_tap', { status: noun(profileOf(status)).replace(/^./, (c) => c.toUpperCase()) }), tab: 'aim', action: 'pointing', fixed: true /* the question stays until it is answered (#1277): no discard cross */, title: tx('statusstrip.frame_the_status_in_the', { status: noun(profileOf(status)) }) })
  // a Sun autofocus runs: on the picture of every tab, and a tap opens the Focus tab (its run block has the Stop)
  const af = status.focuser?.autofocus
  if (af?.state === 'running') chips.push({ key: 'autofocus', tone: 'info', label: runWords(af).chip, tab: 'focus', title: tx('focustab.chip_title', { start: af.start }) })
  const co = status.collimation
  if (co) {
    const o = co.offset && !co.offset.greyed ? co.offset.pct.toFixed(1) : null
    const label = co.phase === 'off_axis' ? '' : co.collimated || co.flow === 'done' ? tx('collimation.chip_collimated', { pct: o ?? '0.0' })
      : co.flow === 'teach' && co.teach ? (co.teach.kind === 'learned' ? tx('collimation.chip_learned') : tx('collimation.chip_teaching', { n: co.teach.step, of: co.teach.of }))
      : co.flow === 'live' && co.next ? tx('collimation.chip_turn', { pct: o ?? '0.0', screw: co.next.screw })
      : co.flow === 'check' ? tx('collimation.chip_other_side')
      : co.phase === 'finding' ? tx('collimation.chip_no_star')
      : co.phase === 'defocus' || !o ? tx(co.warn === 'defocus_less' ? 'collimation.chip_defocus_less' : 'collimation.chip_defocus_more')
      : tx('collimation.chip_pct', { pct: o })
    if (label) chips.push({ key: 'collimation', tone: co.collimated || co.flow === 'done' ? 'ok' : 'info', label, tab: 'focus', title: tx('collimation.chip_title') })
    if (co.phase === 'off_axis') chips.push({ key: 'collimation_axis', tone: 'warn', label: tx('collimation.chip_off_axis'), tab: 'focus', title: tx('collimation.chip_off_axis_title') })
  }
  if (g.state === 'calibrating') chips.push({ key: 'trk', tone: 'warn', label: tx('statusstrip.calibrating'), tab: 'track', title: tx('statusstrip.the_mount_is_moving_the') })
  return chips
}

/** The notes folded into one chip: a target not found yet, a mount clock that differs. (What is being imaged is said in the profile line on the Camera tab, not here.) */
export function notesFor(status: Status | null): NoteSpec[] {
  const cam = status?.camera
  if (!status || !cam) return []
  const notes: NoteSpec[] = []
  const p = profileOf(status)
  if (!status.sun && !status.tracking?.lost && !(isSun(p) || !!status.tracking)) notes.push({ key: 'sun', text: tx('statusstrip.no_p_found_yet_too', { p: noun(p) }), short: tx('statusstrip.no_p_found_yet', { p: noun(p) }), word: noun(p), level: 'info', tab: 'camera', tabLabel: tx('statusstrip.camera') })
  const clock = clockNote(status)
  if (clock) notes.push({ key: 'mountclock', text: clock, short: clockShort(status) ?? tx('statusstrip.mount_clock_differs'), word: 'clock', level: 'warn', tab: 'aim', focus: 'clock', tabLabel: 'Aim', send: true })
  return notes
}

/** How big the quick recording is, so one tap's consequence is visible: "· 100 frames" or "· 30 s". */
const quickSize = (r: ReturnType<typeof savedRecipe>) => (r.kind === 'hdr' ? '' : r.kind === 'plain' && r.stopAfter === 'until' ? ` · ${tx('untilstop.until_stop_short')}` : r.stopAfter === 'seconds' ? (r.seconds?.trim() ? ` · ${r.seconds.trim()} s` : '') : r.frames?.trim() ? tx('statusstrip.frames_frames', { frames: r.frames.trim() }) : r.seconds?.trim() ? ` · ${r.seconds.trim()} s` : '')

/** What happens to the frames, said where you press Start: the after-burst mode (same names as the cards), and a stacker that is not there. */
function keepText(status: Status, storage?: StorageInfo | null): { text: string; warn: boolean } {
  // a drive that needs attention first: the one short reason (the status bar has the rest)
  if (storage && !storage.available) return { text: tx('statusstrip.drive_not_available_see_the'), warn: true }
  const a = status.after_burst
  const r = savedRecipe()
  if (!a || a.mode === 'video' || (r.kind === 'plain' && r.stopAfter === 'until')) return { text: AFTER_MODE_NAME.video, warn: false }
  if (!a.stacker_connected) return { text: tx('statusstrip.stacker_off_saves_video'), warn: true }
  return { text: AFTER_MODE_NAME[a.mode], warn: a.mode === 'stack_only' }
}

/** The one Start button: always visible when the camera is open and idle, and says what one tap will do. */
/** A phone narrower than 441 CSS px (an enlarged display, a small phone): the Start label drops the word "recording" so its size stays on screen. */
const NARROW = '(max-width: 440px)'
const subscribeNarrow = (cb: () => void) => { const m = matchMedia(NARROW); m.addEventListener('change', cb); return () => m.removeEventListener('change', cb) }
const useNarrow = () => useSyncExternalStore(subscribeNarrow, () => matchMedia(NARROW).matches, () => false)

/** A phone held on its side (a short, landscape screen): the strip is at the foot of the right column, and while the mount moves its STOP takes the place of Start. */
const PHONE_LANDSCAPE = '(max-height: 520px) and (orientation: landscape)'
const subscribeLandscape = (cb: () => void) => { const m = matchMedia(PHONE_LANDSCAPE); m.addEventListener('change', cb); return () => m.removeEventListener('change', cb) }
const usePhoneLandscape = () => useSyncExternalStore(subscribeLandscape, () => matchMedia(PHONE_LANDSCAPE).matches, () => false)

export function StatusStrip({ status, storage, goto, onStop, hide = [], clockOpen, noQuick }: { status: Status | null; storage?: StorageInfo | null; goto: (t: TabId, focus?: string) => void; onStop: () => void; hide?: string[]; /** the Mount time and place section on Aim is open: it has the Send control */ clockOpen?: boolean; noQuick?: boolean }) {
  const [mode] = useExposureMode()
  const expProgress = useExposureProgress(status)
  const exposing = !!status?.camera?.exposing
  const collimating = !!status?.collimation
  const longExpose = mode === 'long' && !!status?.camera?.manual_exposure
  const expSeconds = status?.camera?.controls.find((c) => c.id === 'exposure_us')?.value
  const quick = !!status?.camera && status.capture.state === 'idle' && !status.capture.paused && !status.capture.stopping && !noQuick
  const [qerr, setQerr] = useState('')
  const quickCall = (path: string, body?: unknown) => { setQerr(''); api('POST', path, body).catch((e: Error) => setQerr(e.message)) }
  // Still mode, Save (#675): the answer says which file; the button then rests until a new exposure exists
  const [saveNote, setSaveNote] = useState<{ name: string; already: boolean } | null>(null)
  const [pictureSaved, setPictureSaved] = useState(false)
  useEffect(() => { if (!saveNote) return; const h = window.setTimeout(() => setSaveNote(null), 6000); return () => window.clearTimeout(h) }, [saveNote])
  useEffect(() => { if (exposing || !longExpose) setPictureSaved(false) }, [exposing, longExpose])
  const savePicture = () => {
    setQerr('')
    api<{ saved?: boolean; already_saved?: boolean; name?: string }>('POST', '/capture/last-exposure', { format: 'fits' })
      .then((r) => { if ((r?.saved || r?.already_saved) && r.name) { setSaveNote({ name: r.name, already: !!r.already_saved }); setPictureSaved(true) } })
      .catch((e: Error) => setQerr(e.message))
  }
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
  const shownChips = chips.filter((x) => x.fixed || !gone.includes(x.key))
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
  const warming = !!status?.camera?.cooler?.warmup // ADR 0099: no recording starts while the cooler is being warmed
  const narrow = useNarrow()
  const mountMoving = usePhoneLandscape() && (!!status?.goto || !!status?.mount?.slewing)
  const keep = quick ? keepText(status!, storage) : null
  const sendWhy = status ? sendReason(status) : null
  // the notes chip is as serious as its most serious note and leads with the key words ("Clock off 3 min"), not with a count
  const noteLevel: 'warn' | 'info' = notes.some((n) => n.level === 'warn') ? 'warn' : 'info'
  const noteLabel = notes.length === 1 ? notes[0].short : `${notes.length} notes: ${notes.map((n) => n.word).join(', ')}`
  return (
    <div className="strip">
      <span className="sr-only" role="status" aria-live="polite">{alerts}</span>
      {(!!status?.camera || shownChips.length > 0) && (shownChips.length > 0 || showNotes || !!saveNote) && (
        <div className="chips-wrap">
          <ul className="chips" aria-label={tx('statusstrip.warnings_and_notes')}>
            {saveNote && (
              <li className="chip-item">
                <span className="chip ok save-chip" role="status" data-testid="save-chip">
                  <ToneIcon tone="ok" />
                  <span className="cl">{saveNote.already ? tx('statusstrip.already_saved_name', { name: saveNote.name }) : tx('statusstrip.saved_name', { name: saveNote.name })}</span>
                </span>
              </li>
            )}
            {shownChips.map((x) => (
              <li key={x.key} className="chip-item">
                <button type="button" className={tx('statusstrip.chip_tone_key', { tone: x.tone, key: x.key })} title={x.title} onClick={() => x.action === 'pointing' ? void api('POST', '/mount/pointing-offset', { learn: true }).catch((e) => reportError(e, tx('statusstrip.remembering_where_the_object_is'))) : x.settings ? openSettings(x.settings) : goto(x.tab)}>
                  <ToneIcon tone={x.tone} />
                  {x.value && <span className="cv">{x.value}</span>}
                  <span className="cl">{x.label}</span>
                </button>
                {!x.fixed && <button type="button" className="chip-x" aria-label={tx('statusstrip.hide_the_key_chip', { key: x.key.replace(/_/g, ' ') })} title={tx('statusstrip.discard_this_it_comes_back')} onClick={() => discard(x.key)}>×</button>}
              </li>
            ))}
            {showNotes && (
              <li ref={box as React.RefObject<HTMLLIElement>} className="chip-item">
                <button ref={noteBtn} type="button" className={tx('statusstrip.chip_notelevel_notes', { noteLevel })} aria-expanded={sheet} aria-controls="notes-sheet" onClick={() => setSheet(!sheet)}>
                  <ToneIcon tone={noteLevel} />
                  <span className="cl">{noteLabel}</span>
                </button>
                <button type="button" className="chip-x" aria-label={tx('statusstrip.hide_the_notes_chip')} title={tx('statusstrip.discard_a_new_note_brings')} onClick={() => discard(noteSig)}>×</button>
                {sheet && notes.length > 0 && (
            <div className="notes-sheet" id="notes-sheet" role="region" aria-label={tx('statusstrip.notes')}>
              <ul>
                {notes.map((n) => (
                  <li key={n.key}>
                    <p>{n.text}</p>
                    <div className="btnrow tight wrap">
                      {n.send && !clockOpen && <button type="button" className="small" disabled={sending || !!sendWhy} aria-describedby={sendWhy ? 'notes-send-why' : undefined} onClick={() => { setSending(true); api('POST', '/mount/sync-site-time').catch((e) => reportError(e, tx('statusstrip.sending_the_site_and_time'))).finally(() => setSending(false)) }}>{sending ? tx('statusstrip.sending') : tx('statusstrip.send_now')}</button>}
                      {n.focus && n.tab && !(n.send && clockOpen) && <button type="button" className="small" onClick={() => { setSheet(false); goto(n.tab!, n.focus) }}>{n.focus ? tx('statusstrip.show_on_tablabel', { tabLabel: n.tabLabel }) : tx('statusstrip.open_tablabel', { tabLabel: n.tabLabel })}</button>}
                    </div>
                    {n.send && clockOpen && <p className="hint-text">{tx('statusstrip.send_the_site_and_time')}</p>}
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
      {mountMoving && (
        <button type="button" className="danger mount-stop" data-testid="strip-mount-stop" onClick={() => api('POST', '/mount/stop').catch((e) => reportError(e, tx('aimtab.stop')))}>{tx('aimtab.stop')}</button>
      )}
      {quick && keep && !mountMoving && (
        <div className="quick" role="group" aria-label={tx('statusstrip.quick_capture')}>
          <ModeSwitch status={status} />
          {longExpose ? (
            <button type="button" className="quick-rec" disabled={exposing || calibrating} title={tx('statusstrip.one_picture_at_the_current')} onClick={() => { setPictureSaved(false); quickCall('/camera/expose') }}>
              <RecordGlyph fraction={expProgress ? expProgress.into / expProgress.total : null} />
              <span className="qr-text">
                <span className="qr-main">{exposing ? tx('statusstrip.exposing') : tx('statusstrip.expose')} <span className="muted">{expSeconds != null ? (expSeconds >= 1e6 ? `${(expSeconds / 1e6).toFixed(expSeconds < 1e7 ? 1 : 0)} s` : tx('statusstrip.expseconds_ms', { expSeconds: (expSeconds / 1000).toFixed(0) })) : ''}</span></span>
                <span className="qr-keep">{tx('statusstrip.shown_here_not_saved_save')}</span>
              </span>
            </button>
          ) : (
          <button type="button" title={tx('statusstrip.start_value_value2_text', { value: recipeLabel(savedRecipe()), value2: quickSize(savedRecipe()), text: keep.text })} className={`quick-rec ${keep.warn && !calibrating ? 'warn' : ''}${warming ? ' warming' : ''}`} disabled={calibrating || collimating || warming} aria-describedby={calibrating || collimating || warming ? 'start-why' : undefined} onClick={startQuick}>
            <RecordGlyph />
            <span className="qr-text">
              <span className="qr-main">{tx('statusstrip.start')}{' '}<span className="muted">{narrow && quickSize(savedRecipe()) ? quickSize(savedRecipe()).trim() : `${recipeLabel(savedRecipe())}${quickSize(savedRecipe())}`}</span></span>
              <span className="qr-keep" id={calibrating || collimating || warming ? 'start-why' : undefined}>{collimating ? tx('collimation.start_off') : warming ? tx('statusstrip.cancel_warmup_first') : calibrating ? tx('statusstrip.calibrating_the_mount_is_moving') : keep.text}</span>
            </span>
          </button>
          )}
          {!longExpose && <button type="button" data-testid="quick-snap" onClick={() => quickCall('/capture/single', {})}>{tx('statusstrip.snap')}</button>}
          {longExpose && <button type="button" disabled={exposing || pictureSaved} title={tx('statusstrip.save_the_picture_of_the')} aria-describedby={pictureSaved ? 'save-why' : undefined} onClick={savePicture}>{tx('statusstrip.save')}{pictureSaved && <span className="qr-keep gate-why" id="save-why">{tx('statusstrip.this_picture_is_saved_expose')}</span>}</button>}
        </div>
      )}
      {status?.flip_ask && <FlipAskBar status={status} />}
      {c && !status?.flip_ask && <RecBar status={status!} onStop={onStop} />}
    </div>
  )
}

/** A screen with room for the longer recording line (not a phone). */
const wideQuery = () => window.matchMedia('(min-width: 900px)')
function useWide() {
  return useSyncExternalStore((l) => { const q = wideQuery(); q.addEventListener('change', l); return () => q.removeEventListener('change', l) }, () => wideQuery().matches)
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

/** The inline question before a stop: Keep recording is the default focus. Nothing already recorded is lost. (Ending a PAUSED recording asks nothing: it loses nothing and the bar's button ends it at once.) Used by the bar and by Hide controls. */
export function StopAsk({ onKeep, onConfirm }: { status?: Status; onKeep: () => void; onConfirm: () => void }) {
  const title = tx('statusstrip.stop_recording')
  return (
    <div className="recbar confirm" role="alertdialog" aria-label={title}>
      <span className="t2">
        <b>{title}</b>
        <small>{tx('statusstrip.stop_ask_sub')}</small>
      </span>
      <button type="button" className="quick-rec" autoFocus aria-label={tx('statusstrip.keep_recording')} onClick={onKeep}>{tx('statusstrip.keep')}</button>
      <button type="button" className="danger" onClick={onConfirm}>{named(tx('statusstrip.stop'))}</button>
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
  if (asking) return <div className="fullrec-ask"><StopAsk onKeep={() => setAsking(false)} onConfirm={() => { setAsking(false); onStop() }} /></div>
  return (
    <button type="button" className="fullrec" onClick={() => (stopAsks(status) ? setAsking(true) : onStop())}><ToneIcon tone="rec" size={12} /> {c.state === 'flushing' ? tx('statusstrip.saving') : tx('statusstrip.recording')}{c.total ? ` ${c.done}/${c.total}` : ` ${c.done}`}{' '}{tx('statusstrip.stop_2')}</button>
  )
}

/**
 * The recording bar, under the picture on every tab: the ring is Stop (it asks first, on the bar itself, and goes back to running after 8 s),
 * Pause and Resume sit beside it. While a stop is being carried out (the buffer is still writing, stacks are still queued) it says what it waits for.
 */
function RecBar({ status, onStop }: { status: Status; onStop: () => void }) {
  const c = status.capture
  const wide = useWide()
  const [asking, setAsking] = useState(false)
  const [fullOpen, setFullOpen] = useState(false)
  useAskTimeout(asking, () => setAsking(false))
  const stopping = c.stopping ?? null
  const running = ['single', 'sequence', 'bursts', 'flats'].includes(c.state)
  useEffect(() => { if (!running && !c.paused) setAsking(false) }, [running, c.paused])
  const pause = () => { api('POST', '/capture/pause').catch((e) => reportError(e, tx('statusstrip.pause'))) }

  if (asking) return <StopAsk onKeep={() => setAsking(false)} onConfirm={() => { setAsking(false); onStop() }} />
  const rp = c.resume_pending
  if (rp && !running && !stopping && c.state !== 'flushing') {
    return (
      <div className="recbar paused" role="status">
        <span className="t2"><b>{resumeText(rp)}</b><small>{rp.after === 'camera_drop' ? tx('statusstrip.the_camera_dropped') : tx('statusstrip.the_app_restarted')}{' '}{tx('statusstrip.burst_burst', { burst: rp.burst })}{rp.bursts_total ? tx('statusstrip.of_bursts_total', { bursts_total: rp.bursts_total }) : ''}{tx('statusstrip.same_name')}</small></span>
        <button type="button" onClick={() => api('POST', '/capture/resume-pending/cancel').catch((e) => reportError(e, tx('statusstrip.cancel')))}>{tx('statusstrip.cancel')}</button>
      </div>
    )
  }
  if (!running && !stopping && c.state !== 'flushing' && c.paused) return <PausedBar status={status} onStop={onStop} />
  if (!running && !stopping && c.state !== 'flushing') return null
  const drain = drainOf(status)
  if (drain) {
    const lead = drain.stopping ? tx('statusstrip.stopping') : tx('statusstrip.saving_2')
    let line: string
    let sub: string
    if (drain.kind === 'writing') {
      line = `${lead}writing ${drain.frames} frame${drain.frames === 1 ? '' : 's'}`
      sub = tx('statusstrip.finishing_the_files_nothing_is')
    } else if (drain.kind === 'stacking') {
      // a stack from memory is running: say so, with what is left when the stacker can estimate it (the drive is not safe to unplug before the stack is saved)
      const what = drain.stopping ? tx('statusstrip.stacking_n_bursts_lower', { count: drain.bursts }) : drain.burst != null ? tx('statusstrip.stacking_burst_burst_from_memory', { burst: drain.burst }) : tx('statusstrip.stacking_n_bursts_from_memory', { count: drain.bursts })
      line = `${drain.stopping ? lead : ''}${what}${drain.left ? ` · ${drain.left}` : ''}`
      sub = drain.stopping ? tx('statusstrip.the_video_is_written_no_2') : tx('statusstrip.the_video_is_written_nothing')
    } else {
      line = tx('statusstrip.lead_finishing_the_files', { lead })
      sub = tx('statusstrip.nothing_is_queued_nothing_is')
    }
    return (
      <div className="recbar stopping" role="status">
        <span className="rec-stop" aria-hidden="true"><RecordGlyph stop fraction={null} pulse /></span>
        <span className="t2"><b>{line}</b><small>{sub}</small></span>
      </div>
    )
  }
  const confirms = stopAsks(status)
  const fraction = planFraction(c)
  const { main, rest } = recLines(status, wide)
  const full = rest ? `${main} · ${rest}` : main
  return (
    <div className="recbar">
      <button type="button" className="rec-stop" aria-label={tx('statusstrip.stop')} onClick={() => (confirms ? setAsking(true) : onStop())}><RecordGlyph stop fraction={fraction} pulse /></button>
      <button type="button" className="t2 t2-tap t2-full" data-testid="rec-lines" title={full} aria-expanded={fullOpen} aria-label={tx('statusstrip.rec_details')} onClick={() => setFullOpen(!fullOpen)}>
        <b data-testid="rec-main">{main}</b>
        {rest && <small data-testid="rec-rest">{rest}</small>}
      </button>
      {fullOpen && <div className="rec-why" role="note" data-testid="rec-full">{full}</div>}
      {c.until_stopped && <span className="rec-prog endless" aria-hidden="true" />}
      {c.total != null && <progress className="rec-prog" max={c.total} value={c.done} aria-label={tx('statusstrip.frames_captured')} />}
      {['sequence', 'bursts'].includes(c.state) && <button type="button" onClick={pause}>{tx('statusstrip.pause')}</button>}
    </div>
  )
}

/**
 * What the recording bar says NOW, in two lines (the strip stays 58 px). The first line is what is happening: a frame of burst N while one is
 * recorded, "burst N done, next in S s" while the series waits for the next one (the frame count of the burst that just ended is not shown there,
 * it read as if the whole job were done). The second line carries the rest, most useful first, so a bar too narrow for it loses the end, which matters least:
 * the stacker, when the recording ends, what happens then.
 */
function recLines(status: Status, wide: boolean): { main: string; rest: string } {
  const c = status.capture
  if (c.until_stopped) {
    const cam = status.camera
    const size = fileSize(c.done * ((cam ? cam.width * cam.height * (cam.bits / 8) : 0) + 8))
    const frames = fmtNumber(c.done)
    const time = tx('untilstop.bar_recording', { time: clockText(c.running_s ?? 0) })
    const left = c.space_left_s
    const low = !!roomTone(left)
    const full = left != null ? tx(low ? 'untilstop.bar_full_in' : 'untilstop.bar_left', { span: spanText(left) }) : ''
    const tail = low ? full : tx('untilstop.until_you_press_stop_lower')
    return wide
      ? { main: tx('untilstop.bar_wide', { recording: time, frames }), rest: [tx('untilstop.bar_in_one_file', { size }), full, tx('untilstop.until_you_press_stop_lower')].filter(Boolean).join(' · ') }
      : { main: time, rest: [tx('untilstop.bar_frames', { frames }), size, tail].join(' · ') }
  }
  const between = c.next_in_s != null
  const nextIn = c.next_in_s != null ? c.next_in_s.toFixed(0) : ''
  let main: string
  const extra: string[] = []
  if (c.burst != null && between) {
    main = c.bursts_total ? tx('statusstrip.rec_burst_done_next', { burst: c.burst, total: c.bursts_total, next_in_s: nextIn }) : tx('statusstrip.rec_burst_n_done_next', { burst: c.burst, next_in_s: nextIn })
  } else if (c.burst != null && c.state === 'bursts') {
    const withTotal = c.total != null
    main = c.bursts_total
      ? tx(withTotal ? 'statusstrip.rec_burst_frame' : 'statusstrip.rec_burst_frame_open', { burst: c.burst, total: c.bursts_total, done: c.done, frames: c.total ?? 0 })
      : tx(withTotal ? 'statusstrip.rec_burst_n_frame' : 'statusstrip.rec_burst_n_frame_open', { burst: c.burst, done: c.done, frames: c.total ?? 0 })
  } else {
    main = `${c.state === 'flats' ? tx('statusstrip.flats') : tx('statusstrip.recording')} ${c.done}${c.total != null ? `/${c.total}` : ''}`
    // a plain recording is burst 1 of 1: nothing to say; a flat series or a long run keeps its burst number
    if (c.burst != null && c.bursts_total !== 1) extra.push(c.bursts_total ? tx('statusstrip.burst_of_total', { burst: c.burst, total: c.bursts_total }) : tx('statusstrip.burst_n', { burst: c.burst }))
    if (between) extra.push(tx('statusstrip.rec_next_in', { next_in_s: nextIn }))
  }
  const n = status.after_burst?.stacking ?? 0
  if (n > 0) {
    const left = stackLeftText(status.after_burst?.stack_left_s)
    extra.unshift(n === 1 ? (left ? tx('statusstrip.rec_stacking_left', { left }) : tx('statusstrip.rec_stacking')) : left ? tx('statusstrip.rec_stacking_n_left', { count: n, left }) : tx('statusstrip.rec_stacking_n', { count: n }))
  }
  if (c.achieved_interval_s != null) extra.push(tx('statusstrip.rec_every', { s: Math.round(c.achieved_interval_s) }))
  if (c.eta_s != null && c.eta_s > 0) extra.push(tx('statusstrip.rec_ends', { eta_s: endsText(c.eta_s) }))
  const after = afterText(status).replace(/^ · /, '')
  if (after) extra.push(after)
  if (c.resumes) extra.push(tx('statusstrip.rec_resumed', { resumes: c.resumes }))
  return { main, rest: extra.join(' · ') }
}

/** The flip's question in the strip, on every tab (decision 17): how far off, the countdown to the flip going on by itself, and the two answers. Full text on Aim. */
function FlipAskBar({ status }: { status: Status }) {
  const ask = status.flip_ask!
  const answer = (a: string) => api('PUT', '/mount/flip/answer', { answer: a }).catch((e) => reportError(e, tx('statusstrip.flip_question')))
  return (
    <div className="recbar paused flip-ask" role="alert" data-testid="strip-flip-ask">
      <span className="t2">
        <b>{tx('statusstrip.flip_off_framing', { px: Math.round(ask.px) })}</b>
        <small data-testid="strip-flip-countdown">{tx('statusstrip.flip_resumes_in', { seconds: Math.ceil(ask.remaining_s) })}</small>
      </span>
      <progress className="rec-prog" max={60} value={Math.max(0, 60 - ask.remaining_s)} aria-label={tx('statusstrip.flip_countdown')} />
      <button type="button" data-testid="strip-flip-recentre" onClick={() => void answer('recentre')}>{tx('fliptimeline.ask_recentre')}</button>
      <button type="button" className="quick-rec" data-testid="strip-flip-resume" onClick={() => void answer('resume')}>{tx('statusstrip.resume')}</button>
    </div>
  )
}

/** A recording that is paused (by you, or for the meridian flip): the strip keeps its height; why it is paused is behind a tap on the text (ADR 0078, section 3). */
function PausedBar({ status, onStop }: { status: Status; onStop: () => void }) {
  const c = status.capture
  const [why, setWhy] = useState(false)
  const byYou = c.paused_reason === 'paused by you'
  const forFlip = c.paused_reason === 'paused for the meridian flip'
  const forRefocus = c.paused_reason === 'paused for refocus'
  const burst = c.burst != null ? (c.bursts_total ? `${c.burst}/${c.bursts_total}` : String(c.burst)) : ''
  const needs = forFlip && !!status.flip_help
  const title = needs ? tx('statusstrip.paused_flip_needs_title') : forRefocus ? tx('statusstrip.paused_refocus_title') : forFlip ? tx('statusstrip.paused_flip_title') : burst ? tx('statusstrip.paused_burst', { burst }) : tx('statusstrip.paused')
  const sub = needs ? (burst ? tx('statusstrip.paused_flip_needs_sub', { burst }) : tx('statusstrip.paused_flip_needs_sub_nb')) : forRefocus ? (burst ? tx('statusstrip.paused_refocus_sub', { burst }) : tx('statusstrip.paused_refocus_sub_nb')) : forFlip ? (burst ? tx('statusstrip.paused_flip_sub', { burst }) : tx('statusstrip.paused_flip_sub_nb')) : byYou ? tx('statusstrip.paused_by_you_sub') : (c.paused_reason ?? '')
  const reason = forRefocus ? tx('statusstrip.paused_refocus_why') : forFlip ? tx('statusstrip.paused_flip_why') : byYou ? tx('statusstrip.paused_by_you_why') : (c.paused_reason ?? '')
  return (
    <div className="recbar paused" role="status">
      <button type="button" className="t2 t2-tap" aria-expanded={why} aria-label={tx('statusstrip.paused_why_button', { title })} onClick={() => setWhy(!why)}>
        <b>{title}</b><small>{sub}</small>
      </button>
      {why && <div className="rec-why" role="note">{reason}</div>}
      {byYou && <button type="button" className="quick-rec" onClick={() => api('POST', '/capture/resume').catch((e) => reportError(e, tx('statusstrip.resume')))}>{tx('statusstrip.resume')}</button>}
      <button type="button" aria-label={tx('statusstrip.end_recording')} onClick={onStop}>{tx('statusstrip.end')}</button>
    </div>
  )
}
