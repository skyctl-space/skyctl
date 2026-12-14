import { useEffect, useState } from 'react'
import { api, Status, reportError } from '../api'
import { Disclosure, ErrorLine, Section, Switch, ToneIcon, useAction } from './ui'
import { useSetting } from '../settings'
import { openCard, useCard } from '../pictureCard'
import { DeviceCard } from './DeviceCard'
import { useDatasheet } from '../datasheet'
import { isSun, noun, profileForTarget, profileOf, PROFILES } from '../profile'
import { Term } from './Term'
import { locate, SiteChoices } from './SiteHelp'
import { SyncPanel } from './SyncPanel'
import { mountClockSummary, placeText, sendReason, spanWords, timeText } from '../mountclock'

type Port = { path: string; label: string; driver?: string; model?: string }

function MountConnect() {
  const [drivers, setDrivers] = useState<string[]>([])
  const [driver, setDriver] = useSetting('mount.driver', 'zwo')
  const [device, setDevice] = useSetting('mount.device', '')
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
  useEffect(() => { api<string[]>('GET', '/mount/drivers').then(setDrivers).catch((e) => reportError(e, 'Listing the mount drivers')) }, [])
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
    } catch (e) { reportError(e as Error, 'Looking for the mount') } finally { setProbing(false) }
  }
  useEffect(() => { void scan() }, []) // eslint-disable-line react-hooks/exhaustive-deps
  const ble = driver === 'zwo' && transport === 'ble'
  // a mount that was used before and is plugged in again: one button, the form behind "Change mount" (nothing is chosen for anyone: only what the app already remembers)
  const known = !ble && driver !== 'simulator' ? ports.find((p) => p.path === device && p.driver === driver && p.model) : undefined
  const connect = () => run(() => api('POST', '/mount/connect', ble ? { driver, transport: 'ble', device: bleAddr } : { driver, device: driver === 'simulator' ? null : device }))
  const connectLabel = busy && ble ? 'Connecting over Bluetooth...' : known ? `Connect ${known.model}${driver === 'zwo' ? ' (USB cable)' : ''}` : 'Connect mount'
  const connectBtn = (
    <button type="button" data-tour="connect" className="primary wide" disabled={busy || scanning || (ble && !bleAddr)} onClick={connect}>{connectLabel}</button>
  )
  const form = (
    <>
      <div className="field-pair">
        <div className="field">
          <label htmlFor="mount-driver">Mount</label>
          <select id="mount-driver" value={driver} onChange={(e) => setDriver(e.target.value)}>
            {(drivers.length ? drivers : ['zwo', 'simulator']).map((d) => <option key={d}>{d}</option>)}
          </select>
        </div>
        {driver === 'zwo' && (
          <div className="field">
            <label htmlFor="mount-transport">Connection</label>
            <select id="mount-transport" value={transport} onChange={(e) => setTransport(e.target.value as 'usb' | 'ble')}>
              <option value="usb">USB cable</option>
              <option value="ble">Bluetooth</option>
            </select>
          </div>
        )}
      </div>
      {ble && (
        <div className="field">
          <div className="btnrow tight">
            <button type="button" className="grow" disabled={busy || scanning} onClick={scanBle}>{scanning ? 'Scanning (about 6 s)...' : 'Scan for mounts'}</button>
          </div>
          {found && found.length > 0 && (
            <ul className="mount-found" role="radiogroup" aria-label="Mounts found">
              {found.map((d) => (
                <li key={d.address}>
                  <button type="button" role="radio" aria-checked={bleAddr === d.address} className="mount-pick" onClick={() => setBleAddr(d.address)}>
                    <MountMark />
                    <span className="mp-name">{d.name}</span>
                    <SignalBars rssi={d.rssi} />
                    <span className="mp-state">{bleAddr === d.address ? 'Selected' : 'Select'}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          {found && found.length === 0 && <div className="hint-text">No mount found.</div>}
          <div className="hint-text">Press the mount's pairing button, close the ZWO phone app (the mount talks to one device at a time) and keep the mount within a few metres.</div>
        </div>
      )}
      {driver !== 'simulator' && !ble && (
        <div className="field">
          <label id="mount-ports-label">USB mount</label>
          {ports.length > 0 && (
            <ul className="mount-found" role="radiogroup" aria-labelledby="mount-ports-label">
              {ports.map((p) => (
                <li key={p.path}>
                  <button type="button" role="radio" aria-checked={device === p.path} className="mount-pick" onClick={() => { setDevice(p.path); if (p.driver) setDriver(p.driver) }}>
                    <MountMark />
                    <span className="mp-name">{p.model ?? (probing ? 'looking…' : 'a serial device (no mount answered)')}<span className="mp-sub">{p.label.replace(/^usb-/, '').replace(/-if00.*$/, '')}</span></span>
                    <span className="mp-state">{device === p.path ? 'Selected' : 'Select'}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          <div className="btnrow tight">
            <button type="button" className="grow" disabled={probing} onClick={() => void scan()}>{probing ? 'Looking for the mount…' : 'Find my mount'}</button>
          </div>
        </div>
      )}
    </>
  )
  // under the button, so the button stays on the first screen of a phone
  const formRest = driver !== 'simulator' && !ble && (
    <>
      {ports.length === 0 && !probing && <div className="hint-text">No serial devices found: is the mount's USB cable plugged in and the mount powered?</div>}
      {ports.length > 0 && !probing && !ports.some((p) => p.driver) && <div className="hint-text">The mount did not answer on any port. Switch it on, check the cable, and pick the driver above: iOptron mounts need their USB-to-serial adapter plugged into the mount's RS-232 or USB socket.</div>}
      <Disclosure title="Type a device path" summary={device || 'none'}>
        <input id="mount-device" aria-label="Serial device path" value={device} onChange={(e) => setDevice(e.target.value)} />
      </Disclosure>
    </>
  )
  const notes = driver === 'skywatcher' ? "Sky-Watcher mounts (tried on one Wave 150i, where the pad stops at 400×): connect the mount's USB port to the Pi. Switch the mount on at its home (counterweight down, the telescope at the pole) or Sync once; send the site and time before a Go to."
    : driver === 'onstep' ? "OnStep mounts (the ML Astro SAL and other OnStep controllers): connect the controller's USB port to the Pi. It appears as a serial port; 9600 baud is tried first, then 115200. Written from the OnStep command reference and not yet tried on a real mount."
    : driver === 'ioptron' ? "iOptron mounts (CEM70 series and relatives, HAE69): connect the mount's USB port to the Pi. It appears as a serial port; the 115200 baud setting is applied for you. A mount with no clock battery starts from a default time at every power-up: RustFlare sends its site and time after connecting (see Mount time and place below). Checked on a HAE69C; Go to and guiding are not yet checked."
    : null
  return (
    <Section title="Connect the mount" error={err}>
      {known ? (
        <>
          {connectBtn}
          <Disclosure title="Change mount" summary={driver === 'zwo' ? 'ZWO · USB cable' : driver}>{form}{formRest}</Disclosure>
        </>
      ) : (
        <>
          {form}
          {/* the button that decides it sits right under the fields, above the long driver notes */}
          {connectBtn}
          {formRest}
        </>
      )}
      {notes && <Disclosure title="About this driver" summary={driver}><p className="hint-text">{notes}</p></Disclosure>}
    </Section>
  )
}

/** How far the Sun is from the frame centre and which way to push (the original Centering panel, reduced to what you read at the eyepiece). */
function Framing({ status }: { status: Status }) {
  const cam = status.camera
  const sun = status.sun
  if (!cam || !sun?.partial || sun.radius <= Math.min(cam.width, cam.height) / 2) return null
  return (
    <Disclosure title="Framing a region of interest">
      <p className="hint-text">
        Only part of the disc is in view and its centre is {sun.pos.x < 0 || sun.pos.x > cam.width || sun.pos.y < 0 || sun.pos.y > cam.height ? 'outside' : 'near the edge of'} the frame. Slew the region you want into view, then go to Track and press <b>Hold position</b> (limb tracking keeps it there). "Centre and hold" moves the disc <i>centre</i> to the middle of the frame, which is only useful if you want that.
      </p>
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
      {slewing ? 'Slewing.' : !sun ? `No ${word} in the picture yet.` : `${Word}: ${px.toFixed(0)} px from the middle of the picture.`}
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
    <span className="mp-bars" role="img" aria-label={rssi == null ? 'signal unknown' : `signal ${rssi} dBm, ${n} of 4`}>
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
function MountHeader({ status, parked }: { status: Status; parked: boolean }) {
  const { err, run } = useAction()
  const m = status.mount!
  const wantRate = PROFILES.find((x) => x.id === profileOf(status))?.rate ?? null
  const rate = m.rate ?? 'solar'
  const tags: { t: string; tone?: 'ok' | 'warn' | 'info' }[] = [
    ...(m.link ? [{ t: m.link === 'ble' ? 'Bluetooth' : 'USB', tone: m.link_up === false ? ('warn' as const) : undefined }] : []),
    ...(m.link_up === false ? [{ t: 'Link lost', tone: 'warn' as const }] : []),
    ...(m.slewing ? [{ t: 'Slewing', tone: 'info' as const }] : []),
    ...(m.at_home ? [{ t: 'At home' }] : []),
    ...(m.park === 'parked' ? [{ t: 'Parked', tone: 'warn' as const }] : m.park === 'parking' ? [{ t: 'Parking', tone: 'warn' as const }] : []),
    ...(m.alt_az ? [{ t: 'Alt-az' }] : []),
  ]
  return (
    <Section error={err}>
      <div className="mount-head" data-tour="mount-head">
        <div className="mh-name"><b>{shortInfo(m.info)}</b></div>
        <ul className="mh-state" aria-label="Mount state">
          {tags.map((x) => <li key={x.t}>{x.tone && x.tone !== 'info' && <ToneIcon tone={x.tone} size={12} />}{x.t}</li>)}
        </ul>
      </div>
      <Switch label={`${RATE_NAME[rate]} tracking`} checked={m.tracking} disabled={parked} onChange={(on) => run(() => api('POST', '/mount/tracking', { enabled: on }))} />
      <div className="seg" role="group" aria-label="Tracking rate">
        {(['solar', 'lunar', 'sidereal'] as const).map((r) => (
          <button key={r} type="button" className={rate === r ? 'on' : ''} aria-pressed={rate === r} disabled={parked} onClick={() => run(() => api('POST', '/mount/tracking', { rate: r }))}>{RATE_NAME[r]}</button>
        ))}
      </div>
      {m.rate_record_unix != null && <p className="hint-text" role="note">The {RATE_NAME[rate].toLowerCase()} rate shown is RustFlare's own record from {new Date(m.rate_record_unix * 1000).toLocaleString([], { dateStyle: 'medium', timeStyle: 'short' })}: this mount cannot report its rate, and a hand controller may have changed it since. Choose a rate to be sure.</p>}
      {wantRate && wantRate !== rate && !parked && (
        <div className="needs" role="note">
          Tracking is {RATE_NAME[rate]}. Switch to {RATE_FOR[wantRate]}?
          <div className="btnrow tight"><button type="button" className="grow" onClick={() => run(() => api('POST', '/mount/tracking', { enabled: true, rate: wantRate }))}>{m.tracking ? `Switch to ${RATE_NAME[wantRate]}` : `Switch to ${RATE_NAME[wantRate]} and track`}</button></div>
        </div>
      )}
    </Section>
  )
}

/** The site is asked for once, here, while there is none: Go to, Sync, the clock and the flip all need it and only point at this. */
function SiteNeeds({ status, openMore }: { status: Status; openMore?: (focus: string) => void }) {
  const { err, busy, run } = useAction()
  if (status.site) return null
  return (
    <div className="needs" role="note" id="why-site">
      <b>Set your site first.</b> Go to, Sync and the meridian flip need it.
      <SiteChoices busy={busy} onUse={() => saveMyLocation(run)} onType={openMore && (() => openMore('site'))} />
      <ErrorLine error={err} />
    </div>
  )
}

/** Send the mount to its home position, after an explicit confirmation. There is deliberately no park or unpark here. */
function SendHome({ status, disabled, reason }: { status: Status; disabled: boolean; reason: string | null }) {
  const [ask, setAsk] = useState(false)
  const { err, busy, run } = useAction()
  if (!status.mount) return null
  return (
    <div className="home">
      {!ask ? (
        <button type="button" className="wide" disabled={disabled} aria-describedby={disabled && reason ? 'why-home' : undefined} onClick={() => setAsk(true)}>Send home</button>
      ) : (
        <div className="confirm" role="alertdialog" aria-label="Send the mount home">
          <p>The mount will slew to its home position. Make sure the telescope and cables are clear.</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>Cancel</button>
            <button type="button" className="danger grow" disabled={busy || disabled} onClick={() => run(async () => { await api('POST', '/mount/home', { confirm: true }); setAsk(false) })}>Send home</button>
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
        <button type="button" className="wide" disabled={disabled} onClick={() => setAsk(true)}>Search home…</button>
      ) : (
        <div className="confirm" role="alertdialog" aria-label="Search for the home position">
          <p>The mount will move both axes until its home sensors find the mechanical zero position, and <b>make that its new zero</b>. Send home only goes to the zero it already has. Use this when the zero is wrong; make sure the telescope and cables are clear, with someone at the mount.</p>
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>Cancel</button>
            <button type="button" className="danger grow" disabled={busy || disabled} onClick={() => run(async () => { await api('POST', '/mount/search-home', { confirm: true }); setAsk(false) })}>Search home</button>
          </div>
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}

/** One tap saves where this phone is as the site (the browser only shares its location over HTTPS; the failure is said in the block that asked). */
function saveMyLocation(run: (f: () => Promise<unknown>) => unknown) {
  void run(async () => { const p = await locate(); await api('PUT', '/site', p) })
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
    <Disclosure tour="clock" title="Mount time and place" open={open} onToggle={setOpen} summary={<span className="mc-sum">{mountClockSummary(status)}</span>}>
      <div className="mountclock">
        {!st ? (
          <p className="hint-text">This mount cannot report its site and time, so RustFlare cannot compare them with the Pi's.{m.can_set_site_time && ' It keeps the ones the Pi sends: after connecting (the switch below), at each Go to, or with the button.'}</p>
        ) : (
          <>
            <table className="clocktable">
              <thead><tr><td /><th scope="col">Mount</th><th scope="col">Pi</th></tr></thead>
              <tbody>
                {row('Time', timeText(st.mount, zone), timeText(st.pi, zone))}
                {row('Place', placeText(st.mount), placeText(st.pi))}
              </tbody>
            </table>
            <p className="hint-text" role="status">{st.why}</p>
          </>
        )}
        <p className="hint-text">The Pi's clock: {ntp === true ? 'synchronised to a time server' : ntp === false ? 'NOT synchronised to a time server: fix the Pi first, or what it sends the mount is wrong too' : 'synchronisation unknown'}. Go to sends the Pi's site and time to the mount first, so this matters most if you also steer from the mount's own handset.</p>
        <button type="button" className="wide" disabled={busy || !!reason} aria-describedby={reason ? 'why-sendtime' : undefined} onClick={() => run(() => api('POST', '/mount/sync-site-time'))}>{busy ? 'Sending…' : 'Send site and time to the mount'}</button>
        {reason && <div className="gate-why hint-text" id="why-sendtime">{reason}</div>}
        <Switch label="Send them by themselves when connecting" checked={!!status.mount?.auto_sync_site_time} onChange={(on) => run(() => api('PUT', '/mount/auto-site-time', { enabled: on }))}
          hint="For mounts without a clock battery. After connecting, the Pi sends its site and time if they differ (or always, to a mount that cannot report its own), when its own clock is synchronised, a site is saved and the mount is not moving. It moves nothing." />
        <ErrorLine error={err} />
      </div>
    </Disclosure>
  )
}

/** The mount's pointing offset (ADR 0047): what Go to and the flip add to their target so the object lands in the picture. One row; the details open under it. */
export function PointingOffset({ status }: { status: Status }) {
  const { err, busy, run } = useAction()
  const [said, setSaid] = useState<string | null>(null)
  const o = status.mount?.pointing_offset
  const age = (s: number) => (s < 90 ? 'a moment' : s < 5400 ? `${Math.round(s / 60)} min` : s < 172800 ? `${Math.round(s / 3600)} h` : `${Math.round(s / 86400)} days`)
  const deg = (v: number) => `${v >= 0 ? '+' : '−'}${Math.abs(v).toFixed(2)}°`
  const nums = o ? `${deg(o.dra_deg)}, ${deg(o.ddec_deg)}` : ''
  // the age is the part that gives way on a very narrow phone (it is in the open row too), so the summary stays one line
  const summary = !o ? 'not learned yet' : <>{o.old ? 'old · ' : ''}{nums}<span className="sum-age"> · {age(o.age_s)} ago</span></>
  return (
    <Disclosure tour="pointing" title="Pointing offset" summary={summary}>
      <div className="pointing-note">
        <p className="hint-text">Go to and the flip add the <Term id="pointing-offset">pointing offset</Term> so the object lands in the picture.</p>
        {o && (
          <p className="hint-text" role="note">
            {deg(o.dra_deg)} across, {deg(o.ddec_deg)} up: {o.derived ? 'worked out from the other side of the pier' : `learned ${age(o.age_s)} ago on the ${o.side} side`}.
            {o.old && <> <ToneIcon tone="warn" size={12} /> It is old: frame the object and tap Remember where it is now.</>}
          </p>
        )}
        <div className="btnrow tight">
          <button type="button" className="grow" disabled={busy} onClick={() => { setSaid(null); run(async () => { const r = await api<{ message?: string }>('POST', '/mount/pointing-offset', { learn: true }); setSaid(r.message ?? null) }) }}>Remember where it is now</button>
          <button type="button" className="grow" disabled={busy || !o} onClick={() => run(() => api('POST', '/mount/pointing-offset', { clear: true }))}>Forget it</button>
        </div>
        {said && <div className="hint-text" role="status">{said}</div>}
        <div className="hint-text">Frame the object as you like first. On a ZWO mount with a guiding calibration for this side of the pier the app corrects for the distance from the centre; on other mounts centre it first. It is also learned by itself once the object has been centred for a few seconds.</div>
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
  const name = noTarget ? 'a target' : planet?.name ?? 'the Sun'
  const alt = noTarget ? undefined : planet ? planet.altitude_deg : sky?.altitude_deg
  const wantProfile = profileForTarget(target)
  // advice to switch profile only follows something the owner chose: a default that matches the profile never nags
  const offerSwitch = picked == null || noTarget ? null : wantProfile ? (prof !== wantProfile ? wantProfile : null) : (isSun(prof) ? null : 'sun_ha')
  const below = alt != null && alt < -1
  const st = status.mount?.site_time
  const mountClockDiffers = st?.time_ok === false && st?.place_ok === false ? 'clock and place' : st?.time_ok === false ? `clock (${st.time_diff_s != null ? spanWords(st.time_diff_s) : 'off'})` : st?.place_ok === false ? 'place' : ''
  const low = alt != null && alt >= -1 && alt < 15
  // the site is a once-only setting, so the fix is here: one tap saves where this phone is
  const useHere = () => saveMyLocation(run)
  const go = () => run(async () => { await api('POST', '/mount/goto', { target: planet ? planet.id : 'sun', confirm: true, allow_unsynced_clock: clockBad, allow_below_horizon: false }); setAsk(false) })
  if (status.goto) return <div className="hint-text" role="status">Going to {bodies.find((b) => b.id === status.goto?.target)?.name ?? 'the Sun'} ({status.goto.phase}). STOP cancels.</div>
  const label = (b: { name: string; altitude_deg: number }) => `${b.name} · ${b.altitude_deg < -1 ? 'not up (below the horizon)' : `${b.altitude_deg.toFixed(0)}° up`}`
  return (
    <div className="home">
      {!ask ? (
        <>
          {bodies.length > 0 && (
            <select className="goto-target" aria-label="Go to target" value={noTarget ? '' : planet ? planet.id : 'sun'} onChange={(e) => setPicked(e.target.value)}>
              {noTarget && <option value="" disabled>Choose a planet…</option>}
              <option value="sun">{sky ? label({ name: 'Sun', altitude_deg: sky.altitude_deg }) : 'Sun'}</option>
              {bodies.map((b) => <option key={b.id} value={b.id}>{label(b)}</option>)}
            </select>
          )}
          <button type="button" className="wide primary" disabled={disabled || !status.site || below || noTarget} aria-describedby={!status.site ? 'why-goto-site' : noTarget ? 'why-goto-pick' : below ? 'why-goto-below' : undefined} title={below ? `${planet ? planet.name : 'The Sun'} is below the horizon` : undefined} onClick={() => setAsk(true)}>Go to {noTarget ? '…' : planet ? planet.name : 'Sun'}</button>
          {noTarget && !!status.site && <div className="gate-why hint-text" id="why-goto-pick" role="note">Choose the Moon or a planet in the list: you are on the Planets profile, so the Sun is not assumed.</div>}
          {!status.site && (
            <div className="needs" role="note" id="why-goto-site">
              <b>Set your site first.</b> Go to works out where the Sun is from your position and the clock.
              <SiteChoices busy={busy} onUse={useHere} onType={openMore && (() => openMore('site'))} />
            </div>
          )}
        </>
      ) : (
        <div className="confirm" role="alertdialog" aria-label={`Go to ${name}`}>
          <p>Go to sends the Pi's site and time to the mount first, slews to where {name} is now, then starts {planet ? (planet.id === 'moon' ? 'lunar' : 'sidereal') : 'solar'} tracking. Make sure the telescope and cables are clear.{planet ? ' The position is good to a few arcminutes: centre it by hand.' : ''}</p>
          {mountClockDiffers && <p className="warn">The mount's {mountClockDiffers} differs from the Pi's; the Pi's values are sent first.</p>}
          {low && <p className="warn">{name} is only {alt!.toFixed(0)}° up: expect trees, buildings and poor seeing.</p>}
          {clockBad && <p className="warn">The Pi's clock is not synchronised, so the position may be off.</p>}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsk(false)}>Cancel</button>
            <button type="button" className="danger grow" disabled={busy} onClick={go}>{`Go to ${planet ? planet.name : 'Sun'}`}</button>
          </div>
        </div>
      )}
      {offerSwitch && (
        <div className="needs" role="note">
          You are on the <b>{PROFILES.find((x) => x.id === prof)?.label}</b> profile and chose {name}. Switch to <b>{PROFILES.find((x) => x.id === offerSwitch)?.label}</b> so the words and the tools match?
          <div className="btnrow tight"><button type="button" className="grow" onClick={() => run(() => api('PUT', '/profile', { id: offerSwitch }))}>Switch to {PROFILES.find((x) => x.id === offerSwitch)?.label}</button></div>
        </div>
      )}
      {alt != null && !planet && sky && <div className={below ? 'gate-why hint-text' : 'hint-text'} id={below ? 'why-goto-below' : undefined}>Sun now: altitude {sky.altitude_deg.toFixed(1)}°, azimuth {sky.azimuth_deg.toFixed(0)}°{sky.altitude_deg < 0 ? ' (below the horizon: Go to is off until it rises)' : ''}</div>}
      {planet && <div className={below ? 'gate-why hint-text' : 'hint-text'} id={below ? 'why-goto-below' : undefined}>{planet.name} now: altitude {planet.altitude_deg.toFixed(1)}°, azimuth {planet.azimuth_deg.toFixed(0)}°{below ? ' (below the horizon: Go to is off until it rises)' : ''}</div>}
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
  const name = id === '' ? 'a planet' : id === 'sun' ? 'the Sun' : `the ${body?.name ?? 'Moon'}`
  const alt = id === 'sun' ? status.sky_sun?.altitude_deg : body?.altitude_deg
  const below = alt != null && alt < -1
  // below the horizon only says so: the card lists the other bodies too (the Moon can be up when the Sun is not), and its own Go to button is the one that greys
  const reason = parked ? 'The mount is parked.' : !status.site ? 'Needs your site (above).' : null
  const runName = g ? (g.target === 'sun' ? 'the Sun' : bodies.find((b) => b.id === g.target)?.name ?? g.target) : ''
  const left = g?.distance_deg != null ? ` · ${g.distance_deg < 1 ? `${(g.distance_deg * 60).toFixed(1)}′` : `${g.distance_deg.toFixed(1)}°`} left` : ''
  return (
    <div className="home goto-launch" data-tour="goto">
      {g ? (
        <div className="goto-running" role="status">
          <span className="gr-text">Going to {runName}{left}</span>
          <button type="button" className="danger" onClick={() => run(() => api('POST', '/mount/stop'))}>STOP</button>
        </div>
      ) : (
        <button type="button" className="wide primary" data-testid="goto-launch-btn" aria-expanded={open} disabled={!!reason} aria-describedby={reason ? 'why-goto-launch' : undefined} onClick={() => openCard('goto')}>Go to {name}…</button>
      )}
      {!g && reason && <div className="gate-why hint-text" id="why-goto-launch" role="note">{reason}</div>}
      {!g && !reason && alt != null && <div className="hint-text">{name[0].toUpperCase() + name.slice(1)} {below ? 'is below the horizon.' : `is ${alt.toFixed(0)}° up.`}</div>}
      <FrameReadout status={status} />
      <ErrorLine error={err} />
    </div>
  )
}

import { MeridianFlip, flipSummary } from './MeridianFlip'

const RATE_NAME = { solar: 'Solar', lunar: 'Lunar', sidereal: 'Star' } as const
const RATE_FOR = { solar: 'Solar (Sun)', lunar: 'Lunar (Moon)', sidereal: 'Star (planets)' } as const

/** Step 2: connect the mount, switch on solar tracking, slew the region of interest into view. */
export function AimTab({ status, next, openMore, focus, onClockOpen }: { status: Status | null; next: () => void; openMore?: (focus: string) => void; focus?: { id: string; nonce: number } | null; onClockOpen?: (open: boolean) => void }) {
  const { err, run } = useAction()
  const m = status?.mount
  const sheet = useDatasheet('mount', status, m ? shortInfo(m.info) : null)
  if (!status || !m) return <MountConnect />
  const parked = m.park === 'parked' || m.park === 'parking'
  const homeOff = parked || status.capture.state !== 'idle'
  return (
    <>
      {parked && <div className="warn" role="alert">{m.park === 'parking' ? 'The mount is parking: motion is disabled.' : 'Parked on the mount: motion is disabled.'}</div>}
      <MountHeader status={status} parked={parked} />
      <SiteNeeds status={status} openMore={openMore} />
      <GoToLauncher status={status} parked={parked} />
      <PointingOffset status={status} />
      <SyncPanel status={status} disabled={parked || !!status.goto} />
      <MountClock status={status} focus={focus} onOpen={onClockOpen} />
      <Disclosure tour="flip" title="Meridian flip" summary={flipSummary(status)}>
        <MeridianFlip status={status} />
      </Disclosure>
      {m && <Disclosure title="Home" summary="Send home, Search home">
        <SendHome status={status} disabled={homeOff} reason={parked ? 'The mount is parked.' : status.capture.state !== 'idle' ? 'Not while recording.' : null} />
      </Disclosure>}
      <Framing status={status} />
      <DeviceCard kind="mount" data={sheet} />
      <ErrorLine error={err} />
      <div className="btnrow end">
        <button type="button" className="quiet" onClick={() => run(() => api('POST', '/mount/disconnect'))}>Disconnect mount</button>
        <button type="button" className="primary" onClick={next}>Next: Track →</button>
      </div>
    </>
  )
}
