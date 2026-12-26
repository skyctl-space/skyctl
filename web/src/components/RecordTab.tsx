import { ReactNode, useEffect, useState } from 'react'
import { PowerOffControl } from './PowerOffControl'
import { api, Status } from '../api'
import { AfterBurst } from './AfterBurst'
import { LaneStacks } from './LaneStacks'
import { Empty, endsText, Field, Section, Segmented, Switch, useAction } from './ui'
import { StorageLine, useStorage } from './Storage'
import { Modal } from './Modal'
import { AFTER_MODE_NAME } from '../vocab'
import { FileManagerButton } from './FileManager'
import { ProminencePair } from './ProminencePair'
import { LaneEditor, parseLanes, PRESETS } from './BracketLanes'
import { FilterPick } from './FilterPick'
import { useSetting } from '../settings'
import { useLibrary } from './CalibrationModal'
import { useCalLine } from '../useCalLine'
import { rowValue } from '../calline'
import { profileOf, why } from '../profile'
import { setPlanProblem } from '../messages'
import { bufferFrames } from '../buffer'
import { FlipMark } from './FlipTimeline'
import { t as tx, rich, fmtNumber } from '../i18n'
import { recStats } from '../recstats'
import { clockText, fileSize, roomSeconds, roomTone, spanText, stopAfterOf, StopAfter } from '../untilStop'
import { formatTime } from '../timeofday'

const gb = (b: number) => (b >= 1e9 ? tx('recordtab.b_gb', { b: (b / 1e9).toFixed(1) }) : tx('recordtab.b_mb', { b: (b / 1e6).toFixed(0) }))

/** Step 4: record. One recording form: what to record (plain, with a prominence lane, or HDR lanes), then how much and how often. */
export function RecordTab({ status, goto, openFiles, toCamera, openCalibration }: { status: Status | null; goto: (t: 'more', focus: string) => void; openFiles: (path?: string) => void; toCamera: () => void; /** opens the Darks and flats sheet */ openCalibration: () => void }) {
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
  const [stopSaved, setStopAfter] = useSetting('capture.stop_after', '')
  const [lanesJson, setLanesJson] = useSetting('capture.lanes', JSON.stringify(PRESETS['Partial phase']))
  const { err, run } = useAction()
  const [sheet, setSheet] = useState<SheetId | null>(null)
  const { data: storage } = useStorage()
  const lib = useLibrary(status, !!status?.camera)
  const calLine = useCalLine(status, lib)
  const c = status?.capture
  const cam = status?.camera
  const busy = !!c && (c.state !== 'idle' || !!c.paused || !!c.stopping)
  const n = (s: string) => (s.trim() === '' ? undefined : parseFloat(s))
  const nm = name.trim() || undefined

  const busyNow = !!status && status.capture.state !== 'idle'
  useEffect(() => { if (busyNow) setSheet(null) }, [busyNow])
  if (!cam || !status || !c) return <Empty>{tx('recordtab.open_the_camera_first_then')}<div className="btnrow"><button type="button" className="primary grow" onClick={toCamera}>{tx('recordtab.open_the_camera_camera_tab')}</button></div></Empty>

  const lanes = parseLanes(lanesJson)
  const exp = cam.controls.find((x) => x.id === 'exposure_us')?.value
  const lanesMode = kind !== 'plain'
  const stopAfter = stopAfterOf(stopSaved, frames, seconds)
  // one SER video from Start until Stop (a plain recording only; a prominence or HDR recording then stops after frames as before)
  const until = kind === 'plain' && stopAfter === 'until'
  const bySeconds = stopAfter === 'seconds'
  const repeating = !until && every.trim() !== ''

  // planning aid: how big is one recording, does it fit in the RAM buffer, is the disk likely to keep up?
  const frameBytes = cam.width * cam.height * (cam.bits / 8)
  const nFrames = kind === 'hdr' ? Math.max(...lanes.map((l) => parseInt(l.frames, 10) || 0)) : until ? 0 : bySeconds ? (n(seconds) && cam.fps ? n(seconds)! * cam.fps : 0) : (n(frames) ?? 0)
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
  const fullSpeedLimit = secsToFull > 0 && (until || burstSecs > secsToFull) ? { need: needMBs, drive: driveMBs, secs: secsToFull, fps: (driveMBs * 1e6) / frameBytes } : null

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
    const cycle = specs.reduce((a, l) => a + laneSecs({ frames: l.frames, seconds: kind === 'prominence' && !bySeconds ? '' : seconds }, l.us), 0)
    if (cycle > 0 && reps) planSecs = (reps - 1) * Math.max(every_s, cycle) + cycle
  }

  // the one problem the plan line names (the rest is a message in the status bar): the drive cannot keep up, or a burst is bigger than the RAM buffer
  // a drive too slow is a message in the status bar (the slow-drive message); the plan line only says so shortly
  const problem = fullSpeedLimit ? tx('recordtab.drive_is_slow_see_the') : bufFrames > 0 && nFrames > bufFrames ? tx('recordtab.larger_than_the_ram_buffer', { bufFrames }) : ''

  // the plain words for each decision: the summary card and the rows say them, the sheets change them
  const lanesPerCycle = kind === 'hdr' ? lanes.length : 2
  const perBurst = kind === 'hdr' ? tx('recordtab.length_lanes', { length: lanes.length }) : until ? tx('untilstop.until_you_press_stop') : bySeconds ? `${seconds.trim() || '0'} s` : tx('recordtab.frames_frames_kind', { frames: frames.trim() || '0', kind: kind === 'prominence' ? tx('recordtab.per_lane') : '' })
  const howOften = lanesMode
    ? `${every.trim() ? tx('recordtab.a_cycle_every_every_s', { every: every.trim() }) : tx('recordtab.cycles_back_to_back')}, ${reps ? tx('recordtab.reps_cycles', { reps }) : tx('recordtab.until_stopped')}`
    : until ? tx('untilstop.one_file') : repeating ? `every ${every.trim()} s, ${reps ? tx('recordtab.reps_times', { reps }) : tx('recordtab.until_stopped')}` : 'once'
  const kindName = kind === 'plain' ? tx('recordtab.sequence') : kind === 'prominence' ? tx('recordtab.prominence') : tx('recordtab.hdr_lanes_length', { length: lanes.length })
  const laneFilters = [...new Set(lanes.map((l) => l.filter?.trim()).filter(Boolean))].join(' / ')
  const filterText = kind === 'hdr' ? laneFilters : filter.trim()
  const afterName = until ? tx('untilstop.after_row', { video: AFTER_MODE_NAME.video }) : status.after_burst ? AFTER_MODE_NAME[status.after_burst.mode] : '—'
  const fmt = until ? 'ser' : format
  const drive = storage?.current
  const open = (id: SheetId) => () => setSheet(id)
  // until Stop: how long the drive has room for, and the data rate that fills it
  const room = roomSeconds(drive, frameBytes, fps)
  const roomLine = until && room != null && drive ? tx('untilstop.room_line', { rate: needMBs.toFixed(0), span: spanText(room), drive: drive.label }) : ''
  void lanesPerCycle

  const rows = (
    <ul className="rec-rows" aria-label={tx('recordtab.recording_setup')}>
      <Row title={tx('recordtab.what_to_record')} value={`${kindName}${nm ? ` · ${nm}` : ''}${filterText ? ` · ${filterText}` : ''}`} tour="row-what" onClick={open('what')} />
      <Row title={tx('recordtab.how_much_and_how_often')} value={`${perBurst} · ${howOften}`} tour="row-amount" onClick={open('amount')} />
      <Row title={tx('calline.row_title')} value={rowValue(calLine.steps)} tour="row-calibration" onClick={openCalibration} />
      <Row dim={until} title={tx('recordtab.after_each_burst')} value={afterName} tour="after-burst" onClick={open('after')} />
      <Row title={tx('recordtab.saving_to')} value={drive ? (drive.available ? `${drive.label} · ${drive.free != null ? tx('recordtab.free_gb_free', { free: (drive.free / 1e9).toFixed(drive.free >= 1e10 ? 0 : 1) }) : ''}` : tx('recordtab.label_not_available', { label: drive.label })) : '…'} tag={drive?.link_mbps != null && drive.link_mbps >= 5000 ? tx('recordtab.usb_3') : drive?.link_mbps != null ? tx('recordtab.usb_2') : undefined} onClick={open('saving')} />
      <Row title={tx('recordtab.advanced')} value={`${fmt.toUpperCase()} · ${onFull === 'wait' ? tx('recordtab.never_lose_frames_2') : tx('recordtab.keep_camera_speed_2')}${home && !until ? tx('recordtab.mount_goes_home') : ''}${status.power_off ? tx('recordtab.pi_powers_off') : ''}`} onClick={open('advanced')} />
      <Row title={tx('recordtab.single_frame_prominence_pair')} value={tx('recordtab.stills')} onClick={open('stills')} />
    </ul>
  )

  // while a recording runs (or is paused): what the strip does not say, then the switches that still work, then the locked plan
  const lastResume = c.last_resume as ({ after: string; gap_s: number; burst: number } | null | undefined)
  const flipGap = lastResume && lastResume.after === 'flip' ? lastResume : null // the flip-resume sentence waits for the server to send it
  const pausedForFlip = !!c.paused && c.paused_reason === 'paused for the meridian flip'
  const bufPct = c.buffer_capacity > 0 ? Math.round((100 * c.buffer_queued) / c.buffer_capacity) : 0
  const ab = status.after_burst
  const mode = ab?.mode ?? 'video'
  // a colour stack is three float planes, a mono one plane (ADR 0041)
  const stackBytes = cam.width * cam.height * 4 * (cam.bayer ? 3 : 1)
  const rs = recStats({ mode, needMBs, driveMBs, bufPct, dropped: c.dropped ?? 0, nFrames, bufFrames: c.buffer_capacity || bufFrames, frameBytes, stackBytes, rawKeepPercent: ab?.raw_keep_percent ?? 25, stackKeepPercent: ab?.stack_keep_percent ?? 25 })
  const keepsUp = !rs.driveTooSlow
  const idleWrite = !!c.paused || driveMBs <= 0
  const shownFile = c.file ?? c.last_file
  const burstsLeft = rs.savedBytes > 0 && drive?.free != null ? Math.floor(drive.free / rs.savedBytes) : null
  const dur = (sec: number) => (sec >= 60 ? tx('recordtab.dur_min_s', { m: Math.floor(sec / 60), s: Math.round(sec % 60) }) : tx('recordtab.dur_s', { s: Math.round(sec) }))
  const headRight = c.paused
    ? tx('recordtab.this_recording_paused', { reason: c.paused_reason ?? '' })
    : flipGap ? tx('recordtab.this_recording_flip_gap', { burst: flipGap.burst, gap: dur(flipGap.gap_s) })
      : c.burst != null ? tx('recordtab.this_recording_burst', { burst: c.burst }) : ''
  const cell = (id: string, label: string, value: string, sub: string, ok: boolean | null) => (
    <div className={`cell ${ok === true ? 'ok' : ok === false ? 'bad' : ''}`} data-cell={id}><span>{label}</span><b>{value}</b><small>{sub}</small></div>
  )
  const stackSecs = nFrames * (ab?.stack_s_per_frame ?? 0)
  const queued = ab?.stacking ?? 0
  const cWrite = cell('write', tx('recordtab.cell_writing'), idleWrite ? tx('recordtab.cell_idle') : tx('recordtab.mb_s', { v: driveMBs.toFixed(0) }), keepsUp ? tx('recordtab.cell_drive_keeps_up') : tx('recordtab.cell_drive_too_slow'), keepsUp)
  const cMake = cell('make', tx('recordtab.cell_camera_makes'), needMBs ? tx('recordtab.mb_s', { v: needMBs.toFixed(0) }) : '—', cam.fps ? tx('recordtab.cell_fps', { fps: cam.fps.toFixed(0) }) : '', null)
  const cBuffer = cell('buffer', tx('recordtab.cell_buffer'), `${bufPct} %`, tx('recordtab.cell_buffer_frames', { q: c.buffer_queued, cap: c.buffer_capacity }), bufPct < 60)
  const cMemory = cell('memory', tx('recordtab.cell_memory'), `${bufPct} %`, tx(rs.memoryTight ? 'recordtab.cell_memory_tight' : 'recordtab.cell_memory_frames', { q: c.buffer_queued, cap: c.buffer_capacity }), !rs.memoryTight)
  const cDropped = cell('dropped', tx('recordtab.cell_dropped'), String(c.dropped ?? 0), tx('recordtab.cell_dropped_frames'), (c.dropped ?? 0) === 0)
  const cFree = cell('free', tx('recordtab.cell_free'), drive?.free != null ? `${(drive.free / 1e9).toFixed(0)} GB` : '—', burstsLeft != null ? tx('recordtab.cell_bursts_left', { n: burstsLeft }) : '', null)
  const cBurst = cell('burst', tx('recordtab.cell_each_burst'), nFrames > 0 ? gb(burstBytes) : '—', burstSecs ? tx('recordtab.cell_burst_secs', { s: burstSecs.toFixed(1) }) : '', null)
  const cStacking = cell('stacking', tx('recordtab.cell_stacking'), stackSecs > 0 ? tx('recordtab.cell_burst_secs', { s: stackSecs.toFixed(stackSecs < 10 ? 1 : 0) }) : '—', nFrames > 0 ? tx(queued > 0 ? 'recordtab.cell_stacking_kept_queue' : 'recordtab.cell_stacking_kept', { kept: rs.keptFrames, n: Math.round(nFrames), q: queued }) : '', null)
  const spacing = c.achieved_interval_s
  const cSpacing = c.interval_s != null ? cell('spacing', tx('recordtab.cell_spacing'), spacing != null ? tx('recordtab.dur_s', { s: Math.round(spacing) }) : '—', tx('recordtab.cell_spacing_asked', { s: c.interval_s }), spacing != null && spacing > c.interval_s + Math.max(1, c.interval_s * 0.1) ? false : null) : null
  const cSaved = cell('saved', tx('recordtab.cell_saved'), nFrames > 0 ? gb(rs.savedBytes) : '—', tx(mode === 'best_frames' ? 'recordtab.cell_saved_stack_frames' : mode === 'video_stack' ? 'recordtab.cell_saved_video_stack' : 'recordtab.cell_saved_stack'), null)
  const cellGroups: { id: string; title?: string; cells: ReactNode[] }[] = mode === 'video'
    ? [{ id: 'all', cells: [cWrite, cMake, cBuffer, cDropped, cFree, cBurst] }]
    : mode === 'video_stack'
      ? [{ id: 'video', title: tx('recordtab.group_video'), cells: [cWrite, cMake, cBuffer, cDropped, cBurst] }, { id: 'stack', title: tx('recordtab.group_stack'), cells: [cStacking, cSaved, cFree] }]
      : [{ id: 'all', cells: [cMake, cMemory, cStacking, cSaved, cFree, cDropped] }]
  if (cSpacing) cellGroups[0].cells.push(cSpacing)
  // one file until Stop: there is no burst and no goal, so the tiles count time and room instead
  const untilNow = !!c.until_stopped
  const runFor = c.running_s ?? 0
  const written = c.done * (frameBytes + 8)
  const left = c.space_left_s
  const tone = roomTone(left)
  const piling = bufPct >= 30 || (c.dropped ?? 0) > 0
  const untilCells = [
    cell('running', tx('untilstop.cell_running'), clockText(runFor), c.running_s != null ? tx('untilstop.cell_since', { time: formatTime(new Date(Date.now() - runFor * 1000)) }) : '', null),
    cell('frames', tx('untilstop.cell_frames'), fmtNumber(c.done), tx('recordtab.cell_fps', { fps: cam.fps.toFixed(0) }), null),
    cell('size', tx('untilstop.cell_size'), fileSize(written), drive?.max_file_bytes != null && written > drive.max_file_bytes ? tx('untilstop.cell_split') : tx('untilstop.one_file'), null),
    // what the drive is really getting now (its link's estimate is not known on every computer)
    cell('write', tx('recordtab.cell_writing'), c.disk_mb_s > 0 ? tx('recordtab.mb_s', { v: c.disk_mb_s.toFixed(0) }) : tx('recordtab.cell_idle'), tx(piling ? 'recordtab.cell_drive_too_slow' : 'recordtab.cell_drive_keeps_up'), !piling),
    cDropped,
    <div key="left" className={`cell ${tone === 'bad' ? 'bad' : tone === 'warn' ? 'low' : ''}`} data-cell="left"><span>{tx('untilstop.cell_left')}</span><b>{left != null ? spanText(left) : '—'}</b><small>{drive?.free != null ? tx(tone ? 'untilstop.cell_free_stops' : 'untilstop.cell_free', { size: fileSize(drive.free) }) : ''}</small></div>,
  ]
  const thisRecording = (
    <section className="now sec" aria-label={tx('recordtab.this_recording')} data-testid="this-recording">
      <div className="sec-head"><h2>{pausedForFlip ? tx('recordtab.this_recording_paused_flip') : tx('recordtab.this_recording')}</h2><span className="muted rs">{untilNow ? tx('untilstop.until_you_press_stop_lower') : headRight}</span></div>
      {untilNow ? <div className="cells">{untilCells}</div> : cellGroups.map((g) => (
        <div key={g.id} className="cell-group" data-cell-group={g.id}>
          {g.title && <h3 className="cell-group-title">{g.title}</h3>}
          <div className="cells">{g.cells}</div>
        </div>
      ))}
      <FlipMark status={status} />
      {c.lanes && <LaneStacks status={status} />}
      {shownFile && <p className="file"><span className="muted">{tx('recordtab.cell_file')}</span> <code>{shownFile}</code></p>}
    </section>
  )

  return (
    <>
      <PlanSignal slowDriveSecs={fullSpeedLimit ? fullSpeedLimit.secs : null} />
      {busy ? (
        <>
          {thisRecording}
          <PowerOffControl status={status} home={home} setHome={setHome} running until={untilNow} />
          <FileManagerButton status={status} onOpen={openFiles} />
          <h3 className="grp">{tx('recordtab.plan_next')}</h3>
          <div className="locked-line" role="status">{tx('recordtab.locked_while_recording_these_settings')}</div>
          <fieldset className="locked" disabled>{rows}</fieldset>
        </>
      ) : (
        <>
          {c.full_stop && (
            <div className="last-rec" data-testid="last-recording">
              <b>{tx('untilstop.last_recording')}</b>
              <p>{rich('untilstop.last_full', { time: clockText(c.full_stop.seconds), frames: fmtNumber(c.full_stop.frames), size: fileSize(c.full_stop.bytes), file: c.full_stop.file })}</p>
            </div>
          )}
          <Section title={tx('recordtab.record')} error={err}>
            {until && (
              <div className="rec-summary plan">
                <div>{rich('untilstop.start_will_record')}</div>
                <div className="hint-text">{roomLine}{problem && <> <span className="plan-warn">{problem}</span></>}</div>
              </div>
            )}
            {nFrames > 0 && (
              <div className="rec-summary plan">
                <div><span className="muted">{tx('recordtab.start_will_record')}</span> <b>{perBurst}, {howOften}</b></div>
                <div className="hint-text">
                  {planSecs > 0 ? <>{rich('recordtab.ends_plansecs_if_started_now', { planSecs: endsText(planSecs) })}{' '}</> : null}{lanesMode ? tx('recordtab.largest_lane') : tx('recordtab.each_burst')}: {gb(burstBytes)}{burstSecs ? tx('recordtab.burstsecs_s_at_fps_fps', { burstSecs: burstSecs.toFixed(1), fps: cam.fps.toFixed(0) }) : ''}
                  {problem && <> <span className="plan-warn">{problem}</span></>}
                </div>
              </div>
            )}
            {rows}
            <PowerOffControl status={status} home={home} setHome={setHome} until={until} />
          </Section>
          <FileManagerButton status={status} onOpen={openFiles} />
        </>
      )}
      {sheet === 'what' && (
        <Sheet title={tx('recordtab.what_to_record')} onClose={() => setSheet(null)}>
          <Segmented label={tx('recordtab.what_to_record')} value={kind} onChange={setKind} options={[{ id: 'plain', label: tx('recordtab.sequence') }, { id: 'prominence', label: tx('recordtab.prominence'), off: why(profileOf(status), 'prominence') }, { id: 'hdr', label: tx('recordtab.hdr_lanes'), off: why(profileOf(status), 'lanes') }]} />
          <Field label={tx('recordtab.name_optional')}>{(id) => <input id={id} value={name} onChange={(e) => setName(e.target.value)} placeholder={tx('recordtab.e_g_ar3842')} />}</Field>
          {kind !== 'hdr' && <FilterPick status={status} label={tx('recordtab.filter')} value={filter} onChange={setFilter} />}
          {kind === 'hdr' && <LaneEditor lanes={lanes} status={status} onChange={(l) => setLanesJson(JSON.stringify(l))} />}
          {kind === 'prominence' && (
            <>
              <Field label={tx('recordtab.prominence_exposure_times_the_disc')}>{(id) => <input id={id} inputMode="decimal" value={factor} onChange={(e) => setFactor(e.target.value)} />}</Field>
              <Switch label={tx('recordtab.save_the_disc_position_with')} checked={mask} onChange={setMask} />
            </>
          )}
        </Sheet>
      )}
      {sheet === 'amount' && (
        <Sheet title={tx('recordtab.how_much_and_how_often')} onClose={() => setSheet(null)}>
          {kind !== 'hdr' && (
            <>
              <span className="seg-label" aria-hidden="true">{tx('untilstop.stop_after')}</span>
              <Segmented<StopAfter> label={tx('untilstop.stop_after')} value={until ? 'until' : bySeconds ? 'seconds' : 'frames'} onChange={setStopAfter}
                options={[{ id: 'frames', label: tx('untilstop.frames') }, { id: 'seconds', label: tx('untilstop.seconds') }, { id: 'until', label: tx('untilstop.until_stop'), off: kind === 'plain' ? null : tx('untilstop.only_plain') }]} />
              {until && <p className="hint-text">{rich('untilstop.until_hint')}</p>}
              <div className="grid2">
                <Field label={kind === 'prominence' ? tx('recordtab.frames_per_lane') : tx('recordtab.frames')}>{(id) => <input id={id} inputMode="numeric" value={until ? '' : frames} placeholder="—" disabled={until || bySeconds} aria-describedby={until ? 'until-unused' : undefined} onChange={(e) => setFrames(e.target.value)} />}</Field>
                <Field label={tx('recordtab.or_seconds')}>{(id) => <input id={id} inputMode="decimal" value={until ? '' : seconds} disabled={until || !bySeconds} aria-describedby={until ? 'until-unused' : undefined} onChange={(e) => setSeconds(e.target.value)} placeholder={bySeconds ? tx('recordtab.stop_after') : '—'} />}</Field>
              </div>
              {until && <p className="gate-why hint-text" id="until-unused" role="note">{tx('untilstop.not_used')}</p>}
            </>
          )}
          <div className="grid2">
            <Field label={lanesMode ? tx('recordtab.repeat_a_cycle_every_s') : tx('recordtab.repeat_every_s')}>{(id) => <input id={id} inputMode="decimal" value={until ? '' : every} disabled={until} aria-describedby={until ? 'until-once' : undefined} onChange={(e) => setEvery(e.target.value)} placeholder={lanesMode ? tx('recordtab.back_to_back') : tx('recordtab.once_only')} />}</Field>
            {(repeating || lanesMode) && <Field label={lanesMode ? tx('recordtab.number_of_cycles') : tx('recordtab.number_of_repeats')}>{(id) => <input id={id} inputMode="numeric" value={repeats} onChange={(e) => setRepeats(e.target.value)} placeholder={tx('recordtab.until_stopped')} />}</Field>}
          </div>
          {until ? <p className="gate-why hint-text" id="until-once" role="note">{tx('untilstop.never_repeated')}</p> : !lanesMode && <p className="hint-text">{tx('recordtab.back_to_back_hint')}</p>}
          {until && room != null && drive && (
            <div className="plan" data-testid="until-room">
              <div>{rich('untilstop.about_room', { span: spanText(room), drive: drive.label })}</div>
              <div className="hint-text">{tx(driveMBs > 0 ? 'untilstop.room_detail' : 'untilstop.room_detail_unknown', { width: cam.width, height: cam.height, bits: cam.bits, fps: cam.fps.toFixed(0), rate: needMBs.toFixed(0), writes: driveMBs.toFixed(0) })}{problem && <> <span className="plan-warn">{problem}</span></>}</div>
            </div>
          )}
          {nFrames > 0 && <p className="hint-text">{tx(lanesMode ? 'recordtab.largest_lane_frames' : repeating ? 'recordtab.each_repeat_frames' : 'recordtab.this_recording_frames', { nFrames: Math.round(nFrames), burstBytes: gb(burstBytes) })}{planSecs > 0 ? <>{' '}{rich('recordtab.ends_plansecs_if_started_now_2', { planSecs: endsText(planSecs) })}</> : (repeating || lanesMode) && !reps ? tx('recordtab.runs_until_you_stop_it') : ''}{problem && <> <span className="plan-warn">{problem}</span></>}</p>}
        </Sheet>
      )}
      {sheet === 'after' && (
        <Sheet title={tx('recordtab.after_each_burst')} onClose={() => setSheet(null)}>
          <AfterBurst bare until={until} status={status} nFrames={nFrames} frameBytes={frameBytes} burstSecs={burstSecs} everySecs={every_s} bufFrames={bufFrames} onMoreStacking={() => { setSheet(null); goto('more', 'stacking') }} />
        </Sheet>
      )}
      {sheet === 'saving' && (
        <Sheet title={tx('recordtab.saving_to')} onClose={() => setSheet(null)}>
          <StorageLine status={status} onChange={() => { setSheet(null); goto('more', 'storage') }} />
        </Sheet>
      )}
      {sheet === 'advanced' && (
        <Sheet title={tx('recordtab.advanced')} onClose={() => setSheet(null)}>
          <Segmented label={tx('recordtab.file_format')} value={fmt} onChange={setFormat} options={lanesMode ? [{ id: 'ser', label: tx('recordtab.ser_video') }, { id: 'fits', label: 'FITS' }] : [{ id: 'ser', label: tx('recordtab.ser_video') }, { id: 'png', label: 'PNG', off: until ? tx('untilstop.ser_only') : null }, { id: 'fits', label: 'FITS', off: until ? tx('untilstop.ser_only') : null }]} />
          <Segmented label={tx('recordtab.if_the_storage_cannot_keep')} value={onFull} onChange={setOnFull} options={[{ id: 'wait', label: tx('recordtab.never_lose_frames') }, { id: 'drop', label: tx('recordtab.keep_camera_speed') }]} />
        </Sheet>
      )}
      {sheet === 'stills' && (
        <Sheet title={tx('recordtab.single_frame_prominence_pair')} onClose={() => setSheet(null)}>
          <button type="button" className="wide" onClick={() => run(() => api('POST', '/capture/single', { name: nm }))}>{tx('recordtab.snap_a_single_frame_png')}</button>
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

function Row({ title, value, tag, tour, dim, onClick }: { dim?: boolean; title: string; value: string; tag?: string; tour?: string; onClick: () => void }) {
  return (
    <li>
      <button type="button" className={dim ? 'rec-row dim' : 'rec-row'} data-tour={tour} onClick={onClick}>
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
        <div className="modal-foot"><button type="button" className="primary wide" onClick={onClose}>{tx('recordtab.done')}</button></div>
      </div>
    </Modal>
  )
}
