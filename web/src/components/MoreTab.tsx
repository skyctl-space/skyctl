import { ReactNode, useEffect, useState } from 'react'
import { api, Status } from '../api'
import { Disclosure, ErrorLine, Field, Switch, useAction } from './ui'
import { FolderTags } from './FolderTags'
import { Stacking, stackSummary, useStackInfo } from './Stacking'
import { gb, StorageSettings, useStorage } from './Storage'
import { SequenceSettings } from './SequenceSettings'
import { ReadyCard } from './ReadyCard'
import { SessionLog } from './SessionLog'
import { Diagnostics } from './Diagnostics'
import { About } from './About'
import { EclipseSettings } from './EclipseSettings'
import { useSetting } from '../settings'
import { OpticalSetupPicker } from './OpticalSetups'
import { SamplingReport } from './SamplingReport'
import { PowerSettings } from './PowerSettings'
import { PlateSolveSettings } from './PlateSolveSettings'
import { differs, MeasuredScale } from './MeasuredScale'
import { canLocate, locate } from './SiteHelp'
import { LanguageSetting } from '../i18n/LanguageSwitch'
import { LANGUAGES, currentLanguage, t, rich } from '../i18n'

function SiteSettings({ status }: { status: Status | null }) {
  const [lat, setLat] = useState(status?.site ? String(status.site.latitude) : '')
  const [lon, setLon] = useState(status?.site ? String(status.site.longitude) : '')
  const { err, busy, run } = useAction()
  const [saved, setSaved] = useState(false)
  const save = () => run(async () => { await api('PUT', '/site', { latitude: parseFloat(lat), longitude: parseFloat(lon) }); setSaved(true) })
  const here = () => run(async () => { const p = await locate(); setLat(p.latitude.toFixed(5)); setLon(p.longitude.toFixed(5)) })
  const secure = canLocate()
  const ntp = status?.clock?.ntp_synchronized
  return (
    <div>
      <Field label={t('moretab.latitude_degrees_north_positive')}>{(id) => <input id={id} inputMode="decimal" value={lat} onChange={(e) => { setLat(e.target.value); setSaved(false) }} />}</Field>
      <Field label={t('moretab.longitude_degrees_east_positive')}>{(id) => <input id={id} inputMode="decimal" value={lon} onChange={(e) => { setLon(e.target.value); setSaved(false) }} />}</Field>
      <div className="btnrow tight">
        {secure && <button type="button" onClick={here}>{t('moretab.use_this_device_s_location')}</button>}
        <button type="button" className="grow" disabled={busy || isNaN(parseFloat(lat)) || isNaN(parseFloat(lon))} onClick={save}>{t('moretab.save')}</button>
      </div>
      {saved && <p className="hint-text" role="status">{t('moretab.saved')}</p>}
      {!secure && <p className="hint-text" role="note">{rich('moretab.type_the_coordinates_using_this')}</p>}
      <div className="hint-text">{t('moretab.clock_site', { state: ntp === true ? t('moretab.synchronised_to_a_time_server') : ntp === false ? t('moretab.not_synchronised_the_sun_position') : t('moretab.clock_unknown') })}</div>
      <ErrorLine error={err} />
    </div>
  )
}

/** The optical setup: one dropdown, one Manage button, one line of what is in use (the form lives in the Manage dialog). */
function OpticsSettings({ status, openOptics, opticsOpen }: { status: Status | null; openOptics: () => void; opticsOpen: boolean }) {
  const o = status?.optics
  const { err } = useAction()
  if (!o) return null
  const sun = status?.sun
  const mismatch = sun && o.expected_radius_px && Math.abs(sun.radius / o.expected_radius_px - 1) > 0.1
  return (
    <div>
      <OpticalSetupPicker status={status} openManager={openOptics} modalOpen={opticsOpen} />
      {!o.expected_radius_px && <p className="hint-text">{t('moretab.choose_or_create_an_optical')}</p>}
      <MeasuredScale status={status} />
      <SamplingReport status={status} />
      {mismatch && <div className="warn">{t('moretab.measured_radius_radius_px_differs', { radius: sun!.radius.toFixed(0), expected_radius_px: o.expected_radius_px!.toFixed(0) })}</div>}
      <ErrorLine error={err} />
    </div>
  )
}

function BufferSettings({ status }: { status: Status | null }) {
  const [bufMb, setBufMb] = useState('')
  const [saved, setSaved] = useState(false)
  const { err, run } = useAction()
  const c = status?.capture
  const cam = status?.camera
  const busy = !!c && c.state !== 'idle'
  const frameBytes = cam ? cam.width * cam.height * (cam.bits / 8) : 0
  const bufFrames = frameBytes ? Math.floor(((c?.buffer_mb ?? 1024) * 1048576) / frameBytes) : 0
  return (
    <div>
      <div className="btnrow tight">
        <div className="numwrap grow"><input className="num" inputMode="numeric" aria-label={t('moretab.ram_buffer_in_mb')} value={bufMb || String(c?.buffer_mb ?? 1024)} onChange={(e) => { setBufMb(e.target.value); setSaved(false) }} /><span className="unit" aria-hidden="true">MB</span></div>
        <button type="button" disabled={busy || !bufMb} aria-describedby={busy || !bufMb ? 'why-set-buffer' : undefined} onClick={() => run(async () => { await api('PUT', '/capture/buffer', { mb: parseFloat(bufMb) }); setBufMb(''); setSaved(true) })}>{t('moretab.save')}</button>
      </div>
      {(busy || !bufMb) && <p className="hint-text gate-why" id="why-set-buffer" role="note">{busy ? t('moretab.save_is_off_while_a') : t('moretab.save_is_off_until_you')}</p>}
      {saved && <p className="hint-text" role="status">{t('moretab.saved')}</p>}
      <p className="hint-text">
        {t('moretab.frames_are_captured_into_memory')}{' '}{c?.ram_available_mb ? t('moretab.ram_available_mb_mb_of', { ram_available_mb: c.ram_available_mb }) : ''}
        {bufFrames > 0 && t('moretab.holds_bufframes_frames_at_the', { bufFrames })}
      </p>
      {status?.memory?.app_rss_mb != null && (
        <p className="hint-text" data-testid="memory-line">
          {t('moretab.memory_now_the_recorder_holds', { app_rss_mb: status.memory.app_rss_mb })}{status.memory.stacker_rss_mb != null ? t('moretab.the_stacker_stacker_rss_mb', { stacker_rss_mb: status.memory.stacker_rss_mb }) : ''}{status.memory.ring_mb != null ? t('moretab.the_frame_ring_ring_mb', { ring_mb: status.memory.ring_mb, ring_frames: status.memory.ring_frames }) : ''}.
        </p>
      )}
      {status?.after_burst && (
        <p className="hint-text">
          {t('moretab.frames_wait_in_a_ring')}{' '}{status.after_burst.stacker_connected ? 'connected' : t('moretab.not_running')}{status.after_burst.stacking ? t('moretab.stacking_burst_s_being_stacked', { stacking: status.after_burst.stacking }) : ''}{t('moretab.after_each_burst_mode', { mode: status.after_burst.mode.replace('_', ' ') })}</p>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

function Startup({ status }: { status: Status | null }) {
  const { err, run } = useAction()
  return (
    <div>
      <Switch label={t('moretab.reconnect_camera_and_mount_at')} checked={status?.startup.enabled ?? true} onChange={(on) => run(() => api('PUT', '/startup', { enabled: on }))} hint={t('moretab.mount_tracking_is_never_switched')} />
      {status?.startup.retrying && <div className="hint-text">{t('moretab.reconnecting_camera_mount', { camera: status.startup.camera ?? '', mount: status.startup.mount ?? '' })}</div>}
      <ErrorLine error={err} />
    </div>
  )
}

/** Everything that is set once and left alone, one collapsed line each. */
export function MoreTab({ status, focus, openFiles, openOptics, opticsOpen, openGuides }: { openGuides: () => void; status: Status | null; focus: { id: string; nonce: number } | null; openFiles: (path?: string) => void; openOptics: () => void; opticsOpen: boolean }) {
  const [saved, setSaved] = useSetting('ui.more_open', '')
  // rows that were folded into others keep working for a remembered or requested id
  const MOVED: Record<string, string> = { buffer: 'advanced', startup: 'advanced', sessionlog: 'foldernames', display: '' }
  const norm = (id: string | null | undefined) => (id == null ? null : id in MOVED ? MOVED[id] || null : id)
  const [open, setOpenRaw] = useState<string | null>(norm(focus?.id) ?? norm(saved))
  const setOpen = (v: string | null | ((cur: string | null) => string | null)) => setOpenRaw((cur) => norm(typeof v === 'function' ? v(cur) : v))
  useEffect(() => { if (focus) setOpen(focus.id) }, [focus?.nonce]) // eslint-disable-line react-hooks/exhaustive-deps
  const [stackInfo, reloadStack] = useStackInfo()
  const { data: storage } = useStorage()
  const [lockSeen, setLockSeen] = useSetting('ui.autolock_seen', false)
  const o = status?.optics
  const sun = status?.sun
  const mismatch = !!(sun && o?.expected_radius_px && Math.abs(sun.radius / o.expected_radius_px - 1) > 0.1)
  const pw = status?.power
  const item = (id: string, title: string, summary: string, body: ReactNode) => (
    <Disclosure key={id} tour={`more-${id}`} title={title} summary={summary} open={open === id} onToggle={(isOpen) => { setOpen((cur) => (isOpen ? id : cur === id ? null : cur)); if (isOpen) setSaved(id); else if (open === id) setSaved('') }}>{open === id ? body : null}</Disclosure>
  )
  return (
    <>
      <ReadyCard status={status} storage={storage} open={setOpen} extra={!lockSeen && <div className="ready-note" role="note">{t('moretab.at_the_telescope_set_the')}{' '}<button type="button" className="quiet" onClick={() => setLockSeen(true)}>{t('moretab.got_it')}</button></div>} />
      <h2 className="more-group">{t('moretab.before_you_start_set_once')}</h2>
      {item('optics', t('moretab.optical_setup'), (o?.setup?.active ? `${o.setup.active}${o.setup.modified ? ' (modified)' : ''} · ` : '') + (o && differs(o) ? t('moretab.size_check_suggests_suggested_multiplier', { suggested_multiplier: o.suggested_multiplier!.toFixed(2), focal_multiplier: o.focal_multiplier }) : mismatch ? t('moretab.check_radius') : o?.focal_length_mm ? `${o.focal_length_mm}${o.focal_multiplier !== 1 ? ` × ${o.focal_multiplier}` : ''} mm${o.scale_arcsec_per_px ? t('moretab.scale_arcsec_per_px_px', { scale_arcsec_per_px: o.scale_arcsec_per_px.toFixed(2) }) : ''}` : t('moretab.not_set')), <OpticsSettings status={status} openOptics={openOptics} opticsOpen={opticsOpen} />)}
      {item('site', t('moretab.site_and_clock'), status?.site ? `${status.site.latitude.toFixed(2)}°, ${status.site.longitude.toFixed(2)}°` : t('moretab.not_set'), <SiteSettings status={status} />)}
      {item('storage', t('moretab.storage'), storage ? t('moretab.free_free_problem', { free: gb(storage.current.free), problem: storage.current.problem || storage.current.max_file_bytes != null ? t('moretab.check') : '' }) : '', <StorageSettings status={status} />)}
      {item('stacking', t('moretab.stacking'), stackSummary(stackInfo), <Stacking info={stackInfo} status={status} reload={reloadStack} onOpenFiles={() => openFiles('stacks')} />)}
      {item('platesolve', t('moretab.plate_solving'), status?.solver ? (status.solver.download.running ? t('moretab.downloading_value', { value: Math.round(100 * status.solver.download.bytes_done / Math.max(1, status.solver.download.bytes_total)) }) : status.solver.ready ? 'ready' : status.solver.program ? t('moretab.needs_index_files') : t('moretab.solver_not_installed')) : '', <PlateSolveSettings status={status} />)}
      <h2 className="more-group">{t('moretab.this_session')}</h2>
      {item('eclipse', t('moretab.eclipse'), `${status?.eclipse_settings?.mode ?? 'auto'}${status?.eclipse ? t('moretab.eclipse_now') : ''}${status?.eclipse_settings?.trace_running ? t('moretab.tracing') : ''}`, <EclipseSettings status={status} />)}
      {item('sequences', t('moretab.sequences'), status?.capture.auto_resume ? `resume by itself: ${status.capture.auto_resume.enabled ? 'on' : 'off'}` : '', <SequenceSettings status={status} />)}
      <h2 className="more-group">{t('moretab.computer')}</h2>
      {(pw?.battery || pw?.pi || pw?.can_sleep || pw?.has_lid) && item('power', t('moretab.power_and_computer'), pw.battery ? t('moretab.battery_percent_charging', { percent: Math.round(pw.battery.percent), charging: pw.battery.charging || pw.battery.on_ac ? t('moretab.mains') : '' }) : pw.pi?.undervoltage_now ? 'under-voltage' : pw.pi?.input_v != null ? `${pw.pi.input_v.toFixed(2)} V` : pw.awake_held ? t('moretab.keeping_awake') : '', <PowerSettings status={status} />)}
      {item('advanced', t('moretab.advanced'), `RAM buffer ${status?.capture ? t('moretab.buffer_mb_mb', { buffer_mb: status.capture.buffer_mb }) : 'automatic'} · ${status?.startup.enabled ?? true ? t('moretab.reconnects_at_startup') : t('moretab.manual_startup')}`, <div><p className="hint-text">{t('moretab.defaults_that_rarely_need_a')}</p><h2 className="subhead">{t('moretab.ram_buffer')}</h2><BufferSettings status={status} /><h2 className="subhead">{t('moretab.startup')}</h2><Startup status={status} /></div>)}
      <h2 className="more-group">{t('moretab.help_and_records')}</h2>
      {item('language', t('moretab.language'), LANGUAGES.find((l) => l.id === currentLanguage())?.name ?? t('moretab.english'), <LanguageSetting />)}
      {item('guides', t('moretab.guides_and_glossary'), t('moretab.tours_and_the_glossary'), <div><p className="hint-text">{t('moretab.at_the_telescope_set_the_2')}</p><p className="hint-text">{t('moretab.short_tours_that_light_up')}</p><button type="button" className="wide" onClick={openGuides}>{t('moretab.open_the_guides')}</button></div>)}
      {item('diagnostics', t('moretab.send_diagnostics'), t('moretab.when_something_does_not_work'), <Diagnostics status={status} />)}
      {item('foldernames', t('moretab.logs_and_folder_names'), t('moretab.enabled_tags_in_the_names', { enabled: status?.session_log?.enabled ? t('moretab.log_recording') : t('moretab.log_off') }), <div><h2 className="subhead">{t('moretab.session_log')}</h2><SessionLog status={status} /><h2 className="subhead">{t('moretab.folder_names')}</h2><FolderTags /></div>)}
      {item('about', t('moretab.about'), t('moretab.version_and_acknowledgements'), <About status={status} />)}
    </>
  )
}
