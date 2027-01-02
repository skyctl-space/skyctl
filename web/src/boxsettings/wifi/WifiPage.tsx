import { BetaBadge } from '../../fleet/Beta'
import { useCallback, useEffect, useRef, useState } from 'react'
import { QrBlock } from '../remote/RemotePage'
import { Disclosure, Field, Segmented, Switch } from '../../components/ui'
import { Term } from '../../components/Term'
import { t, tr } from '../../i18n'
import type { Ctx } from '../registry'
import { countryOptions } from './countries'
import { getWifi, oneRowPerNetwork, wifiPost, type FindMe, type ScanNet, type ScanRow, type StartRule, type WifiInfo, type WifiMode, type WifiPlan, type WifiResult } from './api'
import { rememberWifi } from './section'
import { NetworkStatus } from './NetworkStatus'
import { onDesktop, onMac } from '../../platform'
import { useComputer } from '../computer/api'

/** The page's draft: everything the person can change before Apply. A password field is empty until it is typed in (write-only: the box never sends one back). */
interface Draft {
  mode: WifiMode
  lock24: boolean
  netSsid: string
  netPass: string
  fixed: boolean
  addr: string
  gw: string
  dns: string
  makeHotspot: boolean
  hsSsid: string
  hsPass: string
  rule: StartRule
  confirm: number
  rescue: boolean
}

const clock = (s: number): { minutes: number; seconds: string } => ({ minutes: Math.floor(s / 60), seconds: String(s % 60).padStart(2, '0') })

/** The name a new hotspot starts with: the box's own name, so two boxes in one field do not share one. */
const defaultHotspotName = (boxName: string | undefined): string => `SkyCtl-${(boxName || 'box').replace(/[^A-Za-z0-9-]/g, '').slice(0, 20) || 'box'}`.slice(0, 32)

function draftFrom(info: WifiInfo, boxName: string | undefined): Draft {
  const cfg = info.config
  return {
    mode: cfg?.mode ?? 'client',
    lock24: cfg?.lock_24 ?? false,
    netSsid: cfg?.client?.ssid ?? '',
    netPass: '',
    fixed: false,
    addr: '', gw: '', dns: '',
    makeHotspot: false,
    hsSsid: cfg?.hotspot?.ssid ?? defaultHotspotName(boxName),
    hsPass: '',
    rule: cfg?.hotspot?.start_rule ?? 'manual',
    confirm: cfg?.confirm_minutes ?? 5,
    rescue: cfg?.rescue ?? true,
  }
}

/** Does this draft change anything the box has? (Apply shows only then.) */
function isDirty(d: Draft, info: WifiInfo): boolean {
  const cfg = info.config
  const base = draftFrom(info, undefined)
  const hasHotspot = !!cfg?.hotspot
  return d.mode !== base.mode || d.lock24 !== base.lock24 || d.netSsid !== base.netSsid || d.netPass !== '' || d.fixed
    || d.confirm !== base.confirm || d.rescue !== base.rescue
    || (hasHotspot && (d.hsSsid !== base.hsSsid || d.rule !== base.rule || d.hsPass !== ''))
    || (!hasHotspot && (d.makeHotspot || ((d.mode === 'hotspot' || d.mode === 'both') && !!d.hsSsid)))
}

/** The plan the box is asked about: only what the person set; a password only when typed. */
function planFrom(d: Draft, info: WifiInfo): WifiPlan {
  const plan: WifiPlan = { mode: d.mode, lock_24: d.lock24, confirm_minutes: d.confirm, rescue: d.rescue }
  if ((d.mode === 'client' || d.mode === 'both') && d.netSsid.trim()) {
    plan.network = { ssid: d.netSsid.trim(), autoconnect: true }
    if (d.netPass) plan.network.password = d.netPass
    if (d.fixed) plan.network.address = { address: d.addr.trim(), gateway: d.gw.trim(), dns: d.dns.split(/[\s,]+/).filter(Boolean) }
  }
  const wantHotspot = !!info.config?.hotspot || d.makeHotspot || d.mode === 'hotspot' || d.mode === 'both'
  if (wantHotspot && d.hsSsid.trim()) {
    plan.hotspot = { ssid: d.hsSsid.trim(), start_rule: d.rule }
    if (d.hsPass) plan.hotspot.password = d.hsPass
  }
  return plan
}

/** Why the radio cannot do both at once, in words (the box says one of a few words; anything else reads as "not offered here"). */
function dualWhy(info: WifiInfo): string | null {
  const d = info.dual
  if (d?.available) return null
  switch (d?.why_not) {
    case 'not_a_pi': return t('wifi.dual_not_a_pi')
    case 'no_ap_mode': return t('wifi.dual_no_ap_mode')
    case 'combination_not_offered': return t('wifi.dual_no_combination')
    case 'iw_missing': return t('wifi.dual_iw_missing')
    default: return t('wifi.dual_not_offered')
  }
}

/**
 * Settings > Wi-Fi (ADR 0081, the design in docs/project/wifi-hotspot-and-client.md): the network the box joins, the hotspot it serves, the country, and the
 * confirm window that takes the box back to the last Wi-Fi settings that worked unless someone presses Keep. The page reads `GET /api/wifi` every few
 * seconds and the trial's countdown from the status (every second). Every change is a draft until Apply; Apply first asks the box what it will do
 * (`plan`) and says where to find the box afterwards. Every control that cannot be used greys WITH its reason (ADR 0021).
 */
export function WifiPage({ c }: { c: Ctx }) {
  const admin = c.role === 'admin'
  const [info, setInfo] = useState<WifiInfo | null>(null)
  const [denied, setDenied] = useState(false)
  const [draft, setDraft] = useState<Draft | null>(null)
  const [err, setErr] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  // the box said the planned network is not up: the page then offers Keep anyway, for this change only
  const [notUp, setNotUp] = useState<string | null>(null)
  const [scan, setScan] = useState<ScanRow[] | null>(null)
  // the person asked to join another box's hotspot (ADR 0093): the list shows those, and the page says what comes after Apply
  const [joining, setJoining] = useState(false)
  const [review, setReview] = useState<{ find: FindMe[]; minutes: number } | null>(null)
  const [secret, setSecret] = useState<{ ssid: string; password: string; qr?: string; fresh?: boolean } | null>(null)
  const [country, setCountry] = useState('')
  const alive = useRef(true)
  // a box with a choice of Wi-Fi antenna says so when a scan finds nothing: with nothing screwed on the external socket that is the usual reason
  const antenna = useComputer(60000).facts?.antenna
  const hasAntennaChoice = !!antenna && antenna.options.length > 1
  const draftRef = useRef<Draft | null>(null)
  draftRef.current = draft
  const boxName = c.status?.box?.name
  const narrow = typeof window !== 'undefined' && window.matchMedia('(max-width: 699px)').matches
  const [openNet, setOpenNet] = useState(!narrow)
  const [openHot, setOpenHot] = useState(!narrow)
  useEffect(() => { alive.current = true; return () => { alive.current = false } }, [])

  const load = useCallback(async (resetDraft = false) => {
    try {
      const r = await getWifi()
      if (!alive.current) return
      if (r.status === 401 || r.status === 403) { setDenied(true); return }
      if (!r.info) return
      setDenied(false)
      setInfo(r.info)
      rememberWifi(r.info)
      if (r.info.available && (resetDraft || !draftRef.current)) setDraft(draftFrom(r.info, boxName))
    } catch { /* the box did not answer: the next look tries again */ }
  }, [boxName])
  useEffect(() => {
    if (!admin) return
    void load()
    const id = window.setInterval(() => { void load() }, 5000)
    return () => window.clearInterval(id)
  }, [load, admin])

  /** One action: its error says why, its success reads the box again. */
  const act = async (name: string, f: () => Promise<WifiResult>, after?: (r: WifiResult) => void, resetDraft = false) => {
    setBusy(name); setErr(null)
    if (name !== 'keep') setNotUp(null)
    const r = await f()
    if (!alive.current) return
    setBusy(null)
    if (name === 'keep' && !r.ok && r.status === 409 && r.data.key === 'error.wifi.not_up') setNotUp(trial?.id ?? '')
    else if (name === 'keep') setNotUp(null)
    if (!r.ok) setErr(r.status === 0 ? t('wifi.no_answer') : r.message ?? t('wifi.no_answer'))
    else after?.(r)
    await load(resetDraft && r.ok)
  }

  if (!admin || denied) {
    return (
      <div data-testid="wifi-page" data-state="admin-only">
        <p className="hint-text">{t('wifi.intro')}</p>
        <p className="hint-text gate-why" role="note" data-testid="wifi-admin-only">{t('wifi.admin_only')}</p>
      </div>
    )
  }
  if (!info) return <div data-testid="wifi-page" data-state="loading"><p className="hint-text" role="status">{t('wifi.loading')}</p></div>
  if (!info.available || !draft) {
    return (
      <div data-testid="wifi-page" data-state="unavailable">
        <p className="hint-text">{t('wifi.intro')}</p>
        <p className="hint-text gate-why" role="note" data-testid="wifi-unavailable">{t('wifi.not_available_here')}{info.reason ? ` ${tr(info.reason.key, null, info.reason.text)}` : ''}</p>
        {/* Windows manages the network itself, and what it is now is still worth seeing */}
        {onDesktop(c.status) && <NetworkStatus mac={onMac(c.status)} />}
      </div>
    )
  }

  const trial = c.status?.wifi?.trial ?? info.trial ?? null
  const hot = c.status?.wifi?.hotspot ?? info.hotspot ?? null
  // the hotspot that is off only until the network's channel allows it (dual mode)
  const waiting = hot ? null : c.status?.wifi?.hotspot_waiting ?? info.hotspot_waiting ?? null
  const hasHotspot = !!info.config?.hotspot
  const recording = c.recording || !!info.recording
  // why every change is greyed, in the order the person can fix them (a recording ends, a trial is kept)
  const changeWhy = trial ? t('wifi.why_trial') : recording ? t('wifi.why_recording') : null
  const countryWhy = info.country ? null : t('wifi.why_country')
  const dual = dualWhy(info)
  const noRadio = !info.radio
  const dirty = isDirty(draft, info)
  const set = (p: Partial<Draft>) => { setDraft({ ...draft, ...p }); setReview(null) }
  // the hotspot's own on and off: Turn off and Extend work during a recording, the rest does not (a hotspot taking the radio would cut the network)
  const hotspotOnWhy = changeWhy ?? (!hasHotspot ? t('wifi.why_no_hotspot') : countryWhy)
  const hotspotKeepWhy = trial ? t('wifi.why_trial') : null
  const tag = (id: string) => (changeWhy ? id : undefined)

  const doScan = () => act('scan', () => wifiPost('scan'), (r) => setScan(oneRowPerNetwork(Array.isArray(r.data.networks) ? (r.data.networks as ScanNet[]) : [])))
  const doPlan = () => act('plan', () => wifiPost('plan', { plan: planFrom(draft, info) }), (r) => {
    setReview({ find: Array.isArray(r.data.find_me) ? (r.data.find_me as FindMe[]) : [], minutes: typeof r.data.confirm_minutes === 'number' ? r.data.confirm_minutes : draft.confirm })
  })
  const doApply = () => act('apply', () => wifiPost('apply', { plan: planFrom(draft, info) }), () => {
    setReview(null); setScan(null)
    // a hotspot made now has a password the box generated: ask for it once, to show it (never kept by the page after Hide)
    if (!hasHotspot && planFrom(draft, info).hotspot && !draft.hsPass) void showPassword(true)
  }, true)
  const showPassword = (fresh = false) => act('reveal', () => wifiPost('reveal'), (r) => setSecret({ ssid: String(r.data.ssid ?? ''), password: String(r.data.password ?? ''), qr: typeof r.data.qr === 'string' ? r.data.qr : undefined, fresh }))
  const newPassword = () => act('password', () => wifiPost('password', {}), (r) => {
    const p = typeof r.data.password === 'string' ? r.data.password : ''
    if (p) setSecret({ ssid: info.config?.hotspot?.ssid ?? '', password: p, qr: `WIFI:T:WPA;S:${info.config?.hotspot?.ssid ?? ''};P:${p};;`, fresh: true })
  })

  const joinFailed = info.client_join && info.config?.client?.ssid ? info.client_join.reason : null
  const wentBack = (info.last?.kind === 'reverted' && info.last.by !== 'person') ? info.last.by : null
  const hotMin = hot?.seconds_left != null ? clock(hot.seconds_left) : null
  const modeOptions: { id: WifiMode; label: string; off: string | null }[] = [
    { id: 'client', label: t('wifi.mode_client'), off: null },
    { id: 'hotspot', label: t('wifi.mode_hotspot'), off: countryWhy },
    { id: 'both', label: t('wifi.mode_both'), off: dual ?? countryWhy },
    { id: 'off', label: t('wifi.mode_off'), off: null },
  ]
  const needsPass = !!scan?.find((n) => n.ssid === draft.netSsid && n.security !== '')
  const otherBox = (ssid: string) => ssid.startsWith('SkyCtl-') && ssid !== info.config?.hotspot?.ssid
  const shown = joining ? scan?.filter((n) => otherBox(n.ssid)) : scan
  const joinBox = () => {
    setJoining(true); setOpenNet(true)
    set({ mode: 'client', netSsid: otherBox(draft.netSsid) ? draft.netSsid : '', netPass: '', fixed: false })
    // no scan while this box serves its own hotspot: the name is typed
    if (!hot) void doScan()
  }

  return (
    <div data-testid="wifi-page" data-state={trial ? 'trial' : 'ready'}>
      {trial && (
        <div className="needs" role="alert" data-testid="wifi-trial">
          <p><b>{t('wifi.keep_question', clock(trial.seconds_left))}</b> {t('wifi.keep_hint')}</p>
          {notUp === trial.id && <p className="hint-text" role="note" data-testid="wifi-not-up">{t('wifi.keep_anyway_hint')}</p>}
          <div className="btnrow">
            <button type="button" className="primary" data-testid="wifi-keep" disabled={busy != null} onClick={() => void act('keep', () => wifiPost('confirm', { trial_id: trial.id }), undefined, true)}>{t('wifi.keep')}</button>
            {notUp === trial.id && <button type="button" data-testid="wifi-keep-anyway" disabled={busy != null} onClick={() => void act('keep', () => wifiPost('confirm', { trial_id: trial.id, force: true }), undefined, true)}>{t('wifi.keep_anyway')}</button>}
            <button type="button" data-testid="wifi-revert" disabled={busy != null} onClick={() => void act('revert', () => wifiPost('revert'), undefined, true)}>{t('wifi.go_back_now')}</button>
          </div>
        </div>
      )}
      {joinFailed && <p className="hint-text" role="status" data-testid="wifi-join-failed" data-reason={joinFailed}>{t(`wifi.join_failed_${joinFailed}`, { network: info.config?.client?.ssid ?? '' })}</p>}
      {wentBack && <p className="hint-text" role="status" data-testid="wifi-went-back">{wentBack === 'boot' ? t('wifi.went_back_boot') : t('wifi.went_back_timer')}</p>}

      <p className="hint-text">{t('wifi.intro')}</p>
      {changeWhy && <p className="hint-text gate-why" id="wifi-why" role="note" data-testid="wifi-why">{changeWhy}</p>}
      {noRadio && <p className="hint-text gate-why" role="note" data-testid="wifi-no-radio">{t('wifi.why_no_radio')}</p>}
      {(info.other_radios?.length ?? 0) > 0 && <p className="hint-text" data-testid="wifi-other-radio">{t('wifi.other_radio')}</p>}
      {err && <p className="field-err" role="alert" data-testid="wifi-error">{err}</p>}

      <section aria-labelledby="wifi-mode-h" data-testid="wifi-mode">
        <h2 className="subhead" id="wifi-mode-h">{t('wifi.mode_title')}</h2>
        <Segmented value={draft.mode} label={t('wifi.mode_title')} options={modeOptions} disabled={!!changeWhy || noRadio} onChange={(mode) => set({ mode, lock24: mode === 'both' ? true : draft.lock24 })} />
        {draft.mode === 'both' && (
          <Switch checked={draft.lock24} onChange={(lock24) => set({ lock24 })} label={t('wifi.lock_24')} hint={t('wifi.lock_24_hint')} disabled={!!changeWhy} describedBy={tag('wifi-why')} />
        )}
        {info.client_channel != null && <p className="hint-text" data-testid="wifi-channel">{t('wifi.client_channel', { channel: info.client_channel })}</p>}
      </section>

      {c.status?.fleet && (
        <section aria-labelledby="wifi-join-h" data-testid="wifi-join-box">
          <h2 className="subhead" id="wifi-join-h">{t('wifi.join_box_title')} <BetaBadge /></h2>
          <p className="hint-text">{t('wifi.join_box_hint')}</p>
          <div className="btnrow"><button type="button" data-testid="wifi-join-box-start" disabled={!!changeWhy || noRadio || busy != null} aria-describedby={tag('wifi-why')} onClick={joinBox}>{t('wifi.join_box')}</button></div>
          {joining && <p className="hint-text" role="status" data-testid="wifi-join-box-how">{hot ? t('wifi.join_box_type') : t('wifi.join_box_pick')}</p>}
          {joining && <p className="hint-text" data-testid="wifi-join-box-after">{t('wifi.join_box_after', { name: boxName || 'skyctl', minutes: draft.confirm })}</p>}
        </section>
      )}

      <div data-testid="wifi-network">
        <Disclosure title={t('wifi.network_title')} summary={draft.netSsid || t('wifi.network_none')} open={openNet} onToggle={setOpenNet}>
          <p className="hint-text">{t('wifi.network_hint')}</p>
          <Field label={t('wifi.network_name')} hint={t('wifi.network_name_hint')}>
            {(id) => <input id={id} type="text" maxLength={32} value={draft.netSsid} disabled={!!changeWhy || noRadio} autoComplete="off" autoCapitalize="none" spellCheck={false} data-testid="wifi-ssid" onChange={(e) => set({ netSsid: e.target.value })} />}
          </Field>
          <div className="btnrow">
            <button type="button" data-testid="wifi-scan" disabled={!!changeWhy || noRadio || busy != null} onClick={() => void doScan()}>{busy === 'scan' ? t('wifi.scanning') : t('wifi.scan')}</button>
          </div>
          {hot && draft.mode !== 'hotspot' && <p className="hint-text" data-testid="wifi-scan-warn">{t('wifi.scan_warn')}</p>}
          {shown && (
            <ul className="remote-cmds" data-testid="wifi-networks" aria-label={t('wifi.networks_seen')}>
              {shown.length === 0 && <li className="hint-text">{joining ? t('wifi.join_box_none') : t('wifi.networks_none')}</li>}
              {shown.length === 0 && !joining && hasAntennaChoice && (
                <li className="hint-text" data-testid="wifi-antenna-hint">
                  {t(antenna.choice === 'internal' ? 'wifi.none_found_internal' : 'wifi.none_found_external')}{' '}
                  <button type="button" className="linklike" onClick={() => c.openSettings('computer')}>{t('wifi.open_computer')}</button>
                </li>
              )}
              {shown.map((n) => (
                <li key={n.ssid}>
                  <button type="button" className="wide" aria-pressed={draft.netSsid === n.ssid} disabled={!!changeWhy} onClick={() => set({ netSsid: n.ssid })}>
                    {n.security ? t('wifi.network_row', { ssid: n.ssid, signal: n.signal, security: n.security }) : t('wifi.network_row_open', { ssid: n.ssid, signal: n.signal })}
                  </button>
                </li>
              ))}
            </ul>
          )}
          <Field label={t('wifi.network_password')} hint={needsPass ? t('wifi.network_password_needed') : t('wifi.network_password_hint')}>
            {(id) => <input id={id} type="password" value={draft.netPass} disabled={!!changeWhy || noRadio} autoComplete="new-password" data-testid="wifi-net-password" onChange={(e) => set({ netPass: e.target.value })} />}
          </Field>
          <h3 className="subhead">{t('wifi.address_title')} <Term id="fixed-address"><></></Term></h3>
          <Segmented value={draft.fixed ? 'fixed' : 'auto'} label={t('wifi.address_title')} disabled={!!changeWhy || noRadio}
            options={[{ id: 'auto', label: t('wifi.address_auto') }, { id: 'fixed', label: t('wifi.address_fixed') }]} onChange={(v) => set({ fixed: v === 'fixed' })} />
          {draft.fixed && (
            <>
              <p className="hint-text">{t('wifi.address_hint')}</p>
              <Field label={t('wifi.address_ip')} hint={t('wifi.address_ip_hint')}>{(id) => <input id={id} type="text" inputMode="decimal" value={draft.addr} disabled={!!changeWhy} autoComplete="off" data-testid="wifi-addr" onChange={(e) => set({ addr: e.target.value })} />}</Field>
              <Field label={t('wifi.address_gateway')}>{(id) => <input id={id} type="text" inputMode="decimal" value={draft.gw} disabled={!!changeWhy} autoComplete="off" data-testid="wifi-gw" onChange={(e) => set({ gw: e.target.value })} />}</Field>
              <Field label={t('wifi.address_dns')} hint={t('wifi.address_dns_hint')}>{(id) => <input id={id} type="text" value={draft.dns} disabled={!!changeWhy} autoComplete="off" data-testid="wifi-dns" onChange={(e) => set({ dns: e.target.value })} />}</Field>
            </>
          )}
        </Disclosure>
      </div>

      <div data-testid="wifi-hotspot">
        <Disclosure title={t('wifi.hotspot_title')} summary={hot ? t('wifi.hotspot_summary_on') : hasHotspot ? t('wifi.hotspot_summary_off', { ssid: info.config?.hotspot?.ssid ?? '' }) : t('wifi.hotspot_summary_none')} open={openHot} onToggle={setOpenHot}>
          <p className="hint-text">{t('wifi.hotspot_hint')} <Term id="hotspot"><></></Term></p>
          <p className="hint-text" data-testid="wifi-hotspot-no-internet">{t('wifi.hotspot_no_internet')}</p>
          {countryWhy && <p className="hint-text gate-why" id="wifi-country-why" role="note" data-testid="wifi-country-why">{countryWhy}</p>}
          {!hasHotspot && !draft.makeHotspot && draft.mode !== 'hotspot' && draft.mode !== 'both' ? (
            <div className="btnrow"><button type="button" data-testid="wifi-make-hotspot" disabled={!!changeWhy || noRadio || !!countryWhy} aria-describedby={changeWhy ? 'wifi-why' : countryWhy ? 'wifi-country-why' : undefined} onClick={() => set({ makeHotspot: true })}>{t('wifi.hotspot_make')}</button></div>
          ) : (
            <>
              <Field label={t('wifi.hotspot_name')}>{(id) => <input id={id} type="text" maxLength={32} value={draft.hsSsid} disabled={!!changeWhy || !!countryWhy} autoComplete="off" spellCheck={false} data-testid="wifi-hs-ssid" onChange={(e) => set({ hsSsid: e.target.value })} />}</Field>
              <Field label={t('wifi.hotspot_password')} hint={hasHotspot ? t('wifi.hotspot_password_hint') : t('wifi.hotspot_password_new_hint')}>
                {(id) => <input id={id} type="password" value={draft.hsPass} disabled={!!changeWhy || !!countryWhy} autoComplete="new-password" data-testid="wifi-hs-password" onChange={(e) => set({ hsPass: e.target.value })} />}
              </Field>
              <Field label={t('wifi.hotspot_start_rule')}>
                {(id) => (
                  <select id={id} value={draft.rule} disabled={!!changeWhy || !!countryWhy} data-testid="wifi-rule" onChange={(e) => set({ rule: e.target.value as StartRule })}>
                    <option value="manual">{t('wifi.rule_manual')}</option>
                    <option value="boot">{t('wifi.rule_boot')}</option>
                    <option value="no_known">{t('wifi.rule_no_known')}</option>
                  </select>
                )}
              </Field>
              <p className="hint-text">{t('wifi.hotspot_address', { address: '10.42.0.1' })}</p>
            </>
          )}

          {hasHotspot && (
            <>
              <h3 className="subhead">{t('wifi.hotspot_now')}</h3>
              <p data-testid="wifi-hotspot-state" data-on={hot ? 'on' : waiting ? 'waiting' : 'off'} role="status">
                {waiting ? (waiting.reason === 'restore' ? t('wifi.hotspot_state_waiting_restore') : waiting.reason === 'channel' ? t('wifi.hotspot_state_waiting_channel', { channel: waiting.channel ?? 0 }) : waiting.reason === 'client' ? t('wifi.hotspot_state_waiting_client') : t('wifi.hotspot_state_waiting_failed', { channel: waiting.channel ?? 0 })) : hot ? (hot.rescue ? t('wifi.hotspot_state_rescue') : hotMin ? t('wifi.hotspot_state_left', hotMin) : t('wifi.hotspot_state_until_off')) : t('wifi.hotspot_state_off')}
              </p>
              {!hot && !waiting && <HotspotOn why={hotspotOnWhy} busy={busy != null} onOn={(minutes) => void act('hotspot-on', () => wifiPost('hotspot/on', minutes ? { minutes } : {}))} />}
              {(hot || waiting) && (
                <div className="btnrow">
                  {hot?.seconds_left != null && <button type="button" data-testid="wifi-hotspot-extend" disabled={!!hotspotKeepWhy || busy != null} onClick={() => void act('extend', () => wifiPost('hotspot/extend', { minutes: 30 }))}>{t('wifi.hotspot_extend')}</button>}
                  <button type="button" data-testid="wifi-hotspot-off" disabled={!!hotspotKeepWhy || busy != null} onClick={() => void act('off', () => wifiPost('hotspot/off'))}>{t('wifi.hotspot_off')}</button>
                </div>
              )}
              {hotspotKeepWhy && (hot || waiting) && <p className="hint-text gate-why" role="note">{hotspotKeepWhy}</p>}
              <div className="btnrow">
                <button type="button" data-testid="wifi-reveal" disabled={busy != null} onClick={() => (secret ? setSecret(null) : void showPassword())}>{secret ? t('wifi.password_hide') : t('wifi.password_show')}</button>
                <button type="button" data-testid="wifi-new-password" disabled={!!changeWhy || !!countryWhy || busy != null} aria-describedby={tag('wifi-why')} onClick={() => void newPassword()}>{t('wifi.password_new')}</button>
              </div>
              {secret && (
                <div className="setup-result" data-testid="wifi-secret">
                  {secret.fresh && <p className="hint-text" role="status">{t('wifi.password_made')}</p>}
                  <p>{t('wifi.password_line', { ssid: secret.ssid })}</p>
                  <input readOnly className="token-text" aria-label={t('wifi.hotspot_password')} value={secret.password} data-testid="wifi-secret-text" onFocus={(e) => e.currentTarget.select()} />
                  {secret.qr && <QrBlock text={secret.qr} label={t('wifi.qr_label')} id="wifi-join" />}
                </div>
              )}
            </>
          )}
        </Disclosure>
      </div>

      <NetworkStatus />

      <div data-testid="wifi-advanced">
        <Disclosure title={t('wifi.advanced_title')} summary={info.country ? t('wifi.country_is', { country: info.country }) : t('wifi.country_not_set')}>
          <Field label={t('wifi.country')} hint={t('wifi.country_hint')}>
            {(id) => (
              <select id={id} value={country || info.country || ''} disabled={!!changeWhy || noRadio} data-testid="wifi-country" onChange={(e) => setCountry(e.target.value)}>
                <option value="" disabled>{t('wifi.country_choose')}</option>
                {countryOptions().map((o) => <option key={o.code} value={o.code}>{t('wifi.country_option', { name: o.name, code: o.code })}</option>)}
              </select>
            )}
          </Field>
          <div className="btnrow">
            <button type="button" data-testid="wifi-country-set" disabled={!!changeWhy || noRadio || busy != null || !country || country === info.country} aria-describedby={tag('wifi-why')} onClick={() => void act('country', () => wifiPost('country', { country }), () => setCountry(''))}>{t('wifi.country_set')}</button>
          </div>
          <Field label={t('wifi.confirm_window')} hint={t('wifi.confirm_window_hint')}>
            {(id) => (
              <select id={id} value={draft.confirm} disabled={!!changeWhy} data-testid="wifi-confirm-minutes" onChange={(e) => set({ confirm: Number(e.target.value) })}>
                {[2, 5, 10].map((m) => <option key={m} value={m}>{t('wifi.minutes_option', { minutes: m })}</option>)}
              </select>
            )}
          </Field>
          <Switch checked={draft.rescue} onChange={(rescue) => set({ rescue })} label={t('wifi.rescue')} hint={t('wifi.rescue_hint')} disabled={!!changeWhy} describedBy={tag('wifi-why')} />
          <div className="btnrow">
            <button type="button" data-testid="wifi-unblock" disabled={!!changeWhy || noRadio || busy != null} aria-describedby={tag('wifi-why')} onClick={() => void act('unblock', () => wifiPost('unblock'))}>{t('wifi.unblock')}</button>
          </div>
          <p className="hint-text">{t('wifi.unblock_hint')}</p>
        </Disclosure>
      </div>

      {dirty && !trial && (
        <div className="wifi-apply" data-testid="wifi-apply-bar">
          {!review ? (
            <button type="button" className="primary wide" data-testid="wifi-apply" disabled={!!changeWhy || busy != null} aria-describedby={tag('wifi-why')} onClick={() => void doPlan()}>{t('wifi.apply')}</button>
          ) : (
            <div className="confirm" role="alertdialog" aria-label={t('wifi.review_title')} data-testid="wifi-review">
              <p>{t('wifi.review_lead')}</p>
              <ul>
                {review.find.map((f) => (
                  <li key={`${f.kind}-${f.ssid}`}>{f.kind === 'hotspot' ? t('wifi.find_hotspot', { ssid: f.ssid, address: f.address ?? '10.42.0.1' }) : t('wifi.find_network', { ssid: f.ssid })}</li>
                ))}
              </ul>
              <p className="hint-text">{t('wifi.review_window', { minutes: review.minutes })}</p>
              <div className="btnrow">
                <button type="button" onClick={() => setReview(null)}>{t('wifi.cancel')}</button>
                <button type="button" className="primary grow" data-testid="wifi-apply-keep" disabled={busy != null} onClick={() => void doApply()}>{t('wifi.apply_keep', { minutes: review.minutes })}</button>
              </div>
            </div>
          )}
        </div>
      )}
    </div>
  )
}

/** Turn the hotspot on for a time (or until it is turned off). */
function HotspotOn({ why, busy, onOn }: { why: string | null; busy: boolean; onOn: (minutes: number) => void }) {
  const [minutes, setMinutes] = useState('30')
  return (
    <>
      <Field label={t('wifi.hotspot_for')}>
        {(id) => (
          <select id={id} value={minutes} disabled={!!why} data-testid="wifi-hotspot-minutes" onChange={(e) => setMinutes(e.target.value)}>
            <option value="30">{t('wifi.for_30')}</option>
            <option value="60">{t('wifi.for_60')}</option>
            <option value="240">{t('wifi.for_240')}</option>
            <option value="0">{t('wifi.for_forever')}</option>
          </select>
        )}
      </Field>
      <div className="btnrow"><button type="button" data-testid="wifi-hotspot-on" disabled={!!why || busy} onClick={() => onOn(Number(minutes))}>{t('wifi.hotspot_on')}</button></div>
      {why && <p className="hint-text gate-why" role="note" data-testid="wifi-hotspot-on-why">{why}</p>}
    </>
  )
}
