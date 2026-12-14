import { useState } from 'react'
import { api, Status } from '../api'
import { ErrorLine, Field, Switch, useAction } from '../components/ui'
import { canLocate, locate, needsSecurePage } from '../components/SiteHelp'
import { FolderTags } from '../components/FolderTags'
import { SessionLog } from '../components/SessionLog'
import { Diagnostics } from '../components/Diagnostics'
import { About } from '../components/About'
import { t } from '../i18n'
import { LanguageSetting } from '../i18n/LanguageSwitch'
import type { Ctx } from './registry'

/** The pages of the solar sections that are not a component of their own. The moved ones (site, RAM buffer, startup) are the same code as in More, word for word. */

export function SiteSettings({ status }: { status: Status | null }) {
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
      {!secure && <p className="hint-text" role="note">{needsSecurePage()}</p>}
      <div className="hint-text">{t('moretab.clock_site', { state: ntp === true ? t('moretab.synchronised_to_a_time_server') : ntp === false ? t('moretab.not_synchronised_the_sun_position') : t('moretab.clock_unknown') })}</div>
      <ErrorLine error={err} />
    </div>
  )
}

export function BufferSettings({ status }: { status: Status | null }) {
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

export function Startup({ status }: { status: Status | null }) {
  const { err, run } = useAction()
  return (
    <div>
      <Switch label={t('moretab.reconnect_camera_and_mount_at')} checked={status?.startup.enabled ?? true} onChange={(on) => run(() => api('PUT', '/startup', { enabled: on }))} hint={t('moretab.mount_tracking_is_never_switched')} />
      {status?.startup.retrying && <div className="hint-text">{t('moretab.reconnecting_camera_mount', { camera: status.startup.camera ?? '', mount: status.startup.mount ?? '' })}</div>}
      <ErrorLine error={err} />
    </div>
  )
}

export function AdvancedPage({ status }: { status: Status | null }) {
  return (
    <div>
      <p className="hint-text">{t('moretab.defaults_that_rarely_need_a')}</p>
      <h2 className="subhead">{t('moretab.ram_buffer')}</h2>
      <BufferSettings status={status} />
      <h2 className="subhead">{t('moretab.startup')}</h2>
      <Startup status={status} />
    </div>
  )
}

/** The box: its mode and version, read only. The name and the mode are set by the setup that comes next; nothing here writes to the server yet. */
export function BoxPage({ c }: { c: Ctx }) {
  return (
    <div data-testid="box-page">
      <dl className="settings-facts">
        <div><dt>{t('settings.box_mode')}</dt><dd>{t('settings.mode_solar')}</dd></div>
        <div><dt>{t('settings.box_version')}</dt><dd>{c.status?.version ?? '…'}</dd></div>
      </dl>
      <p className="hint-text" role="note">{t('settings.box_coming')}</p>
    </div>
  )
}

/** Security: a place holder until the security stage. No API says whether a password is set, so nothing here claims it. */
export function SecurityPage() {
  return (
    <div data-testid="security-page">
      <p className="hint-text">{t('settings.security_now')}</p>
      <p className="hint-text">{t('settings.security_coming')}</p>
      <a className="btn-link wide" href="https://skyctl-space.github.io/skyctl/manual/guide/phone-setup/#password" target="_blank" rel="noopener noreferrer">{t('settings.security_guide')}</a>
    </div>
  )
}

export function LanguagePage() {
  return (
    <div>
      <p className="hint-text" role="note">{t('settings.language_this_phone')}</p>
      <LanguageSetting />
    </div>
  )
}

/** Help and records: one page, five blocks. */
export function HelpPage({ c }: { c: Ctx }) {
  const status = c.status
  return (
    <div data-testid="help-page">
      <section aria-labelledby="hp-diag" data-testid="help-diagnostics">
        <h2 className="subhead" id="hp-diag">{t('moretab.send_diagnostics')}</h2>
        <Diagnostics status={status} />
      </section>
      <section aria-labelledby="hp-log">
        <h2 className="subhead" id="hp-log">{t('moretab.session_log')}</h2>
        <SessionLog status={status} />
      </section>
      <section aria-labelledby="hp-names">
        <h2 className="subhead" id="hp-names">{t('moretab.folder_names')}</h2>
        <FolderTags />
      </section>
      <section aria-labelledby="hp-about" data-testid="help-about">
        <h2 className="subhead" id="hp-about">{t('moretab.version_and_acknowledgements')}</h2>
        <About status={status} />
      </section>
      <section aria-labelledby="hp-phone" data-testid="help-phone">
        <h2 className="subhead" id="hp-phone">{t('settings.on_this_phone')}</h2>
        <p className="hint-text">{t('moretab.at_the_telescope_set_the_2')}</p>
        <p className="hint-text">{t('settings.guides_hint')}</p>
      </section>
    </div>
  )
}
