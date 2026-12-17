import { lazy, Suspense, useEffect, useState } from 'react'
import { useStatus } from '../api'
import { useSetting } from '../settings'
import { applyTheme, nextTheme, type Theme } from '../theme'
import { useStorage } from '../components/Storage'
import { useSaved } from '../saved'
import { StatusBar } from '../components/StatusBar'
import { SettingsShell } from '../boxsettings/SettingsShell'
import { closeSettings, openSettings } from '../boxsettings/route'
import { GearIcon } from '../boxsettings/icons'
import { AccessLayer } from '../access/AccessLayer'
import { closeSky, useSkyRoute } from '../sky/route'
import { FileManagerScreen } from '../components/FileManager'
import { DarksFlatsSheet } from '../components/DarksFlats'
import { OpticalSetupsModal } from '../components/OpticalSetups'
import { useLanguage, t } from '../i18n'
import { openSolar } from './flag'
import { Monitor } from './Monitor'
import { RunBar } from './RunBar'
import { Device, Equipment, Frame, Logs, Plan, Review } from './Workspaces'
import { LiveView } from '../components/LiveView'
import { useDisplay } from '../display'
import { useRegion } from '../components/RegionPanel'
import { MOVED_TO_SETTINGS } from '../boxsettings/moved'
import './deepsky.css'

const SkySheet = lazy(() => import('../sky/SkySheet').then((m) => ({ default: m.SkySheet })))

/** The workspaces of the design (deep-sky UI top level, section 3.2). Sequence says what it will hold and why it is not here yet. */
export type Workspace = 'plan' | 'frame' | 'sequence' | 'monitor' | 'review' | 'equipment' | 'logs'
const ALL: Workspace[] = ['plan', 'frame', 'sequence', 'monitor', 'review', 'equipment', 'logs']
/** The phone's bottom bar; the rest sit under More. */
const PHONE: Workspace[] = ['monitor', 'plan', 'frame', 'review']
const WS_KEY = 'rf.deepskyWorkspace'

export function DeepSkyApp() {
  useLanguage()
  const { status, connected } = useStatus()
  const { data: storage } = useStorage()
  const [saved] = useSaved(status)
  // the layout belongs to the device, not the box (the shell contract): kept in this browser
  const [ws, setWorkspace] = useState<Workspace>(() => (localStorage.getItem(WS_KEY) as Workspace | null) ?? 'monitor')
  const setWs = (w: Workspace) => { localStorage.setItem(WS_KEY, w); setWorkspace(w) }
  const [more, setMore] = useState(false)
  const [filesOpen, setFilesOpen] = useState<boolean>(false)
  const [calOpen, setCalOpen] = useState(false)
  const [opticsOpen, setOpticsOpen] = useState(false)
  const [theme, setTheme] = useSetting<Theme>('ui.theme', 'night')
  useEffect(() => { applyTheme(theme) }, [theme])
  const sky = useSkyRoute()
  const [display, setDisplay, resetDisplay] = useDisplay()
  const region = useRegion(status)
  const [device, setDevice] = useState<Device>('camera')
  // the flag was turned off (or never on): this address is the solar screen
  useEffect(() => { if (status && !status.deepsky) openSolar() }, [status])
  if (status && !status.deepsky) return null
  const openFiles = () => { closeSettings(); setFilesOpen(true) }
  const current = ALL.includes(ws) ? ws : 'monitor'
  const go = (w: Workspace) => { if (region.active) region.cancel(); setMore(false); setWs(w) }
  const item = (w: Workspace, extra = '') => (
    <button key={w} type="button" className={`ds-nav-item${current === w ? ' on' : ''}${extra}`} aria-current={current === w ? 'page' : undefined} data-testid={`ds-ws-${w}`} onClick={() => go(w)}>{t(`deepsky.ws_${w}`)}</button>
  )
  // what a panel of the solar screen asks to open: a box setting, or (the rest is in its More tab) the solar screen
  const openMore = (id: string) => { const to = MOVED_TO_SETTINGS[id]; if (to) openSettings(to); else openSolar() }
  const openCalibration = () => setCalOpen(true)
  const openOptics = () => setOpticsOpen(true)
  const picture = <div className="live-slot"><LiveView status={status} display={display} setDisplay={setDisplay} resetDisplay={resetDisplay} anchorPick={false} onPicked={() => {}} region={region} openMore={openMore} /></div>
  return (
    <div className="ds" data-testid="deepsky">
      <header className="top">
        <img className="mark" src={theme === 'red' ? '/logo-mark-red.svg' : '/logo-mark.svg'} alt={t('app.mark')} width="26" height="26" />
        <h1>{t('app.sky')}<span>{t('app.ctl')}</span></h1>
        <span className={`conn ${connected ? 'ok' : 'bad'}`}><i aria-hidden="true" />{connected ? t('app.online') : t('app.reconnecting')}</span>
        <span className="hright">
          <button type="button" className="themebtn" onClick={() => setTheme(nextTheme(theme))} aria-label={theme === 'day' ? t('app.switch_to_the_night_theme') : theme === 'night' ? t('app.switch_to_the_red_theme') : t('app.switch_to_the_daylight_theme')}>
            <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><circle cx="10" cy="10" r="7" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M10 3a7 7 0 0 0 0 14z" fill="currentColor" /></svg>
          </button>
          <button type="button" className="gearbtn" data-testid="settings-gear" onClick={() => openSettings()} aria-label={t('app.settings')} aria-haspopup="dialog"><GearIcon /></button>
          <button type="button" className="ds-solar" onClick={openSolar}>{t('deepsky.solar_short')}</button>
        </span>
      </header>
      <nav className="ds-rail" aria-label={t('deepsky.workspaces')}>{ALL.map((w) => item(w))}</nav>
      <main className="ds-main">
        <RunBar status={status} />
        {current === 'monitor' && <Monitor status={status} picture={picture} openCalibration={openCalibration} openOptics={openOptics} />}
        {current === 'equipment' && <Equipment status={status} picture={picture} device={device} setDevice={setDevice} region={region} openMore={openMore} openOptics={openOptics} openCalibration={openCalibration} />}
        {current === 'frame' && <Frame status={status} picture={picture} openOptics={openOptics} />}
        {current === 'plan' && <Plan tz={status?.server_tz?.name} />}
        {current === 'review' && <Review status={status} openFiles={openFiles} openCalibration={openCalibration} />}
        {current === 'logs' && <Logs head={status?.event_head} />}
        {current === 'sequence' && (
          <div className="ds-page" data-testid="ds-todo">
            <h2>{t('deepsky.ws_sequence')}</h2>
            <p>{t('deepsky.todo_sequence')}</p>
            <p className="hint-text">{t('deepsky.todo_reason')}</p>
          </div>
        )}
      </main>
      <nav className="ds-bottom" aria-label={t('deepsky.workspaces')}>
        {more && <div className="ds-more" data-testid="ds-more">{ALL.filter((w) => !PHONE.includes(w)).map((w) => item(w))}</div>}
        {PHONE.map((w) => item(w))}
        <button type="button" className={`ds-nav-item${PHONE.includes(current) ? '' : ' on'}`} aria-expanded={more} data-testid="ds-ws-more" onClick={() => setMore(!more)}>{t('deepsky.more')}</button>
      </nav>
      <StatusBar status={status} connected={connected} storage={storage?.current ?? null} saved={saved} onRecordTab={false} onAction={(a) => { if (a.go === 'files') openFiles(); else if (a.go === 'calibration') setCalOpen(true); else openSolar() }} />
      <AccessLayer status={status} />
      {sky.open && <Suspense fallback={null}><SkySheet status={status} connected={connected} toCamera={() => { closeSky(); go('monitor') }} toAim={() => { closeSky(); setDevice('mount'); go('equipment') }} openGuides={() => closeSky()} /></Suspense>}
      <SettingsShell mode="deepsky" status={status} storage={storage} openFiles={openFiles} />
      {filesOpen && <FileManagerScreen status={status} onClose={() => setFilesOpen(false)} />}
      {calOpen && <DarksFlatsSheet status={status} onClose={() => setCalOpen(false)} />}
      {opticsOpen && <OpticalSetupsModal status={status} onClose={() => setOpticsOpen(false)} />}
    </div>
  )
}
