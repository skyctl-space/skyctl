import { ReactNode, useEffect, useState } from 'react'
import { PowerOffControl } from './PowerOffControl'
import { api, Status } from '../api'
import { AfterBurst } from './AfterBurst'
import { Empty, endsText, Field, Section, Segmented, Switch, useAction } from './ui'
import { StorageLine, useStorage } from './Storage'
import { Modal } from './Modal'
import { AFTER_MODE_NAME } from '../vocab'
import { FileManagerButton } from './FileManager'
import { ProminencePair } from './ProminencePair'
import { LaneEditor, parseLanes, PRESETS } from './BracketLanes'
import { FilterPick } from './FilterPick'
import { useSetting } from '../settings'
import { profileOf, why } from '../profile'
import { setPlanProblem } from '../messages'
import { bufferFrames } from '../buffer'

const gb = (b: number) => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${(b / 1e6).toFixed(0)} MB`)

/** Step 4: record. One recording form: what to record (plain, with a prominence lane, or HDR lanes), then how much and how often. */
export function RecordTab({ status, goto, openFiles, toCamera }: { status: Status | null; goto: (t: 'more', focus: string) => void; openFiles: (path?: string) => void; toCamera: () => void }) {
  const [name, setName] = useSetting('capture.name', '')
  const [kind, setKind] = useSetting<'plain' | 'prominence' | 'hdr'>('capture.kind', 'plain')
  const [format, setFormat] = useSetting<'ser' | 'png' | 'fits'>('capture.format', 'ser')
  const [onFull, setOnFull] = useSetting<'wait' | 'drop'>('capture.on_full', 'wait')
  const [frames, setFrames] = useSetting('capture.frames', '100')
  const [seconds, setSeconds] = useSetting('capture.seconds', '')
  const [every, setEvery] = useSetting('capture.every', '')
  const [repeats, setRepeats] = useSetting('capture.bursts', '')
  const [factor, setFactor] = useSetting('capture.promvid_factor', '8')
  const [mask, setMask] = useSetting('capture.promvid_mask', false)
  const [home, setHome] = useSetting('capture.home_when_done', false)
  const [filter, setFilter] = useSetting('capture.filter', '')
  const [lanesJson, setLanesJson] = useSetting('capture.lanes', JSON.stringify(PRESETS['Partial phase']))
  const { err, run } = useAction()
  const [sheet, setSheet] = useState<SheetId | null>(null)
  const { data: storage } = useStorage()
  const c = status?.capture
  const cam = status?.camera
  const busy = !!c && (c.state !== 'idle' || !!c.paused || !!c.stopping)
  const n = (s: string) => (s.trim() === '' ? undefined : parseFloat(s))
  const nm = name.trim() || undefined

  const busyNow = !!status && status.capture.state !== 'idle'
  useEffect(() => { if (busyNow) setSheet(null) }, [busyNow])
  if (!cam || !status || !c) return <Empty>Open the camera first, then record here.<div className="btnrow"><button type="button" className="primary grow" onClick={toCamera}>Open the camera (Camera tab)</button></div></Empty>

  const lanes = parseLanes(lanesJson)
  const exp = cam.controls.find((x) => x.id === 'exposure_us')?.value
  const lanesMode = kind !== 'plain'
  const repeating = every.trim() !== ''

  // planning aid: how big is one recording, does it fit in the RAM buffer, is the disk likely to keep up?
  const frameBytes = cam.width * cam.height * (cam.bits / 8)
  const nFrames = kind === 'hdr' ? Math.max(...lanes.map((l) => parseInt(l.frames, 10) || 0)) : (n(frames) ?? (n(seconds) && cam.fps ? n(seconds)! * cam.fps : 0))
  const burstBytes = nFrames * frameBytes
  // the RAM buffer a recording started now gets: the one the server sized for the running recording, or (idle) the same rule as the server's
  // `plan_buffer` (memory.rs): the setting, grown to two bursts when the burst is stacked from memory, never over what the free memory allows
  const bufFrames = bufferFrames({ running: c.state !== 'idle', actual: c.buffer_capacity, frameBytes, settingMb: c.buffer_mb ?? 1024, stacks: !!status.after_burst && status.after_burst.mode !== 'video', burstFrames: nFrames, ceilingMb: status.memory?.buffer_ceiling_mb ?? null })
  const burstSecs = cam.fps ? nFrames / cam.fps : 0
  const every_s = n(every) ?? 0
  // writing at the camera's speed against what the drive sustains: how long the RAM buffer lasts (only said when this recording is longer than that)
  const needMBs = frameBytes && cam.fps ? (frameBytes * cam.fps) / 1e6 : 0
  const driveMBs = c.drive_mb_s ?? 0
  const secsToFull = driveMBs > 0 && needMBs > driveMBs ? (bufFrames * frameBytes) / ((needMBs - driveMBs) * 1e6) : 0
  const fullSpeedLimit = secsToFull > 0 && burstSecs > secsToFull ? { need: needMBs, drive: driveMBs, secs: secsToFull, fps: (driveMBs * 1e6) / frameBytes } : null

  // when will it end? Needs a known count of repeats or cycles (or a single recording)
  const fps = cam.fps > 0 ? cam.fps : 30
  const laneSecs = (l: { exposure_ms?: string; frames?: string; seconds?: string }, expUs: number) => {
    const sec = parseFloat(l.seconds ?? '')
    if (sec > 0) return sec
    const fr = parseInt(l.frames ?? '', 10) || 0
    return (fr + 2) * Math.max(expUs / 1e6, 1 / fps) // two frames after each exposure change are thrown away
  }
  const reps = n(repeats)
  let planSecs = 0
  if (kind === 'plain') {
    if (burstSecs > 0) planSecs = repeating ? (reps ? (reps - 1) * Math.max(every_s, burstSecs) + burstSecs : 0) : burstSecs
  } else {
    const specs = kind === 'hdr'
      ? lanes.map((l) => ({ us: (parseFloat(l.exposure_ms) || 0) * 1000, frames: l.frames }))
      : [{ us: exp ?? 0, frames: frames }, { us: (exp ?? 0) * (parseFloat(factor) || 8), frames: frames }]
    const cycle = specs.reduce((a, l) => a + laneSecs({ frames: l.frames, seconds }, l.us), 0)
    if (cycle > 0 && reps) planSecs = (reps - 1) * Math.max(every_s, cycle) + cycle
  }

  // the one problem the plan line names (the rest is a message in the status bar): the drive cannot keep up, or a burst is bigger than the RAM buffer
  // a drive too slow is a message in the status bar (plan.slow_drive); the plan line only says so shortly
  const problem = fullSpeedLimit ? 'Drive is slow: see the status bar.' : bufFrames > 0 && nFrames > bufFrames ? `Larger than the RAM buffer (${bufFrames} frames).` : ''

  // the plain words for each decision: the summary card and the rows say them, the sheets change them
  const lanesPerCycle = kind === 'hdr' ? lanes.length : 2
  const perBurst = kind === 'hdr' ? `${lanes.length} lanes` : n(frames) == null && n(seconds) ? `${seconds.trim()} s` : `${frames.trim() || '0'} frames${kind === 'prominence' ? ' per lane' : ''}`
  const howOften = lanesMode
    ? `${every.trim() ? `a cycle every ${every.trim()} s` : 'cycles back to back'}, ${reps ? `${reps} cycles` : 'until stopped'}`
    : repeating ? `every ${every.trim()} s, ${reps ? `${reps} times` : 'until stopped'}` : 'once'
  const kindName = kind === 'plain' ? 'Sequence' : kind === 'prominence' ? '+ Prominence' : `HDR lanes (${lanes.length})`
  const laneFilters = [...new Set(lanes.map((l) => l.filter?.trim()).filter(Boolean))].join(' / ')
  const filterText = kind === 'hdr' ? laneFilters : filter.trim()
  const afterName = status.after_burst ? AFTER_MODE_NAME[status.after_burst.mode] : '—'
  const drive = storage?.current
  const open = (id: SheetId) => () => setSheet(id)
  void lanesPerCycle

  return (
    <>
      <PlanSignal slowDriveSecs={fullSpeedLimit ? fullSpeedLimit.secs : null} />
      {busy && <div className="locked-line" role="status">Locked while recording. These settings apply to the next recording.</div>}
      <fieldset className="locked" disabled={busy}>
      <Section title="Record" error={err}>
        {nFrames > 0 && (
          <div className="rec-summary plan">
            <div><span className="muted">Start will record:</span> <b>{perBurst}, {howOften}</b></div>
            <div className="hint-text">
              {planSecs > 0 ? <><b>Ends {endsText(planSecs)}</b> if started now · </> : null}{lanesMode ? 'Largest lane' : 'Each burst'}: {gb(burstBytes)}{burstSecs ? `, ≈ ${burstSecs.toFixed(1)} s at ${cam.fps.toFixed(0)} fps` : ''}
              {problem && <> <span className="plan-warn">{problem}</span></>}
            </div>
          </div>
        )}
        <ul className="rec-rows" aria-label="Recording setup">
          <Row title="What to record" value={`${kindName}${nm ? ` · ${nm}` : ''}${filterText ? ` · ${filterText}` : ''}`} tour="row-what" onClick={open('what')} />
          <Row title="How much and how often" value={`${perBurst} · ${howOften}`} tour="row-amount" onClick={open('amount')} />
          <Row title="After each burst" value={afterName} tour="after-burst" onClick={open('after')} />
          <Row title="Saving to" value={drive ? (drive.available ? `${drive.label} · ${drive.free != null ? `${(drive.free / 1e9).toFixed(drive.free >= 1e10 ? 0 : 1)} GB free` : ''}` : `${drive.label} · not available`) : '…'} tag={drive?.link_mbps != null && drive.link_mbps >= 5000 ? 'USB 3' : drive?.link_mbps != null ? 'USB 2' : undefined} onClick={open('saving')} />
          <Row title="Advanced" value={`${format === 'ser' ? 'SER' : format.toUpperCase()} · ${onFull === 'wait' ? 'never lose frames' : 'keep camera speed'}${home ? ' · mount goes home' : ''}${status.power_off ? ' · Pi powers off' : ''}`} onClick={open('advanced')} />
          <Row title="Single frame, prominence pair" value="Stills" onClick={open('stills')} />
        </ul>
        <PowerOffControl status={status} home={home} setHome={setHome} />
      </Section>
      </fieldset>
      <FileManagerButton status={status} onOpen={openFiles} />
      {sheet === 'what' && (
        <Sheet title="What to record" onClose={() => setSheet(null)}>
          <Segmented label="What to record" value={kind} onChange={setKind} options={[{ id: 'plain', label: 'Sequence' }, { id: 'prominence', label: '+ Prominence', off: why(profileOf(status), 'prominence') }, { id: 'hdr', label: 'HDR lanes', off: why(profileOf(status), 'lanes') }]} />
          <Field label="Name (optional)">{(id) => <input id={id} value={name} onChange={(e) => setName(e.target.value)} placeholder="e.g. AR3842" />}</Field>
          {kind !== 'hdr' && <FilterPick status={status} label="Filter" value={filter} onChange={setFilter} />}
          {kind === 'hdr' && <LaneEditor lanes={lanes} status={status} onChange={(l) => setLanesJson(JSON.stringify(l))} />}
          {kind === 'prominence' && (
            <>
              <Field label="Prominence exposure (times the disc exposure)">{(id) => <input id={id} inputMode="decimal" value={factor} onChange={(e) => setFactor(e.target.value)} />}</Field>
              <Switch label="Save the disc position with every prominence frame" checked={mask} onChange={setMask} />
            </>
          )}
        </Sheet>
      )}
      {sheet === 'amount' && (
        <Sheet title="How much and how often" onClose={() => setSheet(null)}>
          {kind !== 'hdr' && (
            <div className="grid2">
              <Field label={kind === 'prominence' ? 'Frames per lane' : 'Frames'}>{(id) => <input id={id} inputMode="numeric" value={frames} onChange={(e) => setFrames(e.target.value)} />}</Field>
              <Field label="or seconds">{(id) => <input id={id} inputMode="decimal" value={seconds} onChange={(e) => setSeconds(e.target.value)} placeholder="stop after…" />}</Field>
            </div>
          )}
          <div className="grid2">
            <Field label={lanesMode ? 'Repeat a cycle every (s)' : 'Repeat every (s)'}>{(id) => <input id={id} inputMode="decimal" value={every} onChange={(e) => setEvery(e.target.value)} placeholder={lanesMode ? 'back to back' : 'once only'} />}</Field>
            {(repeating || lanesMode) && <Field label={lanesMode ? 'Number of cycles' : 'Number of repeats'}>{(id) => <input id={id} inputMode="numeric" value={repeats} onChange={(e) => setRepeats(e.target.value)} placeholder="until stopped" />}</Field>}
          </div>
          {nFrames > 0 && <p className="hint-text">{lanesMode ? 'Largest lane' : repeating ? 'Each repeat' : 'This recording'}: ≈ {Math.round(nFrames)} frames, {gb(burstBytes)}.{planSecs > 0 ? <> <b>Ends {endsText(planSecs)}</b> if started now.</> : (repeating || lanesMode) && !reps ? ' Runs until you stop it.' : ''}{problem && <> <span className="plan-warn">{problem}</span></>}</p>}
        </Sheet>
      )}
      {sheet === 'after' && (
        <Sheet title="After each burst" onClose={() => setSheet(null)}>
          <AfterBurst bare status={status} nFrames={nFrames} frameBytes={frameBytes} burstSecs={burstSecs} everySecs={every_s} bufFrames={bufFrames} onMoreStacking={() => { setSheet(null); goto('more', 'stacking') }} />
        </Sheet>
      )}
      {sheet === 'saving' && (
        <Sheet title="Saving to" onClose={() => setSheet(null)}>
          <StorageLine status={status} onChange={() => { setSheet(null); goto('more', 'storage') }} />
        </Sheet>
      )}
      {sheet === 'advanced' && (
        <Sheet title="Advanced" onClose={() => setSheet(null)}>
          <Segmented label="File format" value={format} onChange={setFormat} options={lanesMode ? [{ id: 'ser', label: 'SER video' }, { id: 'fits', label: 'FITS' }] : [{ id: 'ser', label: 'SER video' }, { id: 'png', label: 'PNG' }, { id: 'fits', label: 'FITS' }]} />
          <Segmented label="If the storage cannot keep up" value={onFull} onChange={setOnFull} options={[{ id: 'wait', label: 'Never lose frames' }, { id: 'drop', label: 'Keep camera speed' }]} />
        </Sheet>
      )}
      {sheet === 'stills' && (
        <Sheet title="Single frame, prominence pair" onClose={() => setSheet(null)}>
          <button type="button" className="wide" onClick={() => run(() => api('POST', '/capture/single', { name: nm }))}>Snap a single frame (PNG)</button>
          <ProminencePair status={status} />
        </Sheet>
      )}
    </>
  )
}

type SheetId = 'what' | 'amount' | 'after' | 'saving' | 'advanced' | 'stills'

/** One decision of the setup: its name, its value in plain words, and a tap that opens the sheet with only its fields. */
/** Tells the status bar about the drive problem of the plan while the Record tab is open (nothing is drawn). */
function PlanSignal({ slowDriveSecs }: { slowDriveSecs: number | null }) {
  useEffect(() => { setPlanProblem(slowDriveSecs == null ? null : { slowDriveSecs }) }, [slowDriveSecs])
  useEffect(() => () => setPlanProblem(null), [])
  return null
}

function Row({ title, value, tag, tour, onClick }: { title: string; value: string; tag?: string; tour?: string; onClick: () => void }) {
  return (
    <li>
      <button type="button" className="rec-row" data-tour={tour} onClick={onClick}>
        <span className="rr-t">{title}</span>
        <span className="rr-v">{tag && <b className="tag warn-text">{tag}</b>}{value}</span>
        <svg className="chev rr-chev" viewBox="0 0 12 12" width="14" height="14" aria-hidden="true"><path d="M4 2l4 4-4 4" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" /></svg>
      </button>
    </li>
  )
}

/** A bottom sheet on a phone, a centred panel on a wide screen: the existing Modal, with a Done button that stays in reach. */
function Sheet({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  return (
    <Modal title={title} onClose={onClose}>
      <div className="modal-view">
        <div className="modal-body">{children}</div>
        <div className="modal-foot"><button type="button" className="primary wide" onClick={onClose}>Done</button></div>
      </div>
    </Modal>
  )
}
