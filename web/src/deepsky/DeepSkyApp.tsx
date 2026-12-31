import { grewOf } from './limits/grew'
import { useEffect, useRef, useState } from 'react'
import { useStatus } from '../api'
import { useSetting } from '../settings'
import { applyTheme, nextTheme, type Theme } from '../theme'
import { useStorage } from '../components/Storage'
import { useSaved } from '../saved'
import { StatusBar } from '../components/StatusBar'
import { SettingsShell } from '../boxsettings/SettingsShell'
import { closeSettings, openSettings } from '../boxsettings/route'
import { AccessLayer } from '../access/AccessLayer'
import { useSkyRoute } from '../sky/route'
import { noteMapLink } from '../shell/mapLink'
import { setSelection } from '../shell/selection'
import { FileManagerScreen } from '../components/FileManager'
import { CalSignal } from '../components/CalSignal'
import { DarksFlatsSheet } from '../components/DarksFlats'
import { useLanguage, t } from '../i18n'
import { Shell } from '../shell/Shell'
import { Kit } from '../shell/Kit'
import { loadDeviceSettings, useDeviceSetting } from '../shell/device'
import { LAYOUT_KEY, useLayout } from '../shell/layout'
import { goTo, parseRoute, useHash, type Route } from '../shell/route'
import { useRegistry } from '../shell/registry'
import { useScreen } from '../shell/sizeClass'
import type { PanelCtx, WorkspaceId } from '../shell/types'
import { useFollowBoxMode } from '../entry'
import { Wizard } from '../setup/Wizard'
import { useWizardOpen } from '../setup/state'
import { layerSettingKey } from '../sky/views'
import { registerDeepSkyPanels } from './panels'
import { registerFleet } from '../fleet/register'
import { homeOrigin } from '../fleet/home'
import { BetaBadge } from '../fleet/Beta'
import { RigSwitcher } from '../fleet/Switcher'
import { setScopeName } from '../fleet/scopeName'
import { HOME_ONLY_PANELS, keyProblemText, managed, scopeHref, useKeyProblem } from '../fleet/managed'
import { DroppedNotice, NarrowChoice } from '../fleet/Narrow'
import { OwnPage, ScopeMonitor } from '../fleet/ScopeMonitor'
import { manageable } from '../fleet/nights'
import { NightPair } from '../fleet/NightPair'
import { scopesOf, useFleet } from '../fleet/store'
import { startPlans } from './plan/api'
import { useSingleExposures } from './singleExposures'
import { activeRun } from './plan/run'
import { useNightStatus } from './NightStatus'
import { runBarState } from './runbar/state'
import { GLOVES_KEY, registerDeepSkySettings } from './settings'
import './deepsky.css'
import { GuidingAssistant } from './guiding/Assistant'
import { useAssistantOpen } from './guiding/assistantStore'


registerDeepSkyPanels()
registerDeepSkySettings()
const loaded = loadDeviceSettings([LAYOUT_KEY, GLOVES_KEY, 'workspace', layerSettingKey('plan'), 'targets.view'])

export function DeepSkyApp() {
  useLanguage()
  useRegistry()
  const [ready, setReady] = useState(false)
  useEffect(() => { void loaded.then(() => setReady(true)) }, [])
  // the plans (and the one-time migration of the old device setting to Plan 1) load with the app, not with a panel
  useEffect(() => { startPlans() }, [])
  const { status, connected } = useStatus()
  const { data: storage } = useStorage()
  // nothing is switched on another box's camera by itself
  useSingleExposures(managed ? null : status)
  const night = useNightStatus(status, storage?.current ?? null)
  const [saved] = useSaved(status)
  const [filesOpen, setFilesOpen] = useState(false)
  const [calOpen, setCalOpen] = useState(false)
  const [theme, setTheme] = useSetting<Theme>('ui.theme', 'night')
  useEffect(() => { applyTheme(theme) }, [theme])
  const [gloves] = useDeviceSetting(GLOVES_KEY, false)
  const screen = useScreen(gloves)
  const layout = useLayout(screen.size, screen.orientation)
  const [lastWs, setLastWs] = useDeviceSetting<WorkspaceId>('workspace', 'monitor')
  // the Sky sheet is not part of deep sky (ADR 0084): an old link `#sky[/id]` lands in Targets with the object selected
  const sky = useSkyRoute()
  useEffect(() => {
    if (!sky.open) return
    // a phone has no map (status and rescue only): the link lands on the status, which says where the map is
    const phone = screen.size === 'phone'
    if (phone) noteMapLink()
    else if (sky.id) setSelection('plan', sky.id)
    window.history.replaceState(null, '', window.location.pathname + window.location.search + (phone ? '' : '#/plan'))
    window.dispatchEvent(new HashChangeEvent('hashchange'))
  }, [sky.open, sky.id]) // eslint-disable-line react-hooks/exhaustive-deps
  // Settings is an overlay: the route underneath stays
  const route = parseRoute(useHash())
  const last = useRef<Route | null>(null)
  if (route) last.current = route
  const at: Route = route ?? last.current ?? { at: 'workspace', ws: lastWs }
  const ws = at.at === 'workspace' ? at.ws : lastWs
  const atWs = at.at === 'workspace' ? at.ws : null
  useEffect(() => { if (ready && atWs && atWs !== lastWs) setLastWs(atWs) }, [ready, atWs, lastWs, setLastWs])
  const wizardOpen = useWizardOpen(status)
  const assistantOpen = useAssistantOpen()
  const fleet = !!status?.fleet
  useEffect(() => { if (fleet) registerFleet() }, [fleet])
  // several scopes this page can run: Monitor can show them side by side
  const boxes = useFleet(fleet)
  const canSide = manageable(boxes).length > 1
  // a box with no other computer looks as it always did: the switcher, the Scopes tab and the Beta label come with a second computer, or on the All scopes screen (Settings, Box has the way in)
  const fleetShown = fleet && (scopesOf(boxes).length > 1 || route?.at === 'fleet' || !!managed || !!homeOrigin())
  // the scope's name in the words of Start, Stop and the like is for a page that has several to tell apart
  setScopeName(fleetShown ? status?.rig?.setup || status?.box?.name || managed?.name || null : null)
  const [side, setSide] = useState(false)
  // two nights side by side need a laptop's width (mockup 13)
  const [sideNights, setSideNights] = useState(false)
  const wide = screen.size === 'laptop' || screen.size === 'desktop'
  // what would open this box's settings (a panel's "Open Site and clock") says where the other box's are
  const hash = useHash()
  useEffect(() => { if (managed && hash.startsWith('#settings')) goTo('#/equipment') }, [hash])
  // A narrow window never changes the box by itself: it says which box the page is on and asks (ADR 0093). Widened and narrowed again, it asks again.
  const [stays, setStays] = useState(false)
  useEffect(() => { if (screen.size !== 'phone') setStays(false) }, [screen.size])
  const keyWhy = keyProblemText(useKeyProblem())
  useFollowBoxMode(status, wizardOpen)
  if (!ready) return null

  const ctx: Omit<PanelCtx, 'region'> = {
    status, size: screen.size, orientation: screen.orientation, density: screen.density, phone: screen.size === 'phone',
    // the box decides what a request may do; the roles of added boxes arrive with pairing
    role: 'controller', link: { state: connected ? 'live' : 'lost' },
  }
  const openFiles = () => { closeSettings(); setFilesOpen(true) }
  const fp = status?.filter_plan?.phase === 'running' && activeRun(status) ? status.filter_plan : null
  const runLine = fp ? t('shell.run_frames', { state: t(`runbar.state_${runBarState(status, null)}`).toLocaleUpperCase(), done: String(fp.frames_done), total: String(fp.frames_total) }) : null
  return (
    <Shell
      runLine={runLine}
      badge={<BetaBadge className="tb-beta" />}
      cover={status && assistantOpen && atWs === 'monitor' ? <GuidingAssistant status={status} /> : null}
      rigMenu={fleetShown ? (rig) => <RigSwitcher>{rig}</RigSwitcher> : undefined}
      instead={screen.size === 'phone' || route?.at === 'fleet' || route?.at === 'kit' ? undefined
        : ws === 'monitor' && (managed || (side && canSide)) ? <ScopeMonitor all={side} tz={status?.server_tz?.name} />
        : ws === 'sequence' && sideNights && canSide && wide ? <NightPair c={{ ...ctx, region: 'main', workspace: 'sequence' }} />
        : managed && (ws === 'equipment' || ws === 'logs') ? <OwnPage what={ws} /> : undefined}
      without={managed ? HOME_ONLY_PANELS : undefined}
      off={managed ? { equipment: t('fleet.on_box', { name: managed.name }), logs: t('fleet.on_box', { name: managed.name }) } : undefined}
      extra={screen.size === 'phone' ? (
        // a phone's header names the box when there is more than one to mistake it for
        managed ? <button type="button" className="tb-chip fleet-managed" data-testid="fleet-managed" onClick={() => setStays(false)}>{t('fleet.on_box', { name: managed.name })}</button>
          : fleet && scopesOf(boxes).length > 1 && status?.box?.name ? <b className="tb-chip fleet-here" data-testid="fleet-here">{t('fleet.on_box', { name: status.box.name })}</b> : null
      ) : <>
        {managed && <a className="tb-chip fleet-managed" data-testid="fleet-managed" href={scopeHref(null)} title={t('fleet.back_to_this_box')}>{t('fleet.managed_chip', { name: managed.name })}</a>}
        {canSide && ws === 'monitor' && <button type="button" className="tb-chip" data-testid="fleet-side" aria-pressed={side} onClick={() => setSide(!side)}>{t('fleet.side_by_side')}</button>}
        {canSide && wide && ws === 'sequence' && <button type="button" className="tb-chip" data-testid="fleet-side-nights" aria-pressed={sideNights} onClick={() => setSideNights(!sideNights)}>{t('fleet.side_by_side')}</button>}
      </>}
      status={status} connected={connected} ctx={ctx} layout={layout} route={at} ws={ws}
      logo={theme === 'red' ? '/logo-mark-red.svg' : '/logo-mark.svg'}
      themeLabel={theme === 'day' ? t('app.switch_to_the_night_theme') : theme === 'night' ? t('app.switch_to_the_red_theme') : t('app.switch_to_the_daylight_theme')}
      onTheme={() => setTheme(nextTheme(theme))}
      onSettings={(id) => (managed ? goTo('#/equipment') : openSettings(id))}
      badges={fleetShown ? { scopes: <BetaBadge /> } : undefined}
      attention={status?.plan_run?.hfr_rise && !grewOf(status)?.silenced ? ['monitor'] : []}
      kit={<Kit ctx={ctx} panel={at.at === 'kit' ? at.panel : null} />}
      statusBar={managed ? <div className="sbar" role="status"><span className="sbar-btn"><span className="sbar-idle" data-testid="fleet-served">{keyWhy ?? t('fleet.served_by', { name: managed.name })}</span></span></div> : <StatusBar status={status} connected={connected} storage={storage?.current ?? null} saved={saved} onRecordTab={false} coolerOnScreen={at.at === 'workspace' && at.ws === 'equipment'} deepsky night={night}
        onAction={(a) => { if (a.go === 'files') openFiles(); else if (a.go === 'calibration') setCalOpen(true); else if (a.go === 'security' || a.go === 'storage') openSettings(a.go); else if (a.go === 'secure') openSettings('secure-address'); else if (a.go === 'monitor') goTo('#/monitor'); else if (a.go === 'camera') goTo('#/equipment'); else if (a.go === 'wifi' || a.go === 'computer') openSettings(a.go); else openSettings('box') }} />}
      overlays={<>
        {managed && screen.size === 'phone' && !stays && <NarrowChoice name={managed.name} onStay={() => setStays(true)} />}
        {!managed && <DroppedNotice />}
        <AccessLayer status={managed ? null : status} />
        {!managed && <>
          <CalSignal status={status} />
          <Wizard status={status} onTour={() => { /* the guided tour is the solar screen's */ }} onCamera={() => goTo('#/equipment')} />
          <SettingsShell mode="deepsky" status={status} storage={storage} openFiles={openFiles} />
          {filesOpen && <FileManagerScreen status={status} onClose={() => setFilesOpen(false)} />}
          {calOpen && <DarksFlatsSheet status={status} onClose={() => setCalOpen(false)} />}
        </>}
      </>}
    />
  )
}
