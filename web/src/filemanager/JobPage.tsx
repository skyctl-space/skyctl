import { useState } from 'react'
import { api } from '../api'
import { ErrorLine } from '../components/ui'
import { rich, t } from '../i18n'
import { bytes, clock, duration, jobActive, percent, shortId } from './format'
import { goneDrive, heading, itemsOf } from './jobWords'
import { refusalText, serverText } from './serverText'
import type { Device, Job, JobUnit } from './types'

const stateWords = (u: JobUnit): { text: string; tone: string } => {
  if (u.state === 'checked' || u.state === 'moved') return { text: t(u.state === 'moved' ? 'fm.u_moved' : 'fm.u_checked'), tone: 'ok' }
  if (u.state === 'copying') {
    const word = u.file_state === 'checking' ? 'fm.u_checking' : u.file_state === 'flushing' ? 'fm.u_flushing' : 'fm.u_copying'
    return { text: t(word, { pct: u.file_percent ?? 0 }), tone: 'run' }
  }
  if (u.state === 'refused') return { text: t('fm.u_refused'), tone: 'bad' }
  if (u.state === 'failed') return { text: t('fm.u_failed'), tone: 'bad' }
  return { text: t('fm.u_waiting'), tone: '' }
}

/** The job page (design 2.6, 3.7): progress, the items with their state, and what a pause or an end says. */
export function JobPage({ job, devices, recording, onBack, onChanged, onShow, onEject }: {
  job: Job; devices: Device[] | null; recording: boolean
  onBack: () => void; onChanged: () => void
  onShow: (device: string, path: string) => void; onEject: (d: Device) => void
}) {
  const [stopAsk, setStopAsk] = useState(false)
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const h = heading(job, devices)
  const move = job.op === 'move'
  const active = jobActive(job)
  const to = devices?.find((d) => d.id === job.to.device)
  const from = devices?.find((d) => d.id === job.from.device)
  const act = async (path: string) => {
    setErr(null); setBusy(true)
    try { await api('POST', path, {}); setStopAsk(false); onChanged() } catch (e) { setErr(e instanceof Error ? e.message : String(e)) }
    setBusy(false)
  }
  const movedUnits = job.units.filter((u) => u.state === 'moved').length
  const gone = goneDrive(job, devices)
  const missing = job.reason_key === 'device_gone' && devices != null && (!to || !from)
  const kept = job.units.filter((u) => u.kind !== 'stack' && u.kind !== 'master')
  const freed = job.units.filter((u) => u.state === 'moved').reduce((a, u) => a + u.bytes, 0)

  const stopBox = stopAsk ? (
    <div className="fmx-box run" role="alertdialog" aria-label={t('fm.stop_title')} data-testid="fm-stop-ask">
      <b>{t('fm.stop_title')}</b>
      <p>{move ? rich('fm.stop_move', { count: movedUnits, to: job.to_label, from: job.from_label }) : rich('fm.stop_copy', { count: job.files_checked, to: job.to_label, from: job.from_label })}</p>
      <div className="fmx-row">
        <button type="button" onClick={() => setStopAsk(false)}>{t('fm.keep_copying')}</button>
        <button type="button" className="danger" disabled={busy} onClick={() => act('/transfer/cancel')}>{t('fm.stop_go')}</button>
      </div>
    </div>
  ) : null

  // what the card says, by state
  let card: JSX.Element
  if (job.state === 'running') {
    card = (
      <div className="fmx-box run">
        <div className="fmx-k"><span className="fmx-big">{percent(job)} %</span><span className="fmx-badge run fmx-r">{h.badge}</span></div>
        <span className="fmx-bar acc"><i style={{ width: `${percent(job)}%` }} /></span>
        <p><b>{h.sub}</b></p>
        <p className="fmx-faint">{t('fm.job_each_file')}</p>
      </div>
    )
  } else if (job.state === 'paused' || job.state === 'interrupted') {
    const why = job.reason_key
    const cls = why === 'recording' ? 'run' : 'warn'
    const title = job.state === 'interrupted' ? t(move ? 'fm.line_interrupted_move' : 'fm.line_interrupted') : h.title.replace(/^.*?: /, '')
    card = (
      <div className={`fmx-box ${cls}`}>
        <div className="fmx-k"><b>{why === 'device_gone' ? t('fm.card_unplugged', { drive: gone }) : why === 'read_only' ? t('fm.card_read_only', { drive: gone }) : why === 'full' ? t('fm.card_full', { drive: job.to_label }) : title}</b><span className={`fmx-badge ${cls} fmx-r`}>{h.badge}</span></div>
        {why === 'device_gone' ? <>
          <p>{rich('fm.gone_checked', { count: job.files_checked, total: job.files_total })}</p>
          <p>{t('fm.gone_again')}</p>
          <p><b>{move ? t('fm.gone_nothing_move', { from: job.from_label }) : t('fm.gone_nothing', { from: job.from_label })}</b></p>
        </> : why === 'read_only' ? <>
          <p>{t('fm.ro_body')}</p><p>{t('fm.ro_what')}</p>
        </> : why === 'full' ? <>
          <p>{t('fm.full_body', { left: bytes(Math.max(0, job.bytes_total - job.bytes_done)) })}</p><p>{t('fm.full_what', { count: job.files_checked })}</p>
        </> : why === 'recording' ? <>
          <p>{t('fm.rec_body')}</p><p>{t('fm.rec_checked', { checked: job.files_checked, total: job.files_total, to: job.to_label })}</p>
        </> : job.state === 'interrupted' ? <>
          <p>{rich('fm.int_body', { count: job.files_checked })}</p><p>{t(move ? 'fm.int_again_move' : 'fm.int_again')}</p>
        </> : <p>{job.reason_label ? serverText(`transfer.paused.${why}`, { drive: gone }, job.reason_label) : ''}</p>}
      </div>
    )
  } else if (job.state === 'done') {
    card = (
      <div className="fmx-box ok">
        <div className="fmx-k"><b>{t(move ? 'fm.done_title_move' : 'fm.done_title_copy')}</b><span className="fmx-badge ok fmx-r">{h.badge}</span></div>
        <p>{rich('fm.done_numbers', { count: job.files_total, size: bytes(job.bytes_total), time: duration((job.ended_unix ?? job.started_unix) - job.started_unix) })}</p>
        {move ? <p>{t('fm.done_move_each')}</p> : null}
      </div>
    )
  } else if (job.state === 'done_with_problems') {
    card = (
      <div className="fmx-box bad">
        <div className="fmx-k"><b>{t('fm.problem_title', { count: job.problems })}</b><span className="fmx-badge bad fmx-r">{h.badge}</span></div>
        <p>{t('fm.problem_body', { from: job.from_label })}</p>
        <p>{t('fm.problem_rest')}</p>
        <p>{t('fm.problem_try', { to: job.to_label })}</p>
      </div>
    )
  } else if (job.state === 'cancelled') {
    card = (
      <div className="fmx-box">
        <div className="fmx-k"><b>{t('fm.line_stopped', { to: job.to_label })}</b><span className="fmx-badge fmx-r">{h.badge}</span></div>
        <p>{t(move ? 'fm.cancelled_move' : 'fm.cancelled_copy', { count: move ? movedUnits : job.files_checked, to: job.to_label, from: job.from_label })}</p>
      </div>
    )
  } else {
    card = (
      <div className="fmx-box bad">
        <div className="fmx-k"><b>{t('fm.line_failed')}</b><span className="fmx-badge bad fmx-r">{h.badge}</span></div>
        <p>{job.error ?? ''}</p><p>{t('fm.failed_sources', { from: job.from_label })}</p>
      </div>
    )
  }

  const list = (
    <ul className="fmx-units" aria-label={t('fm.items')} data-testid="fm-units">
      {job.units.map((u) => {
        const s = stateWords(u)
        return <li key={u.name}><span className="fmx-m"><b>{u.name}</b><span>{bytes(u.bytes)}</span></span><span className={`fmx-st ${s.tone}`}>{s.text}</span></li>
      })}
    </ul>
  )

  const notes: JSX.Element[] = []
  if (job.state === 'done' || job.state === 'done_with_problems') {
    notes.push(<li key="rb" className="ok">{rich('fm.done_readback', { to: job.to_label })}</li>)
    if (job.skipped.length) notes.push(<li key="sk" className="info">{t('fm.done_skipped', { count: job.skipped.length })}</li>)
    notes.push(move ? <li key="mv" className="ok">{rich('fm.done_deleted', { count: movedUnits || itemsOf(job), from: job.from_label, freed: bytes(freed) })}</li> : <li key="un" className="ok">{rich('fm.done_unchanged', { from: job.from_label })}</li>)
    if (move) notes.push(<li key="mf" className="info">{t('fm.done_manifest')}</li>)
    if (job.repointed && job.repointed.missing.length) notes.push(<li key="rp" className="warn">{t('fm.done_missing_pins', { count: job.repointed.missing.length })}</li>)
    if (job.record) notes.push(<li key="rec" className="info">{t('fm.done_record', { to: job.to_label })} <code>{job.record}</code></li>)
  }
  const goneId = gone === job.to_label ? job.to.device : job.from.device
  if (job.state === 'paused' && job.reason_key === 'device_gone') {
    notes.push(<li key="g1" className="info">{rich('fm.gone_replug', { drive: gone, id: shortId(goneId) })}</li>)
    notes.push(<li key="g2" className="warn">{rich('fm.gone_readonly_hint')}</li>)
  }
  const problems = job.files.length ? (
    <ul className="fmx-units" aria-label={t('fm.problem_files')}>
      {job.files.map((f) => <li key={f.path}><span className="fmx-m"><b>{f.path.split('/').pop()}</b><span>{f.note ? serverText(f.note, undefined, f.note) : refusalText({ reason_key: `transfer.refuse.${f.state === 'failed' ? 'mismatch' : f.state === 'changed' ? 'changed' : 'clash'}` })}</span></span><span className="fmx-st bad">{f.state}</span></li>)}
    </ul>
  ) : null

  const unitsShow = job.state === 'done' || job.state === 'done_with_problems' ? kept : job.units

  // the buttons
  const resumeBlocked = missing ? t('fm.resume_needs', { drive: gone }) : null
  const buttons = (
    <div className="fmx-foot">
      {job.state === 'running' && <>
        <button type="button" onClick={onBack}>{t('fm.back_to_files')}</button>
        <button type="button" className="danger" onClick={() => setStopAsk(true)}>{t('fm.stop_ask')}</button>
      </>}
      {(job.state === 'paused' || job.state === 'interrupted') && <>
        <div className="fmx-col2">
          <button type="button" className={`${job.state === 'interrupted' ? 'primary' : ''}${resumeBlocked ? ' fmx-dis' : ''}`} disabled={!!resumeBlocked || busy || (job.reason_key === 'recording' && recording)} aria-describedby={resumeBlocked ? 'fm-why-resume' : undefined} onClick={() => act('/transfer/resume')}>{t('fm.resume')}</button>
          {resumeBlocked ? <div className="fmx-why" id="fm-why-resume">{resumeBlocked}</div> : null}
          <button type="button" className="danger" onClick={() => setStopAsk(true)}>{t('fm.stop_keep')}</button>
        </div>
      </>}
      {!active && <>
        {job.state === 'done' && to?.removable && !to.in_use_by.length ? <button type="button" className="primary" onClick={() => onEject(to)}>{t('fm.eject_named', { name: job.to_label })}</button> : null}
        {to ? <button type="button" onClick={() => onShow(job.to.device, '')}>{t('fm.show_on', { name: job.to_label })}</button> : null}
        <button type="button" onClick={onBack}>{t('fm.close')}</button>
      </>}
    </div>
  )

  return (
    <div className="fmx-job-page" data-testid="fm-jobpage" data-state={job.state}>
      <div className="fmx-jp-body">
        {card}
        {notes.length ? <ul className="fmx-chk">{notes}</ul> : null}
        {problems}
        {job.state === 'paused' && job.reason_key === 'device_gone' && missing ? (
          <section className="fmx-card gone" aria-label={gone}>
            <div className="fmx-h"><b>{gone}</b></div>
            <div className="fmx-k">{t('fm.not_plugged_in')}</div>
            <div className="fmx-f">{t('fm.waiting_for_id', { id: shortId(goneId) })}</div>
          </section>
        ) : null}
        {unitsShow.length ? list : null}
        {job.state === 'done' && to ? (
          <div className="fmx-now">
            <h3>{t('fm.now_on', { name: job.to_label })}</h3>
            <ul className="fmx-units">{kept.map((u) => <li key={u.name}><span className="fmx-m"><b>{u.name}</b><span>{bytes(u.bytes)}</span></span><button type="button" className="fmx-link" aria-label={t('fm.show_unit', { name: u.name })} onClick={() => onShow(job.to.device, u.kind === 'recording' ? u.name.split('/').slice(0, -1).join('/') : u.name)}>›</button></li>)}</ul>
          </div>
        ) : null}
        {active ? <p className="fmx-faint">{t('fm.job_runs_on_box')}</p> : null}
        {stopBox}
        <ErrorLine error={err} />
      </div>
      {buttons}
      {job.started_unix ? <div className="fmx-started">{t('fm.started_at', { time: clock(job.started_unix) })}</div> : null}
    </div>
  )
}
