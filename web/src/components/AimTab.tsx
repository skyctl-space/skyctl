import { Fragment, useEffect, useState } from 'react'
import { ShowSimulators, useShowSimulators } from './simulators'
import { api, Status, reportError } from '../api'
import { Disclosure, ErrorLine, Section, Switch, ToneIcon, useAction } from './ui'
import { useSetting } from '../settings'
import { openCard, useCard } from '../pictureCard'
import { DeviceCard, portLabel } from './DeviceCard'
import { InlineConfirm } from './InlineConfirm'
import { useDatasheet } from '../datasheet'
import { onWindows } from '../platform'
import { isSun, noun, profileForTarget, profileOf, PROFILES } from '../profile'
import { Term } from './Term'
import { locate, SiteChoices } from './SiteHelp'
import { SyncPanel } from './SyncPanel'
import { azDeg, dms, hms, meridianText } from './MountPosition'
import { mountClockSummary, placeText, sendReason, spanWords, timeText } from '../mountclock'

type Port = { path: string; label: string; driver?: string; model?: string }

/** `windows`: the server runs on Windows, where there is no Bluetooth (ADR 0094). */
export function MountConnect({ windows = false }: { windows?: boolean }) {
  const [drivers, setDrivers] = useState<string[]>([])
  const [showSim] = useShowSimulators()
  const [driver, setDriver] = useSetting('mount.driver', 'zwo')
  const [device, setDevice] = useSetting('mount.device', '')
  const [typed, setTyped] = useState('')
  const [ports, setPorts] = useState<Port[]>([])
  const [probing, setProbing] = useState(false)
  const [transport, setTransport] = useSetting<'usb' | 'ble'>('mount.transport', 'usb')
  const [bleAddr, setBleAddr] = useSetting('mount.ble_address', '')
  const [found, setFound] = useState<{ address: string; name: string; rssi: number | null }[] | null>(null)
  const [scanning, setScanning] = useState(false)
  const { err, busy, run } = useAction()
  const scanBle = () => run(async () => {
    setScanning(true)
    try {
      const d = await api<{ address: string; name: string; rssi: number | null }[]>('GET', '/mount/scan')
      setFound(d)
      if (d.length && !d.some((x) => x.address === bleAddr)) setBleAddr(d[0].address)
    } finally { setScanning(false) }
  })
  useEffect(() => { api<string[]>('GET', '/mount/drivers').then(setDrivers).catch((e) => reportError(e, t('aimtab.listing_the_mount_drivers'))) }, [])
  // Lists the serial ports at once, then asks each one (read-only) which mount is behind it, so nobody has to know a device path or a driver name.
  const scan = async () => {
    setProbing(true)
    try {
      const plain = await api<Port[]>('GET', '/mount/ports')
      setPorts(plain)
      const p = await api<Port[]>('GET', '/mount/detect')
      setPorts(p)
      const saved = p.find((x) => x.path === device)
      const known = saved?.driver ? saved : p.find((x) => x.driver)
      // adopt a recognised mount; otherwise keep a saved path that still exists, or take the first port
      if (known?.driver && (known.path !== device || driver !== known.driver)) { setDevice(known.path); setDriver(known.driver) }
      else if (!saved) setDevice(p[0]?.path ?? '')
    } catch (e) { reportError(e as Error, t('aimtab.looking_for_the_mount')) } finally { setProbing(false) }
  }
  useEffect(() => { void scan() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  const ble = driver === 'zwo' && transport === 'ble' && !windows
  // a mount that was used before and is plugged in again: one button, the form behind "Change mount" (nothing is chosen for anyone: only what the app already remembers)
  const known = !ble && driver !== 'simulator' ? ports.find((p) => p.path === device && p.driver === driver && p.model) : undefined
  const connect = () => run(() => api('POST', '/mount/connect', ble ? { driver, transport: 'ble', device: bleAddr } : { driver, device: driver === 'simulator' ? null : device }))
  const connectLabel = busy && ble ? t('aimtab.connecting_over_bluetooth') : known ? t('aimtab.connect_model_driver', { model: known.model, driver: driver === 'zwo' ? t('aimtab.usb_cable_2') : '' }) : t('aimtab.connect_mount')
  const connectBtn = (
    <button type="button" data-tour="connect" className="primary wide" disabled={busy || scanning || (ble && !bleAddr)} onClick={connect}>{connectLabel}</button>
  )
  const form = (
    <>
      <div className="field-pair">
        <div className="field">
          <label htmlFor="mount-driver">{t('aimtab.mount')}</label>
          <select id="mount-driver" value={driver} onChange={(e) => setDriver(e.target.value)}>
            {(drivers.length ? drivers : ['zwo', 'simulator']).filter((d) => showSim || d !== 'simulator' || d === driver).map((d) => <option key={d}>{d}</option>)}
          </select>
        </div>
        {driver === 'zwo' && (
          <div className="field">
            <label htmlFor="mount-transport">{t('aimtab.connection')}</label>
            <select id="mount-transport" value={windows ? 'usb' : transport} aria-describedby={windows ? 'mount-ble-why' : undefined} onChange={(e) => setTransport(e.target.value as 'usb' | 'ble')}>
              <option value="usb">{t('aimtab.usb_cable')}</option>
              <option value="ble" disabled={windows}>{t('aimtab.bluetooth')}</option>
            </select>
          </div>
        )}
      </div>
      <ShowSimulators id="mount-sim" />
      {driver === 'zwo' && windows && <p className="hint-text gate-why" id="mount-ble-why" role="note">{t('windows.bluetooth')}</p>}
      {ble && (
        <div className="field">
          <div className="btnrow tight">
            <button type="button" className="grow" disabled={busy || scanning} onClick={scanBle}>{scanning ? t('aimtab.scanning_about_6_s') : t('aimtab.scan_for_mounts')}</button>
          </div>
          {found && found.length > 0 && (
            <ul className="mount-found" role="radiogroup" aria-label={t('aimtab.mounts_found')}>
              {found.map((d) => (
                <li key={d.address}>
                  <button type="button" role="radio" aria-checked={bleAddr === d.address} className="mount-pick" onClick={() => setBleAddr(d.address)}>
                    <MountMark />
                    <span className="mp-name">{d.name}</span>
                    <SignalBars rssi={d.rssi} />
                    <span className="mp-state">{bleAddr === d.address ? t('aimtab.selected') : t('aimtab.select')}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {found && found.length === 0 && <div className="hint-text">{t('aimtab.no_mount_found')}</div>}
          <div className="hint-text">{t('aimtab.press_the_mount_s_pairing')}</div>
        </div>
      )}
      {driver !== 'simulator' && !ble && (
        <div className="field">
          <label id="mount-ports-label">{t('aimtab.usb_mount')}</label>
          {ports.length > 0 && (
            <ul className="mount-found" role="radiogroup" aria-labelledby="mount-ports-label">
              {ports.map((p) => (
                <li key={p.path}>
                  <button type="button" role="radio" aria-checked={device === p.path} className="mount-pick" onClick={() => { setDevice(p.path); if (p.driver) setDriver(p.driver) }}>
                    <MountMark />
                    <span className="mp-name">{p.model ?? (probing ? t('aimtab.looking') : t('aimtab.a_serial_device_no_mount'))}<span className="mp-sub">{portLabel(p.path) === p.path ? '' : portLabel(p.path)}</span></span>
                    <span className="mp-state">{device === p.path ? t('aimtab.selected') : t('aimtab.select')}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          <div className="btnrow tight">
            <button type="button" className="grow" disabled={probing} onClick={() => void scan()}>{probing ? t('aimtab.looking_for_the_mount_2') : t('aimtab.find_my_mount')}</button>
          </div>
        </div>
      )}
    </>
  )
  // under the button, so the button stays on the first screen of a phone
  const formRest = driver !== 'simulator' && !ble && (
    <>
      {ports.length === 0 && !probing && <div className="hint-text">{t('aimtab.no_serial_devices_found_is')}</div>}
      {ports.length > 0 && !probing && !ports.some((p) => p.driver) && <div className="hint-text">{t('aimtab.the_mount_did_not_answer')}</div>}
      {/* a path read from the box carries the adapter's serial number: the field shows only what the person types */}
      <Disclosure title={t('aimtab.type_a_device_path')} summary={(portLabel(device) === device ? '' : portLabel(device)) || ''}>
        <input id="mount-device" aria-label={t('aimtab.serial_device_path')} value={typed} onChange={(e) => { setTyped(e.target.value); setDevice(e.target.value) }} />
      </Disclosure>
    </>
  )
  const notes = driver === 'skywatcher' ? t('aimtab.sky_watcher_mounts_tried_on')
    : driver === 'onstep' ? t('aimtab.onstep_mounts_the_ml_astro')
    : driver === 'ioptron' ? t('aimtab.ioptron_mounts_cem70_series_and')
    : driver === 'celestron' ? t('aimtab.celestron_mounts_through_the_hand')
    : null
  return (
    <Section title={t('aimtab.connect_the_mount')} error={err}>
      {known ? (
        <>
          {connectBtn}
          <Disclosure title={t('aimtab.change_mount')} summary={driver === 'zwo' ? t('aimtab.zwo_usb_cable') : driver}>{form}{formRest}</Disclosure>
        </>
      ) : (
        <>
          {form}
          {/* the button that decides it sits right under the fields, above the long driver notes */}
          {connectBtn}
          {formRest}
        </>
      )}
      {notes && <Disclosure title={t('aimtab.about_this_driver')} summary={driver}><p className="hint-text">{notes}</p></Disclosure>}
    </Section>
  )
}

/** How far the Sun is from the frame centre and which way to push (the original Centering panel, reduced to what you read at the eyepiece). */
function Framing({ status }: { status: Status }) {
  const cam = status.camera
  const sun = status.sun
  if (!cam || !sun?.partial || sun.radius <= Math.min(cam.width, cam.height) / 2) return null
  return (
    <Disclosure title={t('aimtab.framing_a_region_of_interest')}>
      <p className="hint-text">
        {t('aimtab.only_part_of_the_disc')}{' '}{sun.pos.x < 0 || sun.pos.x > cam.width || sun.pos.y < 0 || sun.pos.y > cam.height ? t('aimtab.outside_of') : t('aimtab.near_the_edge_of')}{' '}{rich('aimtab.the_frame_slew_the_region')}</p>
    </Disclosure>
  )
}

/**
 * Where the object is in the picture, as a neutral fact. Framing is the person's choice (and on a ZWO mount the app corrects for the distance from the
 * middle), so nothing here says "off centre" or what to move. While the mount slews the number means nothing, so it says only that.
 */
function FrameReadout({ status }: { status: Status }) {
  const cam = status.camera
  const sun = status.sun
  if (!cam) return null
  const word = noun(profileOf(status))
  const Word = word[0].toUpperCase() + word.slice(1)
  const slewing = !!status.goto || !!status.mount?.slewing
  const px = sun ? Math.hypot(cam.width / 2 - sun.pos.x, cam.height / 2 - sun.pos.y) : 0
  return (
    <div className={`frame-readout hint-text ${slewing || !sun ? 'muted' : ''}`} role="status" aria-live="polite">
      {slewing ? t('aimtab.slewing') : !sun ? t('aimtab.no_word_in_the_picture', { word }) : t('aimtab.word_px_px_from_the', { Word, px: px.toFixed(0) })}
    </div>
  )
}

/** A plain equatorial mount, drawn: tripod stub, head, counterweight bar and the telescope saddle. */
function MountMark() {
  return (
    <svg className="mp-icon" viewBox="0 0 32 32" width="28" height="28" aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <path d="M11 28h10M13 28l1.5-6h3L19 28" /><path d="M14.5 22l-2.5-8 8-3 3 8z" /><path d="M9 9l14-4M11 5.5l12-3.5" /><circle cx="22" cy="12" r="1.6" />
    </svg>
  )
}

/** Signal strength as four bars; the dBm is in the label for screen readers, the picture is for people. */
function SignalBars({ rssi }: { rssi: number | null }) {
  const n = rssi == null ? 0 : rssi >= -60 ? 4 : rssi >= -70 ? 3 : rssi >= -80 ? 2 : 1
  return (
    <span className="mp-bars" role="img" aria-label={rssi == null ? t('aimtab.signal_unknown') : t('aimtab.signal_rssi_dbm_number_of', { rssi, number: n })}>
      {[1, 2, 3, 4].map((i) => <i key={i} className={i <= n ? 'on' : ''} style={{ height: `${i * 4 + 2}px` }} />)}
    </span>
  )
}

/** "ZWO AM3 on /dev/serial/by-id/usb-ZWO_…" -> "ZWO AM3": the device path is noise on a phone. */
const shortInfo = (s: string) => s.replace(/ on \/dev\/\S+/, '')

/**
 * The Mount header: the one place that owns the mount's name, its link and state, tracking and the rate. The datasheet at the foot and the Track tab read
 * the same status field; nothing else on the tab says "tracking" again.
 */
/** `ask`: a change of tracking is confirmed in place first (the deep-sky screen: the route moves the mount). */
/** `aim`: the Aim tab's own form (ADR 0078): the name and the link are in the Setup group's datasheet row and the rate is its own Setup row, so only the tracking switch, a state line when something is off and the rate advice stay up here. */
export function MountHeader({ status, parked, ask, aim }: { status: Status; parked: boolean; ask?: boolean; aim?: boolean }) {
  const { err, run } = useAction()
  const [pending, setPending] = useState<{ enabled?: boolean; rate?: 'solar' | 'lunar' | 'sidereal' } | null>(null)
  const track = (body: { enabled?: boolean; rate?: 'solar' | 'lunar' | 'sidereal' }) => (ask ? setPending(body) : void run(() => api('POST', '/mount/tracking', body)))
  const m = status.mount!
  const wantRate = PROFILES.find((x) => x.id === profileOf(status))?.rate ?? null
  const rate = m.rate ?? 'solar'
  // found tracking at a rate the mount cannot tell and the app never recorded: no rate is shown, none is pressed (issues #368, #585)
  const unknown = m.rate_source === 'unknown'
  const tags: { t: string; tone?: 'ok' | 'warn' | 'info' }[] = [
    ...(m.link && !aim ? [{ t: m.link === 'ble' ? t('aimtab.bluetooth') : 'USB', tone: m.link_up === false ? ('warn' as const) : undefined }] : []),
    ...(m.link_up === false ? [{ t: t('aimtab.link_lost'), tone: 'warn' as const }] : []),
    ...(m.slewing ? [{ t: t('aimtab.slewing_2'), tone: 'info' as const }] : []),
    ...(m.at_home ? [{ t: t('aimtab.at_home') }] : []),
    ...(m.park === 'parked' ? [{ t: t('aimtab.parked'), tone: 'warn' as const }] : m.park === 'parking' ? [{ t: t('aimtab.parking'), tone: 'warn' as const }] : []),
    ...(m.alt_az ? [{ t: 'Alt-az' }] : []),
  ]
  return (
    <Section error={err}>
      {(!aim || tags.length > 0) && (
        <div className="mount-head" data-tour="mount-head">
          {!aim && <div className="mh-name"><b>{shortInfo(m.info)}</b></div>}
          <ul className="mh-state" aria-label={t('aimtab.mount_state')}>
            {tags.map((x) => <li key={x.t}>{x.tone && x.tone !== 'info' && <ToneIcon tone={x.tone} size={12} />}{x.t}</li>)}
          </ul>
        </div>
      )}
      <Switch label={unknown ? t('aimtab.tracking_rate_unknown') : t('aimtab.rate_name_tracking', { RATE_NAME: RATE_NAME[rate] })} checked={m.tracking} disabled={parked} onChange={(on) => track({ enabled: on })}
        hint={aim && m.pointing_offset ? t('aimtab.side_of_the_pier', { side: sideWord(m.pointing_offset.side) }) : undefined} />
      {!aim && <RatePicker status={status} parked={parked} track={track} />}
      {wantRate && (unknown || wantRate !== rate) && !parked && (
        <div className="needs" role="note">
          {m.tracking ? t('aimtab.tracking_is_rate_name_switch', { RATE_NAME: RATE_NAME[rate], RATE_FOR: RATE_FOR[wantRate] }) : t('aimtab.rate_is_name_suits', { RATE_NAME: RATE_NAME[rate], RATE_FOR: RATE_FOR[wantRate] })}
          {/* the rate only, never the tracking switch: a mount at home or idle must not move because of advice (the next tracking start or Go to uses the rate) */}
          <div className="btnrow tight"><button type="button" className="grow" onClick={() => track({ rate: wantRate })}>{m.tracking ? t('aimtab.switch_to_rate_name', { RATE_NAME: RATE_NAME[wantRate] }) : t('aimtab.use_rate_name', { RATE_NAME: RATE_NAME[wantRate] })}</button></div>
        </div>
      )}
      {pending && (
        <InlineConfirm label={t('confirm.tracking_label')} action={t('confirm.tracking_do')} onCancel={() => setPending(null)}
          text={pending.rate ? t('confirm.tracking_rate', { rate: RATE_NAME[pending.rate] }) : t(pending.enabled ? 'confirm.tracking_on' : 'confirm.tracking_off')}
          onConfirm={() => { const body = pending; setPending(null); void run(() => api('POST', '/mount/tracking', body)) }} />
      )}
    </Section>
  )
}

const sideWord = (s: string) => (s === 'east' ? t('aimtab.side_east') : t('aimtab.side_west'))

/** The Solar, Lunar, Star buttons and what is known about the rate (a rate the mount cannot tell, SkyCtl's own record of it). */
function RatePicker({ status, parked, track }: { status: Status; parked: boolean; track: (b: { enabled?: boolean; rate?: 'solar' | 'lunar' | 'sidereal' }) => void }) {
  const m = status.mount!
  const rate = m.rate ?? 'solar'
  const unknown = m.rate_source === 'unknown'
  return (
    <>
      <div className="seg" role="group" aria-label={t('aimtab.tracking_rate')}>
        {(['solar', 'lunar', 'sidereal'] as const).map((r) => (
          <button key={r} type="button" className={!unknown && rate === r ? 'on' : ''} aria-pressed={!unknown && rate === r} disabled={parked || !!m.rate_on_hand_control} aria-describedby={m.rate_on_hand_control ? 'why-rate' : undefined} onClick={() => track({ rate: r })}>{RATE_NAME[r]}</button>
        ))}
      </div>
      {unknown && !m.rate_on_hand_control && <p className="hint-text" role="note">{t('aimtab.the_rate_is_not_known_choose')}</p>}
      {m.rate_on_hand_control && <p className="hint-text" role="note" id="why-rate">{t('aimtab.rate_on_hand_control')}</p>}
      {m.rate_record_unix != null && <p className="hint-text" role="note">{t('aimtab.the_rate_name_rate_shown', { RATE_NAME: RATE_NAME[rate].toLowerCase() })}{' '}{formatTime(new Date(m.rate_record_unix * 1000), { year: 'numeric', month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' })}{t('aimtab.this_mount_cannot_report_its')}</p>}
    </>
  )
}

/** The tracking rate as a row of the Aim tab's Setup group (decision 8): the choice is here, the advice when it does not fit the profile stays under the tracking switch. */
function TrackingRateRow({ status, parked }: { status: Status; parked: boolean }) {
  const { err, run } = useAction()
  const m = status.mount!
  const rate = m.rate ?? 'solar'
  const unknown = m.rate_source === 'unknown'
  return (
    <Disclosure tour="rate" title={t('aimtab.tracking_rate')} summary={unknown ? t('aimtab.rate_not_known') : RATE_NAME[rate]}>
      <RatePicker status={status} parked={parked} track={(body) => void run(() => api('POST', '/mount/tracking', body))} />
      <ErrorLine error={err} />
    </Disclosure>
  )
}

/** Where the mount says it points (decision 19: the Mount position widget is gone; the numbers are a row here). */
function WherePoints({ status }: { status: Status }) {
  const p = status.mount?.pointing
  const mer = meridianText(status)
  const hm = (h: number) => hms(h).replace(/ \d\ds$/, '')
  const summary = p ? t('aimtab.where_summary', { ra: hm(p.ra_hours), dec: dms(p.dec_deg) }) : t('aimtab.where_not_reported')
  return (
    <Disclosure tour="where" title={t('aimtab.where_it_points')} summary={summary}>
      {p ? (
        <dl className="where-grid">
          <dt>{t('aimtab.where_ra')}</dt><dd>{hms(p.ra_hours)}</dd>
          <dt>{t('aimtab.where_dec')}</dt><dd>{dms(p.dec_deg)}</dd>
          {p.altitude_deg != null && p.azimuth_deg != null && <><dt>{t('aimtab.where_alt_az')}</dt><dd>{p.altitude_deg.toFixed(0)}° / {azDeg(p.azimuth_deg)}°</dd></>}
        </dl>
      ) : <p className="hint-text">{t('aimtab.where_not_reported_why')}</p>}
      {p && (mer ? <p className={mer.tone === 'warn' ? 'hint-text bad-text' : 'hint-text'}>{mer.text}</p> : <p className="hint-text">{t('mountposition.set_your_site_more_to')}</p>)}
    </Disclosure>
  )
}

/** The site is asked for once, here, while there is none: Go to, Sync, the clock and the flip all need it and only point at this. */
function SiteNeeds({ status, openMore }: { status: Status; openMore?: (focus: string) => void }) {
  const { err, busy, run } = useAction()
  if (status.site) return null
  return (
    <div className="needs" role="note" id="why-site">
      {rich('aimtab.set_your_site_first_go')}<SiteChoices busy={busy} onUse={() => saveMyLocation(run)} onType={openMore && (() => openMore('site'))} />
      <ErrorLine error={err} />
    </div>
  )
}

/** Releases a parked mount (ADR 0074). Nothing moves. Park and Set park position are on the deep-sky Mount panel. */
function Unpark() {
  const { err, busy, run } = useAction()
  return (
    <div className="home">
      <button type="button" className="wide" data-testid="unpark" disabled={busy} onClick={() => run(() => api('POST', '/mount/unpark', { confirm: true }))}>{t('aimtab.unpark')}</button>
      <p className="hint-text">{t('aimtab.unpark_moves_nothing')}</p>
      <ErrorLine error={err} />
    </div>
  )
}

/** Send the mount to its home position, after an explicit confirmation. */
export function SendHome({ status, disabled, reason }: { status: Status; disabled: boolean; reason: string | null }) {
  const [ask, setAsk] = useState(false)
  const { err, busy, run } = useAction()
  if (!status.mount) return null
  // a Sky-Watcher whose link was lost may have been switched on again away from home: Home goes to where it was switched on (issue #600)
  const doubt = !!status.mount.power_on_doubt
  return (
    <div className="home">
      {!ask ? (
        <button type="button" className="wide" disabled={disabled} aria-describedby={disabled && reason ? 'why-home' : undefined} onClick={() => setAsk(true)}>{t('aimtab.send_home')}</button>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={t('aimtab.send_the_mount_home')}>
          <p>{t('aimtab.the_mount_will_slew_to')}</p>
          {doubt && <p role="note" className="gate-why">{t('aimtab.home_goes_to_the_position_it_was_switched_on')}</p>}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>{t('aimtab.cancel')}</button>
            <button type="button" className="danger grow" disabled={busy || disabled} onClick={() => run(async () => { await api('POST', '/mount/home', doubt ? { confirm: true, switched_on_at_home: true } : { confirm: true }); setAsk(false) })}>{doubt ? t('aimtab.send_home_it_was_switched_on_at_home') : t('aimtab.send_home')}</button>
          </div>
        </div>
      )}
      {disabled && reason && <div className="gate-why hint-text" id="why-home">{reason}</div>}
      <ErrorLine error={err} />
      {status.mount.can_search_home && <SearchHome disabled={disabled} />}
    </div>
  )
}

/** Not the same as Send home: this finds the mount's mechanical zero with its homing sensors and makes it the new zero position. */
function SearchHome({ disabled }: { disabled: boolean }) {
  const [ask, setAsk] = useState(false)
  const { err, busy, run } = useAction()
  return (
    <div className="home">
      {!ask ? (
        <button type="button" className="wide" disabled={disabled} onClick={() => setAsk(true)}>{t('aimtab.search_home')}</button>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={t('aimtab.search_for_the_home_position')}>
          <p>{rich('aimtab.the_mount_will_move_both')}</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>{t('aimtab.cancel')}</button>
            <button type="button" className="danger grow" disabled={busy || disabled} onClick={() => run(async () => { await api('POST', '/mount/search-home', { confirm: true }); setAsk(false) })}>{t('aimtab.search_home_2')}</button>
          </div>
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/** One tap saves where this phone is as the site (the browser only shares its location on a secure page; the failure is said in the block that asked). */
function saveMyLocation(run: (f: () => Promise<unknown>) => unknown) {
  void run(async () => { const p = await locate(); await api('PUT', '/site', p) })
}

/** The Go to top speed of a Sky-Watcher mount (issue #678). Always shown; greyed with its reason where it does not apply (ADR 0021). Nothing moves. */
const GOTO_CHOICES = [16, 64, 128, 200, 400, 800]
function GotoSpeed({ status }: { status: Status }) {
  const { err, busy, run } = useAction()
  const g = status.mount?.goto_speed
  const word = (x: number) => (x === 0 ? t('aimtab.goto_speed_own') : t('aimtab.goto_speed_x', { x }))
  const reason = !g ? t('aimtab.goto_speed_no') : !g.applies ? t('aimtab.goto_speed_unverified') : status.capture.state !== 'idle' ? t('aimtab.not_while_recording') : null
  const choices = g ? [...(g.default === 0 ? [0] : []), ...GOTO_CHOICES.filter((x) => x <= g.max), ...(GOTO_CHOICES.includes(g.x) || g.x === 0 ? [] : [g.x])].sort((a, b) => a - b) : []
  return (
    <Disclosure title={t('aimtab.goto_speed_title')} summary={g ? word(g.x) : t('aimtab.goto_speed_none')}>
      <div className="mountclock">
        <label className="field">
          <span>{t('aimtab.goto_speed_title')}</span>
          <select value={g?.x ?? ''} disabled={busy || !!reason} aria-describedby={reason ? 'why-gotospeed' : undefined}
            onChange={(e) => run(() => api('PUT', '/mount/goto-speed', { x: Number(e.target.value) }))}>
            {!g && <option value="">{t('aimtab.goto_speed_none')}</option>}
            {choices.map((x) => <option key={x} value={x}>{word(x)}{x === g?.default ? ` (${t('aimtab.goto_speed_default')})` : ''}</option>)}
          </select>
        </label>
        {reason && <div className="gate-why hint-text" id="why-gotospeed">{reason}</div>}
        <ErrorLine error={err} />
      </div>
    </Disclosure>
  )
}

/** What the mount itself holds as its site and time, next to the Pi's, and a button that sends the Pi's (nothing moves). */
function MountClock({ status, focus, onOpen }: { status: Status; focus?: { id: string; nonce: number } | null; /** tells the notes sheet whether this section is open, so it does not offer a second Send */ onOpen?: (open: boolean) => void }) {
  const { err, busy, run } = useAction()
  const [open, setOpen] = useState(focus?.id === 'clock')
  useEffect(() => { if (focus?.id === 'clock') setOpen(true) }, [focus?.nonce]) // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { onOpen?.(open); return () => onOpen?.(false) }, [open]) // eslint-disable-line react-hooks/exhaustive-deps
  const m = status.mount!
  const st = m.site_time
  const ntp = status.clock?.ntp_synchronized
  const reason = sendReason(status)
  const zone = st?.pi.utc_offset_minutes ?? null
  const row = (label: string, mine: string, pi: string) => (
    <tr><th scope="row">{label}</th><td>{mine}</td><td>{pi}</td></tr>
  )
  return (
    <Disclosure tour="clock" title={t('aimtab.mount_time_and_place')} open={open} onToggle={setOpen} summary={<span className="mc-sum">{mountClockSummary(status)}</span>}>
      <div className="mountclock">
        {!st ? (
          <p className="hint-text">{t('aimtab.this_mount_cannot_report_its_2')}{m.can_set_site_time && t('aimtab.it_keeps_the_ones_the')}</p>
        ) : (
          <>
            <table className="clocktable">
              <thead><tr><td /><th scope="col">{t('aimtab.mount')}</th><th scope="col">{t('aimtab.pi')}</th></tr></thead>
              <tbody>
                {row(t('aimtab.time'), timeText(st.mount, zone), timeText(st.pi, zone))}
                {row(t('aimtab.place'), placeText(st.mount), placeText(st.pi))}
              </tbody>
            </table>
            <p className="hint-text" role="status">{st.why}</p>
          </>
        )}
        <p className="hint-text">{t('aimtab.pi_clock_goto', { state: ntp === true ? t('aimtab.synchronised_to_a_time_server') : ntp === false ? t('aimtab.not_synchronised_to_a_time') : t('aimtab.synchronisation_unknown') })}</p>
        <button type="button" className="wide" disabled={busy || !!reason} aria-describedby={reason ? 'why-sendtime' : undefined} onClick={() => run(() => api('POST', '/mount/sync-site-time'))}>{busy ? t('aimtab.sending') : t('aimtab.send_site_and_time_to')}</button>
        {reason && <div className="gate-why hint-text" id="why-sendtime">{reason}</div>}
        <Switch label={t('aimtab.send_them_by_themselves_when')} checked={!!status.mount?.auto_sync_site_time} onChange={(on) => run(() => api('PUT', '/mount/auto-site-time', { enabled: on }))}
          hint={t('aimtab.for_mounts_without_a_clock')} />
        <ErrorLine error={err} />
      </div>
    </Disclosure>
  )
}

/** The mount's pointing offset (ADR 0047): what Go to and the flip add to their target so the object lands in the picture. One row; the details open under it. */
type OffsetOf = { dra_deg: number; ddec_deg: number; age_s: number }
/** What the server adds to the mount's status once the unattended flip has learned the jump (ADR 0079); until then absent, and the block says so. `pointing_offsets` (both sides) is read when the server sends it. */
type MountExtras = { pointing_offsets?: { east?: OffsetOf | null; west?: OffsetOf | null } | null }

/** `block`: the Aim tab's form (decision 4): always open, the side and the age in its head, both sides and the flip jump under the buttons. Without it, the one closed row of the deep-sky Mount panel. */
export function PointingOffset({ status, block }: { status: Status; block?: boolean }) {
  const { err, busy, run } = useAction()
  const [said, setSaid] = useState<string | null>(null)
  const o = status.mount?.pointing_offset
  const age = (s: number) => (s < 90 ? t('aimtab.a_moment') : s < 5400 ? t('aimtab.seconds_min', { seconds: Math.round(s / 60) }) : s < 172800 ? `${Math.round(s / 3600)} h` : t('aimtab.seconds_days', { seconds: Math.round(s / 86400) }))
  const deg = (v: number) => `${v >= 0 ? '+' : '−'}${Math.abs(v).toFixed(2)}°`
  const nums = o ? `${deg(o.dra_deg)}, ${deg(o.ddec_deg)}` : ''
  // the age is the part that gives way on a very narrow phone (it is in the open row too), so the summary stays one line
  const summary = !o ? t('aimtab.not_learned_yet') : <>{o.old ? t('aimtab.old') : ''}{nums}<span className="sum-age">{' '}{t('aimtab.age_s_ago', { age_s: age(o.age_s) })}</span></>
  const altAz = !!status.mount?.alt_az // the offsets are kept per side of the pier, which an alt-az mount has not
  const whyOffset = altAz ? <p className="hint-text" id="why-offset" role="note">{t('aimtab.offset_alt_az')}</p> : null
  const learnNow = (
    <button type="button" className="grow" disabled={busy || altAz} aria-describedby={altAz ? 'why-offset' : undefined} onClick={() => { setSaid(null); run(async () => { const r = await api<{ message?: string }>('POST', '/mount/pointing-offset', { learn: true }); setSaid(r.message ?? null) }) }}>{t('aimtab.learn_now')}</button>
  )
  const whyForget = !o ? <p className="hint-text gate-why" id="why-forget" role="note">{t('aimtab.nothing_to_forget')}</p> : null
  const forget = <button type="button" className="grow" disabled={busy || !o} aria-describedby={!o ? 'why-forget' : undefined} onClick={() => run(() => api('POST', '/mount/pointing-offset', { clear: true }))}>{t('aimtab.forget')}</button>
  if (block) {
    const ex = status.mount as NonNullable<Status['mount']> & MountExtras
    const jump = ex.flip_jump ?? null
    const word = noun(profileOf(status))
    const other = o ? (o.side === 'east' ? 'west' : 'east') : null
    const tag = !o ? t('aimtab.not_learned_yet') : o.derived ? t('aimtab.tag_other_side') : o.old ? t('aimtab.tag_side_old', { side: sideWord(o.side) }) : t('aimtab.tag_side_age', { side: sideWord(o.side), age: age(o.age_s) })
    const tone = !o ? 'info' : o.derived || o.old ? 'warn' : 'ok'
    const rows: { side: 'east' | 'west'; v: OffsetOf | null }[] = (['east', 'west'] as const).map((sd) => ({ side: sd, v: ex.pointing_offsets?.[sd] ?? (ex.pointing_offsets == null && o && !o.derived && o.side === sd ? o : null) }))
    const show = ex.pointing_offsets != null ? rows : rows.filter((r) => r.v)
    const jumpTime = jump ? formatTime(new Date(Date.now() - jump.age_s * 1000), { month: 'short', day: 'numeric', hour: 'numeric', minute: '2-digit' }) : ''
    return (
      <section className="offset-block" data-tour="pointing" aria-label={t('aimtab.pointing_offset')}>
        <div className="ob-head">
          <b>{t('aimtab.pointing_offset')}</b>
          <span className={`ob-tag ${tone}`}><ToneIcon tone={tone} size={11} />{tag}</span>
        </div>
        <p className="ob-nums">{o ? <>{t('aimtab.offset_across_up', { dra: deg(o.dra_deg), ddec: deg(o.ddec_deg) })}{o.derived && other && <span className="mut">{' · '}{t('aimtab.from_the_side', { side: sideWord(other) })}</span>}</> : <span className="mut">{t('aimtab.no_offset_yet')}</span>}</p>
        {(!o || o.derived || o.old) && <p className="hint-text">{t('aimtab.frame_then_learn', { word })}</p>}
        <div className="btnrow tight">{learnNow}{forget}</div>
        {whyForget}
        {whyOffset}
        {said && <div className="hint-text" role="status">{said}</div>}
        <dl className="ob-sides">
          {show.map((r) => <Fragment key={r.side}><dt>{r.side === 'east' ? t('aimtab.east_side') : t('aimtab.west_side')}</dt><dd>{r.v ? <>{deg(r.v.dra_deg)} · {deg(r.v.ddec_deg)} <span className="mut">· {t('aimtab.age_s_ago', { age_s: age(r.v.age_s) }).replace(/^· /, '')}</span></> : <span className="mut">{t('aimtab.side_not_learned')}</span>}</dd></Fragment>)}
          <dt>{t('aimtab.flip_jump')}</dt>
          <dd>{jump ? <>{t('aimtab.jump_values', { ra: deg(jump.dra_deg), dec: deg(jump.ddec_deg) })} <span className="mut">· {t('aimtab.jump_learned', { when: jumpTime })}</span></> : <span className="mut" id="why-jump">{altAz ? t('meridianflip.alt_az_no_flip') : t('aimtab.jump_none')}</span>}</dd>
        </dl>
        <div className="ob-jrow">
          <span className="mut">{t('aimtab.jump_explained')}</span>
          <button type="button" className="sm" disabled={busy || !jump} aria-describedby={!jump ? 'why-jump' : undefined} onClick={() => run(() => api('DELETE', '/mount/flip-jump'))}>{t('aimtab.jump_clear')}</button>
        </div>
        <ErrorLine error={err} />
      </section>
    )
  }
  return (
    <Disclosure tour="pointing" title={t('aimtab.pointing_offset')} summary={summary}>
      <div className="pointing-note">
        <p className="hint-text">{t('aimtab.go_to_and_the_flip')}{' '}<Term id="pointing-offset">{t('aimtab.pointing_offset_2')}</Term>{' '}{t('aimtab.so_the_object_lands_in')}</p>
        {o && (
          <p className="hint-text" role="note">
            {t('aimtab.dra_deg_across_ddec_deg', { dra_deg: deg(o.dra_deg), ddec_deg: deg(o.ddec_deg) })}{' '}{o.derived ? t('aimtab.worked_out_from_the_other') : t('aimtab.learned_age_s_ago_on', { age_s: age(o.age_s), side: o.side })}.
            {o.old && <> <ToneIcon tone="warn" size={12} />{' '}{t('aimtab.it_is_old_frame_the')}</>}
          </p>
        )}
        {(() => {
          const j = status.mount?.flip_jump
          return (
            <p className="hint-text" role="note" data-testid="flip-jump">
              {j ? t('aimtab.flip_jump_learned', { dra: deg(j.dra_deg), ddec: deg(j.ddec_deg), n: j.n, age: age(j.age_s) }) : t('aimtab.flip_jump_none')}
              {j && <> <button type="button" className="tag linkish" disabled={busy} onClick={() => run(() => api('DELETE', '/mount/flip-jump'))}>{t('aimtab.forget_flip_jump')}</button></>}
            </p>
          )
        })()}
        <div className="btnrow tight">{learnNow}{forget}</div>
        {whyForget}
        {whyOffset}
        {said && <div className="hint-text" role="status">{said}</div>}
        <div className="hint-text">{t('aimtab.frame_the_object_as_you')}</div>
        <ErrorLine error={err} />
      </div>
    </Disclosure>
  )
}

/** Slew to where the Sun, Moon or a bright planet is now, then switch tracking on at its rate. Needs a saved site and a trustworthy clock. */
export function GoToSun({ status, disabled, openMore }: { status: Status; disabled: boolean; openMore?: (focus: string) => void }) {
  const [ask, setAsk] = useState(false)
  // what the owner picked in the list; never remembered: a button that moves the mount does not start at an old target
  const [picked, setPicked] = useState<string | null>(null)
  const { err, busy, run } = useAction()
  const clockBad = status.clock?.ntp_synchronized === false
  const bodies = status.sky_targets ?? []
  const prof = profileOf(status)
  // it starts where the profile points: the Sun for the Sun profiles (and Other), the Moon for the Moon profile, and for the planets none (a planet is
  // chosen, the Sun is not assumed). Without a site there is no list and nothing to choose.
  const initial = !bodies.length ? 'sun' : prof === 'moon' ? 'moon' : prof === 'planet' ? '' : 'sun'
  const target = picked ?? initial
  const noTarget = target === ''
  const planet = bodies.find((b) => b.id === target)
  const sky = status.sky_sun
  const name = noTarget ? t('aimtab.a_target') : planet?.name ?? t('aimtab.the_sun')
  const alt = noTarget ? undefined : planet ? planet.altitude_deg : sky?.altitude_deg
  const wantProfile = profileForTarget(target)
  // advice to switch profile only follows something the owner chose: a default that matches the profile never nags
  const offerSwitch = picked == null || noTarget ? null : wantProfile ? (prof !== wantProfile ? wantProfile : null) : (isSun(prof) ? null : 'sun_ha')
  const below = alt != null && alt < -1
  const st = status.mount?.site_time
  const mountClockDiffers = st?.time_ok === false && st?.place_ok === false ? t('aimtab.clock_and_place') : st?.time_ok === false ? `clock (${st.time_diff_s != null ? spanWords(st.time_diff_s) : 'off'})` : st?.place_ok === false ? 'place' : ''
  const low = alt != null && alt >= -1 && alt < 15
  // the site is a once-only setting, so the fix is here: one tap saves where this phone is
  const useHere = () => saveMyLocation(run)
  const go = () => run(async () => { await api('POST', '/mount/goto', { target: planet ? planet.id : 'sun', confirm: true, allow_unsynced_clock: clockBad, allow_below_horizon: false }); setAsk(false) })
  if (status.goto) return <div className="hint-text" role="status">{t('aimtab.going_to')}{' '}{bodies.find((b) => b.id === status.goto?.target)?.name ?? t('aimtab.the_sun')}{' '}{t('aimtab.phase_stop_cancels', { phase: status.goto.phase })}</div>
  const label = (b: { name: string; altitude_deg: number }) => `${b.name} · ${b.altitude_deg < -1 ? t('aimtab.not_up_below_the_horizon') : t('aimtab.altitude_deg_up', { altitude_deg: b.altitude_deg.toFixed(0) })}`
  return (
    <div className="home">
      {!ask ? (
        <>
          {bodies.length > 0 && (
            <select className="goto-target" aria-label={t('aimtab.go_to_target')} value={noTarget ? '' : planet ? planet.id : 'sun'} onChange={(e) => setPicked(e.target.value)}>
              {noTarget && <option value="" disabled>{t('aimtab.choose_a_planet')}</option>}
              <option value="sun">{sky ? label({ name: 'Sun', altitude_deg: sky.altitude_deg }) : t('aimtab.sun')}</option>
              {bodies.map((b) => <option key={b.id} value={b.id}>{label(b)}</option>)}
            </select>
          )}
          <button type="button" className="wide primary" disabled={disabled || !status.site || below || noTarget} aria-describedby={!status.site ? 'why-goto-site' : noTarget ? 'why-goto-pick' : below ? 'why-goto-below' : undefined} title={below ? t('aimtab.planet_is_below_the_horizon', { planet: planet ? planet.name : t('aimtab.the_sun_2') }) : undefined} onClick={() => setAsk(true)}>{noTarget ? `${t('aimtab.go_to')} …` : planet ? `${t('aimtab.go_to')} ${planet.name}` : t('aimtab.go_to_sun')}</button>
          {noTarget && !!status.site && <div className="gate-why hint-text" id="why-goto-pick" role="note">{t('aimtab.choose_the_moon_or_a')}</div>}
          {!status.site && (
            <div className="needs" role="note" id="why-goto-site">
              {rich('aimtab.set_your_site_first_go_2')}<SiteChoices busy={busy} onUse={useHere} onType={openMore && (() => openMore('site'))} />
            </div>
          )}
        </>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={planet || noTarget ? t('aimtab.go_to_name', { name }) : t('aimtab.go_to_the_sun')}>
          <p>{t('aimtab.go_to_sends_the_pi_2', { name })}{' '}{t(planet ? (planet.id === 'moon' ? 'aimtab.rate_lunar' : 'aimtab.rate_sidereal') : 'aimtab.rate_solar')}{t('aimtab.tracking_make_sure_the_telescope')}{planet ? t('aimtab.the_position_is_good_to') : ''}</p>
          {!planet && <p className="warn" data-testid="solar-filter-warning">{t('aimtab.check_the_solar_filter')}</p>}
          {mountClockDiffers && <p className="warn">{t('aimtab.the_mount_s_mountclockdiffers_differs', { mountClockDiffers })}</p>}
          {low && <p className="warn">{t('aimtab.name_is_only_alt_up', { name, alt: alt!.toFixed(0) })}</p>}
          {clockBad && <p className="warn">{t('aimtab.the_pi_s_clock_is')}</p>}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>{t('aimtab.cancel')}</button>
            <button type="button" className="danger grow" disabled={busy} onClick={go}>{planet ? t('aimtab.go_to_name', { name: planet.name }) : t('aimtab.go_to_sun')}</button>
          </div>
        </div>
      )}
      {offerSwitch && (
        <div className="needs" role="note">
          {t('aimtab.you_are_on_the')}{' '}<b>{PROFILES.find((x) => x.id === prof)?.label}</b>{' '}{t('aimtab.profile_and_chose_name_switch', { name })}{' '}<b>{PROFILES.find((x) => x.id === offerSwitch)?.label}</b>{' '}{t('aimtab.so_the_words_and_the')}<div className="btnrow tight"><button type="button" className="grow" onClick={() => run(() => api('PUT', '/profile', { id: offerSwitch }))}>{t('aimtab.switch_to')}{' '}{PROFILES.find((x) => x.id === offerSwitch)?.label}</button></div>
        </div>
      )}
      {alt != null && !planet && sky && <div className={below ? t('aimtab.gate_why_hint_text') : 'hint-text'} id={below ? 'why-goto-below' : undefined}>{t('aimtab.sun_now_altitude_altitude_deg', { altitude_deg: sky.altitude_deg.toFixed(1), azimuth_deg: azDeg(sky.azimuth_deg) })}{sky.altitude_deg < 0 ? t('aimtab.below_the_horizon_go_to') : ''}</div>}
      {planet && <div className={below ? t('aimtab.gate_why_hint_text') : 'hint-text'} id={below ? 'why-goto-below' : undefined}>{t('aimtab.name_now_altitude_altitude_deg', { name: planet.name, altitude_deg: planet.altitude_deg.toFixed(1), azimuth_deg: azDeg(planet.azimuth_deg) })}{below ? t('aimtab.below_the_horizon_go_to') : ''}</div>}
      <ErrorLine error={err} />
    </div>
  )
}

/**
 * The Aim tab's Go to section: the one primary action of the tab. The work (the target list, the confirmation, the progress) is in the Go to card over the
 * picture, where the mount's movement is watched; this opens it, and while a Go to runs it is one line with its STOP.
 */
function GoToLauncher({ status, parked }: { status: Status; parked: boolean }) {
  const [open] = useCard('goto')
  const { err, run } = useAction()
  const g = status.goto
  const prof = profileOf(status)
  const bodies = status.sky_targets ?? []
  // the card starts where the profile points (the same rule as GoToSun): the Sun, the Moon for the Moon profile, none for the planets
  const id = prof === 'moon' ? 'moon' : prof === 'planet' ? '' : 'sun'
  const body = id === '' ? null : id === 'sun' ? null : bodies.find((b) => b.id === id)
  const name = id === '' ? t('aimtab.a_planet') : id === 'sun' ? t('aimtab.the_sun') : t('aimtab.the_name', { name: body?.name ?? t('aimtab.moon') })
  const alt = id === 'sun' ? status.sky_sun?.altitude_deg : body?.altitude_deg
  const below = alt != null && alt < -1
  // the Sun below the horizon greys the launch button, and the line under it is the reason (UI review F25; the server's refusal stays as the backstop). Another body below the horizon only says so: the card lists the other bodies too, and its own Go to button is the one that greys
  const sunBelow = id === 'sun' && below
  const reason = parked ? t('aimtab.the_mount_is_parked') : !status.site ? t('aimtab.needs_your_site_above') : null
  const runName = g ? (g.target === 'sun' ? t('aimtab.the_sun') : bodies.find((b) => b.id === g.target)?.name ?? g.target) : ''
  const left = g?.distance_deg != null ? ` · ${g.distance_deg < 1 ? `${(g.distance_deg * 60).toFixed(1)}′` : `${g.distance_deg.toFixed(1)}°`} left` : ''
  return (
    <div className="home goto-launch" data-tour="goto">
      {g ? (
        <div className="goto-running" role="status">
          <span className="gr-text">{t('aimtab.going_to_runname_left', { runName, left })}</span>
          <button type="button" className="danger" onClick={() => run(() => api('POST', '/mount/stop'))}>{t('aimtab.stop')}</button>
        </div>
      ) : (
        <button type="button" className="wide primary" data-testid="goto-launch-btn" aria-expanded={open} disabled={!!reason || sunBelow} aria-describedby={reason ? 'why-goto-launch' : sunBelow ? 'why-goto-below-launch' : undefined} onClick={() => openCard('goto')}>{id === 'sun' ? t('aimtab.go_to_the_sun_2') : t('aimtab.go_to_name_2', { name })}</button>
      )}
      {!g && reason && <div className="gate-why hint-text" id="why-goto-launch" role="note">{reason}</div>}
      {!g && !reason && alt != null && <div className={sunBelow ? 'gate-why hint-text' : 'hint-text'} id={sunBelow ? 'why-goto-below-launch' : undefined} role={sunBelow ? 'note' : undefined}>{name[0].toUpperCase() + name.slice(1)} {below ? t('aimtab.is_below_the_horizon') : t('aimtab.is_alt_up', { alt: alt.toFixed(0) })}</div>}
      <FrameReadout status={status} />
      <ErrorLine error={err} />
    </div>
  )
}

import { MeridianFlip, flipSummary } from './MeridianFlip'
import { FlipAim, useFlipShown } from './FlipTimeline'
import { SkyEntry } from '../sky/SkyEntry'
import { t, rich } from '../i18n'
import { formatTime } from '../timeofday'

const RATE_NAME = { get solar() { return t('aimtab.solar') }, get lunar() { return t('aimtab.lunar') }, get sidereal() { return t('aimtab.star') } } as const
const RATE_FOR = { get solar() { return t('aimtab.solar_sun') }, get lunar() { return t('aimtab.lunar_moon') }, get sidereal() { return t('aimtab.star_planets') } } as const

/** Step 2: connect the mount, switch on solar tracking, slew the region of interest into view. */
export function AimTab({ status, openMore, focus, onClockOpen }: { status: Status | null; /** kept so the shell can still pass it: the Next buttons are gone (decision 24) */ next?: () => void; openMore?: (focus: string) => void; focus?: { id: string; nonce: number } | null; onClockOpen?: (open: boolean) => void }) {
  const { err, run } = useAction()
  const m = status?.mount
  const sheet = useDatasheet('mount', status, m ? shortInfo(m.info) : null)
  const flipShown = useFlipShown(status)
  // the Focus tab's link (Focus after the flip) opens the Meridian flip row
  const [flipOpen, setFlipOpen] = useState(false)
  const [flipLinked, setFlipLinked] = useState(false)
  const [autoOpen, setAutoOpen] = useState(false)
  useEffect(() => { if (focus?.id === 'flip') { setFlipOpen(true); setFlipLinked(true) } }, [focus?.nonce]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!status) return <MountConnect />
  // no mount: the connect form first, then the controls that need one, greyed with their reason (ADR 0021)
  if (!m) return <MountConnect windows={onWindows(status)} />
  const parked = m.park === 'parked' || m.park === 'parking'
  const homeOff = parked || status.capture.state !== 'idle'
  if (flipShown) return <FlipAim status={status} open={flipOpen} onToggle={(o) => { setFlipOpen(o); if (!o) setFlipLinked(false) }} openAuto={flipLinked || autoOpen} onAutoToggle={setAutoOpen} /> // a flip that runs, ended badly or needs you: the six steps first
  return (
    <>
      {parked && <div className="warn" role="alert">{m.park === 'parking' ? t('aimtab.the_mount_is_parking_motion') : t('aimtab.parked_on_the_mount_motion')}</div>}
      {parked && <Unpark />}
      <MountHeader status={status} parked={parked} aim />
      <SiteNeeds status={status} openMore={openMore} />
      <GoToLauncher status={status} parked={parked} />
      <PointingOffset status={status} block />
      <Disclosure tour="flip" title={t('aimtab.meridian_flip')} summary={flipSummary(status)} open={flipOpen || undefined} onToggle={(o) => { setFlipOpen(o); if (!o) setFlipLinked(false) }}>
        <MeridianFlip status={status} openAuto={flipLinked || autoOpen} onAutoToggle={setAutoOpen} />
      </Disclosure>
      <SyncPanel status={status} disabled={parked || !!status.goto} />
      {!status.goto && <SkyEntry />}
      <WherePoints status={status} />
      <Framing status={status} />
      <h3 className="grp" data-tour="setup-group">{t('aimtab.setup')}</h3>
      <TrackingRateRow status={status} parked={parked} />
      <MountClock status={status} focus={focus} onOpen={onClockOpen} />
      <GotoSpeed status={status} />
      <Disclosure title={t('aimtab.home')} summary={t('aimtab.send_home_search_home')}>
        <SendHome status={status} disabled={homeOff} reason={parked ? t('aimtab.the_mount_is_parked') : status.capture.state !== 'idle' ? t('aimtab.not_while_recording') : null} />
      </Disclosure>
      <DeviceCard kind="mount" data={sheet} />
      <ErrorLine error={err} />
      <div className="btnrow end">
        <button type="button" className="quiet" onClick={() => run(() => api('POST', '/mount/disconnect'))}>{t('aimtab.disconnect_mount')}</button>
      </div>
    </>
  )
}
