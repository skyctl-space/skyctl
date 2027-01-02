import { KeyboardEvent, lazy, Suspense, useEffect, useRef, useState, useCallback } from 'react'
import { useMoreBelow } from './sky/moreBelow'
import { api, useStatus, reportError, isCalibrationFailure } from './api'
import { useDisplay } from './display'
import { useSetting } from './settings'
import { applyTheme, nextTheme, type Theme } from './theme'
import { LiveView } from './components/LiveView'
import { StatusStrip, FullRecStop, TabId } from './components/StatusStrip'
import { CameraTab } from './components/CameraTab'
import { FocusTab } from './components/FocusTab'
import { AimTab } from './components/AimTab'
import { TrackTab } from './components/TrackTab'
import { RecordTab } from './components/RecordTab'
import { MoreTab } from './components/MoreTab'
import { FileManagerScreen } from './components/FileManager'
import { OpticalSetupsModal } from './components/OpticalSetups'
import { DarksFlatsSheet } from './components/DarksFlats'
import { CalSignal } from './components/CalSignal'
import { ToneIcon, Tone } from './components/ui'
import { useHold } from './hold'
import { useSaved } from './saved'
import { useStorage } from './components/Storage'
import { StatusBar } from './components/StatusBar'
import { RegionDone, RegionPanel, useRegion } from './components/RegionPanel'
import { SettingsShell } from './boxsettings/SettingsShell'
import { registerSolarSections } from './boxsettings/sections'
import { needsAttention, useRegistry } from './boxsettings/registry'
import { MOVED_TO_SETTINGS } from './boxsettings/moved'
import { closeSettings, openSettings, parseHash, useSettingsHash } from './boxsettings/route'
import { GearIcon } from './boxsettings/icons'
import { Wizard } from './setup/Wizard'
import { useWizardOpen } from './setup/state'
import { useLanguage } from './i18n'
import { FirstRun, GuidesMenu, levelsFor, Tour, TourLevel } from './components/Tour'
import { t as tx } from './i18n'
import { AccessLayer } from './access/AccessLayer'
import { goTo } from './shell/route'
import { closeSky, useSkyRoute } from './sky/route'
import { useFollowBoxMode } from './entry'

// the sky is a lazy chunk: nothing of it is requested before the sheet is first opened (the solar screen pays for the entry row only)
const SkySheet = lazy(() => import('./sky/SkySheet').then((m) => ({ default: m.SkySheet })))

// the sections of Settings (a deep-sky UI registers its own the same way)
registerSolarSections()
// the way into the deep-sky preview: a section that shows only while the box has it switched on

// the labels are read when drawn (getters), so a change of language shows at once
const TABS: { id: TabId; label: string }[] = [
  { id: 'camera', get label() { return tx('app.tab_camera') } },
  { id: 'focus', get label() { return tx('app.tab_focus') } },
  { id: 'aim', get label() { return tx('app.tab_aim') } },
  { id: 'track', get label() { return tx('app.tab_track') } },
  { id: 'record', get label() { return tx('app.tab_record') } },
  { id: 'more', get label() { return tx('app.tab_more') } },
]



export function App() {
  useLanguage() // the whole page renders again when the language changes
  const { status, connected } = useStatus()
  const { data: storage } = useStorage()
  const [anchorPick, setAnchorPick] = useState(false)
  const [filesOpen, setFilesOpen] = useState(false)
  const [opticsOpen, setOpticsOpen] = useState(false)
  const [calOpen, setCalOpen] = useState<'flat' | 'dark' | null>(null)
  useEffect(() => {
    const open = (e: Event) => setCalOpen((e as CustomEvent).detail === 'dark' ? 'dark' : 'flat')
    window.addEventListener('rf:calibration', open)
    return () => window.removeEventListener('rf:calibration', open)
  }, [])
  // Files opens in the folder it was last in, or in `path` when a screen sends you to one (the stacks)
  const openFiles = (path?: string) => { if (path === '@transfer' || path === '@places') sessionStorage.setItem('rf-fm-view', path === '@places' ? 'places' : 'job'); else if (typeof path === 'string') sessionStorage.setItem('rf-fm-cwd', path); closeSettings(); setFilesOpen(true) }
  // Files and Settings are never open at once (opening one replaces the other)
  const settingsHash = useSettingsHash()
  const settingsOpen = parseHash(settingsHash) !== null
  const sky = useSkyRoute()
  useEffect(() => { if (settingsOpen) setFilesOpen(false) }, [settingsOpen])
  const [display, setDisplay, resetDisplay] = useDisplay()
  const [savedTab, setSavedTab] = useSetting<TabId>('ui.tab', 'camera')
  const [tab, setTabState] = useState<TabId>(TABS.some((x) => x.id === savedTab) ? savedTab : 'camera')
  const region = useRegion(status)
  // leaving the screen while choosing a region is a Cancel: the earlier region comes back
  const setTab = (t: TabId) => { if (region.active) region.cancel(); setTabState(t); setSavedTab(t) }
  const [focus, setFocus] = useState<{ id: string; nonce: number } | null>(null)
  /** Which section a tab should open when it is entered from elsewhere (the Aim tab's Mount time and place). */
  const [aimFocus, setAimFocus] = useState<{ id: string; nonce: number } | null>(null)
  const [full, setFull] = useState(false)
  // choosing a region needs its panel (fields, Apply, Cancel): Hide controls steps aside
  useEffect(() => { if (region.active) setFull(false) }, [region.active])
  // guided tour: a first-run choice, the guides sheet behind the ? button, and the tour itself
  const [tourSeen, setTourSeen] = useSetting('ui.tour_seen', false)
  const [tourDone, setTourDone] = useSetting<string[]>('ui.tour_done', [])
  const [guide, setGuide] = useState<'none' | 'first' | 'menu'>(!tourSeen && status ? 'first' : 'none')
  const [tour, setTour] = useState<TourLevel[] | null>(null)
  useEffect(() => { if (!tourSeen && status && guide === 'none' && !tour) setGuide('first') }, [status !== null]) // eslint-disable-line react-hooks/exhaustive-deps
  const markSeen = () => { setTourSeen(true); api('PUT', '/ui', { key: 'ui.tour_seen', value: true }).catch(() => {}) } // at once: the usual save waits a moment
  const wizardOpen = useWizardOpen(status) // the first-run wizard comes before the tour's question
  // one pop-up on a first visit: a wizard that was on screen in this visit (finished or "Not now") is the one, and the tour's question waits for a later visit,
  // unless the person asked for the tour on the wizard's last screen
  const wizardShown = useRef(false)
  if (wizardOpen) wizardShown.current = true
  const [tourAsked, setTourAsked] = useState(false)
  useFollowBoxMode(status, wizardOpen)
  const startTour = (levels: TourLevel[]) => { markSeen(); setGuide('none'); setFull(false); setTour(levels) }
  const finishLevel = (id: string) => setTourDone(tourDone.includes(id) ? tourDone : [...tourDone, id])
  /** the Aim tab's Mount time and place section is open: the notes sheet then leaves the sending to it */
  const [clockOpen, setClockOpen] = useState(false)
  const [theme, setTheme] = useSetting<Theme>('ui.theme', 'night')
  useEffect(() => { applyTheme(theme) }, [theme])
  const tabRefs = useRef<Record<string, HTMLButtonElement | null>>({})
  const panelRef = useRef<HTMLElement | null>(null)
  const moreBelow = useMoreBelow()
  const panelBoth = useCallback((el: HTMLElement | null) => { panelRef.current = el; moreBelow(el) }, [moreBelow])
  useEffect(() => { panelRef.current?.scrollTo(0, 0) }, [tab])
  const cam = status?.camera
  const [saved] = useSaved(status)
  useRegistry() // a section registered later (a deep-sky UI) can ask for the gear's dot
  const attention = !settingsOpen && needsAttention({ status, mode: 'solar', role: 'admin', recording: !!status && status.capture.state !== 'idle', storage, openFiles, openSettings: (id, task) => openSettings(id, task) })

  const goto = (t: TabId, f?: string) => { if (f && t === 'aim') setAimFocus({ id: f, nonce: Date.now() }); setTab(t) }
  // what More used to hold now lives in Settings: a request for it (an old id, a notice's action, a chip) opens Settings there
  const openMore = (id: string) => {
    if (id === 'guides') { setGuide('menu'); return }
    const to = MOVED_TO_SETTINGS[id]
    if (to) { openSettings(to); return }
    setFocus({ id, nonce: Date.now() }); setTab('more')
  }
  const stopCapture = () => { api('POST', '/capture/stop').catch((e) => reportError(e, tx('app.stop'))) }

  // A mark on each tab says where the session stands without opening anything, and why (it is the tab's title and screen-reader text too).
  // A tab is ok only when its job is done; it warns only for something the user can act on.
  const g = status?.guiding
  const t = status?.tracking
  const hold = useHold(status)
  const tone = (id: TabId): { tone: Tone; reason: string } | null => {
    if (id === 'camera') {
      if (!cam) return null
      return cam.saturated > 0.001 ? { tone: 'bad', reason: tx('app.the_picture_is_clipping_lower') } : { tone: 'ok', reason: tx('app.camera_open_no_clipping') }
    }
    if (id === 'aim') {
      const m = status?.mount
      if (!m) return null
      const st = m.site_time
      if (m.link_up === false) return { tone: 'warn', reason: tx('app.the_link_to_the_mount') }
      if (m.park === 'parked' || m.park === 'parking') return { tone: 'warn', reason: tx('app.the_mount_is_parked') }
      if (st && st.ok === false) return { tone: 'warn', reason: tx('app.the_mount_clock_or_place') }
      if (!m.tracking) return { tone: 'warn', reason: tx('app.mount_tracking_is_off') }
      return { tone: 'ok', reason: tx('app.mount_connected_and_tracking_time') }
    }
    if (id === 'track') {
      if (t?.lost) return { tone: 'bad', reason: tx('app.the_target_is_lost') }
      if (isCalibrationFailure(status?.error) && !g?.calibration) return { tone: 'warn', reason: tx('app.calibration_failed') }
      if (hold.guiding && hold.state !== 'idle') {
        if (hold.ok) return { tone: 'ok', reason: hold.reason }
        return { tone: hold.bad ? 'bad' : 'warn', reason: hold.reason }
      }
      return null
    }
    if (id === 'record') return status && status.capture.paused ? { tone: 'paused', reason: tx('app.tone_reason_paused') } : status && status.capture.state !== 'idle' ? { tone: 'rec', reason: tx('app.tone_reason_recording') } : null
    return null
  }
  const toneText: Record<string, string> = { ok: tx('app.tone_ready'), warn: tx('app.needs_attention'), bad: tx('app.tone_problem'), rec: tx('app.tone_recording'), paused: tx('app.tone_paused') }

  const onKey = (e: KeyboardEvent) => {
    const i = TABS.findIndex((x) => x.id === tab)
    const to = e.key === 'ArrowRight' ? (i + 1) % TABS.length : e.key === 'ArrowLeft' ? (i + TABS.length - 1) % TABS.length : e.key === 'Home' ? 0 : e.key === 'End' ? TABS.length - 1 : -1
    if (to < 0) return
    e.preventDefault()
    setTab(TABS[to].id)
    tabRefs.current[TABS[to].id]?.focus({ preventScroll: true })
  }

  return (
    <div className="app" data-tab={tab} data-full={full ? '1' : undefined} data-nocam={cam ? undefined : '1'}>
      <a className="skip" href="#panel">{tx('app.skip_to_controls')}</a>
      <header className="top">
        <img className="mark" src={theme === 'red' ? '/logo-mark-red.svg' : '/logo-mark.svg'} alt={tx('app.mark')} width="26" height="26" />
        <h1>Sky<span>Ctl</span></h1>
        <span className={`conn ${connected ? 'ok' : 'bad'}`}><i aria-hidden="true" />{connected ? tx('app.online') : tx('app.reconnecting')}</span>
        {cam && <span className="camname">{tx('app.name_width_height_bits_bit', { name: cam.name, width: cam.width, height: cam.height, bits: cam.bits })}{cam.bayer ? tx('app.colour_bayer', { bayer: cam.bayer }) : ''}</span>}
        <span className="hright">
          <button type="button" className="helpbtn" onClick={() => setGuide('menu')} aria-label={tx('app.guides_a_short_tour_of')}>?</button>
          <button type="button" className="hfiles" onClick={() => setFilesOpen(true)} aria-label={tx('app.files_recordings_and_stacks')}>
            <svg className="hico" viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><path d="M2.5 5.5a1.5 1.5 0 0 1 1.5-1.5h3.6l1.6 2H16a1.5 1.5 0 0 1 1.5 1.5v7A1.5 1.5 0 0 1 16 16H4a1.5 1.5 0 0 1-1.5-1.5z" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinejoin="round" /></svg>
            <span className="hlbl">{tx('app.files')}</span>
          </button>
          <button type="button" className="themebtn" data-theme-now={theme} onClick={() => setTheme(nextTheme(theme))} aria-label={theme === 'day' ? tx('app.switch_to_the_night_theme') : theme === 'night' ? tx('app.switch_to_the_red_theme') : tx('app.switch_to_the_daylight_theme')}>
            {theme === 'night'
              ? <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><circle cx="10" cy="10" r="7" fill="none" stroke="currentColor" strokeWidth="1.8" /><path d="M10 3a7 7 0 0 0 0 14z" fill="currentColor" /></svg>
              : theme === 'red'
                ? <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><circle cx="10" cy="10" r="3.6" fill="currentColor" /><path d="M10 1.8v2.4M10 15.8v2.4M1.8 10h2.4M15.8 10h2.4M4.2 4.2l1.7 1.7M14.1 14.1l1.7 1.7M4.2 15.8l1.7-1.7M14.1 5.9l1.7-1.7" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" fill="none" /></svg>
                : <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><path d="M16.5 12.2A7 7 0 0 1 7.8 3.5a7 7 0 1 0 8.7 8.7z" fill="currentColor" /></svg>}
          </button>
          <button type="button" className="gearbtn" data-tour="settings-gear" data-testid="settings-gear" onClick={() => openSettings()} aria-label={attention ? tx('app.settings_attention') : tx('app.settings')} title={tx('app.settings')} aria-haspopup="dialog">
            <GearIcon />
            {attention && <i className="gear-dot" aria-hidden="true" />}
          </button>
          <button type="button" className="hidebtn" onClick={() => setFull(true)}>
            <svg className="hico" viewBox="0 0 20 20" width="20" height="20" aria-hidden="true"><path d="M3 4.5h14M3 15.5h14M6.5 10l3.5-3.5 3.5 3.5M6.5 10l3.5 3.5 3.5-3.5" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" transform="rotate(90 10 10)" /></svg>
            <span className="hlbl">{tx('app.hide_controls')}</span>
          </button>
        </span>
      </header>
      <section className="view" aria-label={tx('app.live_view')} data-tour="picture">
        <div className="live-slot">
          <LiveView storage={storage?.current ?? null} goto={goto} status={status} display={display} setDisplay={setDisplay} resetDisplay={resetDisplay} anchorPick={anchorPick} onPicked={() => setAnchorPick(false)} region={region} openMore={openMore} />
        </div>
        <StatusStrip status={status} storage={storage?.current ?? null} goto={goto} onStop={stopCapture} clockOpen={clockOpen && tab === 'aim'} hide={tab === 'aim' ? ['sun'] : []} />
      </section>

      <nav className="tabs" role="tablist" aria-label={tx('app.session_steps')} data-tour="tabs" onKeyDown={onKey}>
        {TABS.map((x) => {
          const tn = tone(x.id)
          return (
            <button
              key={x.id}
              ref={(el) => { tabRefs.current[x.id] = el }}
              type="button"
              role="tab"
              id={`tab-${x.id}`}
              data-tour={`tab-${x.id}`}
              aria-selected={tab === x.id}
              aria-controls="panel"
              tabIndex={tab === x.id ? 0 : -1}
              className={tab === x.id ? 'on' : ''}
              title={tn ? tx('app.tab_title', { label: x.label, state: toneText[tn.tone], reason: tn.reason }) : undefined}
              aria-label={tn ? tx('app.tab_aria', { label: x.label, state: toneText[tn.tone], reason: tn.reason }) : x.label}
              onClick={() => setTab(x.id)}
            >
              <TabIcon id={x.id} />
              <span>{x.label}</span>
              {tn && <ToneIcon tone={tn.tone} size={13} />}
              {tn && <span className="sr-only"> {tx('app.tab_state', { state: toneText[tn.tone], reason: tn.reason })}</span>}
            </button>
          )
        })}
      </nav>

      <main ref={panelBoth} className={`panel${region.active ? ' choosing' : ''}`} id="panel" role="tabpanel" aria-label={region.active ? tx('app.choose_the_region') : TABS.find((x) => x.id === tab)?.label} tabIndex={-1}>
        {region.active && <RegionPanel region={region} />}
        {!region.active && <RegionDone region={region} />}
        {!region.active && tab === 'camera' && <CameraTab status={status} region={region} openOptics={() => setOpticsOpen(true)} openCalibration={() => setCalOpen('flat')} />}
        {!region.active && tab === 'focus' && <FocusTab status={status} openFlip={() => goto('aim', 'flip')} />}
        {!region.active && tab === 'aim' && <AimTab status={status} next={() => goto('track')} openMore={openMore} focus={aimFocus} onClockOpen={setClockOpen} />}
        {!region.active && tab === 'track' && <TrackTab status={status} anchorPick={anchorPick} setAnchorPick={setAnchorPick} goto={() => goto('aim')} next={() => goto('record')} toCamera={() => setTab('camera')} />}
        {!region.active && tab === 'record' && <RecordTab status={status} goto={(_t, f) => openMore(f)} openFiles={openFiles} toCamera={() => setTab('camera')} openCalibration={() => setCalOpen('flat')} />}
        {!region.active && tab === 'more' && <MoreTab status={status} focus={focus} openFiles={openFiles} openOptics={() => setOpticsOpen(true)} opticsOpen={opticsOpen} />}
      </main>
      <StatusBar status={status} connected={connected} storage={storage?.current ?? null} saved={saved} onRecordTab={tab === 'record'} coolerOnScreen={tab === 'camera'} onAction={(a) => { if (a.go === 'files') openFiles(a.path ?? ''); else if (a.go === 'camera') setTab('camera'); else if (a.go === 'calibration') setCalOpen('flat'); else if (a.go === 'box') openSettings('box'); else if (a.go === 'wifi') openSettings('wifi'); else if (a.go === 'computer') openSettings('computer'); else if (a.go === 'secure') openSettings('secure-address'); else if (a.go !== 'monitor') openMore(a.go) }} />
      {full && status && status.capture.state !== 'idle' && (
        <FullRecStop status={status} onStop={() => api('POST', '/capture/stop').catch((e) => reportError(e, tx('app.stop')))} />
      )}
      {full && <button type="button" className="fullbtn" aria-pressed onClick={() => setFull(false)}>{tx('app.show_controls')}</button>}
      {guide === 'first' && !wizardOpen && (tourAsked || !wizardShown.current) && <FirstRun onPick={startTour} onSkip={() => { markSeen(); setGuide('none') }} />}
      {guide === 'menu' && <GuidesMenu done={tourDone} onStart={startTour} onClose={() => setGuide('none')} />}
      {tour && <Tour levels={tour} setTab={setTab} onLevelDone={finishLevel} onClose={() => setTour(null)} />}
      <Wizard status={status} onTour={() => { setTourAsked(true); setGuide('first') }} onCamera={() => { markSeen(); setGuide('none'); if (status?.box?.mode === 'deepsky') goTo('#/equipment'); else setTab('camera') }} />
      <AccessLayer status={status} />
      {sky.open && <Suspense fallback={null}><SkySheet status={status} connected={connected} toCamera={() => { closeSky(); setTab('camera') }} toAim={() => { closeSky(); setTab('aim') }} openGuides={() => startTour(levelsFor(['sky']))} /></Suspense>}
      <SettingsShell mode="solar" status={status} storage={storage} openFiles={openFiles} />
      {filesOpen && <FileManagerScreen status={status} onClose={() => setFilesOpen(false)} />}
      {calOpen && <DarksFlatsSheet status={status} onClose={() => setCalOpen(null)} />}
      <CalSignal status={status} />
      {opticsOpen && <OpticalSetupsModal status={status} onClose={() => setOpticsOpen(false)} />}
    </div>
  )
}

/** A small line icon for a tab, above its label on a phone and beside it on a wide screen (the label stays: the tests and screen readers use it). */
function TabIcon({ id }: { id: TabId }) {
  const p = { viewBox: '0 0 20 20', width: 18, height: 18, fill: 'none', stroke: 'currentColor', strokeWidth: 1.6, strokeLinecap: 'round', strokeLinejoin: 'round', 'aria-hidden': true, className: 'tabico' } as const
  switch (id) {
    case 'camera': return <svg {...p}><rect x="2.5" y="5.5" width="15" height="10.5" rx="2" /><circle cx="10" cy="10.7" r="3" /><path d="M7 5.5l1-2h4l1 2" /></svg>
    case 'focus': return <svg {...p}><path d="M3 7V3.5h3.5M17 7V3.5h-3.5M3 13v3.5h3.5M17 13v3.5h-3.5" /><circle cx="10" cy="10" r="2.4" /></svg>
    case 'aim': return <svg {...p}><circle cx="10" cy="10" r="6" /><path d="M10 1.5v4M10 14.5v4M1.5 10h4M14.5 10h4" /></svg>
    case 'track': return <svg {...p}><circle cx="10" cy="10" r="7" /><circle cx="10" cy="10" r="1.6" fill="currentColor" /></svg>
    case 'record': return <svg {...p}><circle cx="10" cy="10" r="7" /><circle cx="10" cy="10" r="3.4" fill="currentColor" /></svg>
    default: return <svg {...p}><circle cx="4.5" cy="10" r="1.3" fill="currentColor" /><circle cx="10" cy="10" r="1.3" fill="currentColor" /><circle cx="15.5" cy="10" r="1.3" fill="currentColor" /></svg>
  }
}
