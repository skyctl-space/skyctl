import { useCallback, useEffect, useRef, useState } from 'react'
import { copyText } from '../../clipboard'
import { Disclosure } from '../../components/ui'
import { t, tr } from '../../i18n'
import { PhoneBlocked } from '../../components/PhoneBlocked'
import { getNetwork, type NetInterface, type NetRoute, type NetWifi, type NetworkInfo } from './api'

const REFRESH_MS = 10_000

const KINDS: Record<string, () => string> = {
  ethernet: () => t('wifi.net_kind_ethernet'),
  wifi: () => t('wifi.net_kind_wifi'),
  hotspot: () => t('wifi.net_kind_hotspot'),
  usb_gadget: () => t('wifi.net_kind_usb_gadget'),
  bridge: () => t('wifi.net_kind_bridge'),
  virtual: () => t('wifi.net_kind_virtual'),
}
const kindWord = (k: string): string => (KINDS[k] ?? (() => t('wifi.net_kind_other')))()

/** The one line a route gives for "where the Internet goes". */
function defaultLine(r: NetRoute): string {
  return r.gateway ? t('wifi.net_default_via', { iface: r.interface, gateway: r.gateway }) : t('wifi.net_default_on', { iface: r.interface })
}

function wifiWords(w: NetWifi): string[] {
  const out: string[] = []
  if (w.role === 'hotspot') out.push(w.ssid ? t('wifi.net_role_hotspot', { ssid: w.ssid }) : t('wifi.net_role_hotspot_noname'))
  else if (w.connected && w.ssid) out.push(t('wifi.net_role_client', { ssid: w.ssid }))
  else out.push(t('wifi.net_role_client_off'))
  if (w.band && w.channel != null) out.push(t('wifi.net_band_channel', { band: w.band, channel: w.channel }))
  if (w.signal_dbm != null) out.push(t('wifi.net_signal', { dbm: w.signal_dbm }))
  if (w.rx_mbps != null && w.tx_mbps != null) out.push(t('wifi.net_rates', { rx: Math.round(w.rx_mbps), tx: Math.round(w.tx_mbps) }))
  return out
}

function CopyIcon() {
  return (
    <svg viewBox="0 0 16 16" width="18" height="18" aria-hidden="true">
      <rect x="5.5" y="5.5" width="8" height="8" rx="1.5" fill="none" stroke="currentColor" strokeWidth="1.6" />
      <path d="M10.5 3.5v-.2A1.3 1.3 0 0 0 9.2 2H3.8A1.8 1.8 0 0 0 2 3.8v5.4A1.3 1.3 0 0 0 3.3 10.5h.2" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  )
}

/** A value the person may copy: the text, then an icon button of 44 px. A browser that refuses the copy gets the text selected and says so. */
function Copyable({ text, shown, say }: { text: string; shown: string; say: (m: string) => void }) {
  const span = useRef<HTMLSpanElement>(null)
  const copy = async (host: HTMLElement) => {
    if (await copyText(text, host)) { say(t('wifi.net_copied', { value: text })); return }
    const el = span.current
    if (el) { const r = document.createRange(); r.selectNodeContents(el); const s = window.getSelection(); s?.removeAllRanges(); s?.addRange(r) }
    say(t('wifi.net_copy_failed'))
  }
  return (
    <span className="net-copyable">
      <span className="net-value" ref={span} data-testid="net-value">{shown}</span>
      <button type="button" className="net-copy" aria-label={t('wifi.net_copy', { value: text })} data-testid="net-copy" onClick={(e) => void copy(e.currentTarget.parentElement ?? document.body)}><CopyIcon /></button>
    </span>
  )
}

function InterfaceRow({ n, say }: { n: NetInterface; say: (m: string) => void }) {
  const facts: string[] = []
  if (n.up && n.carrier === false) facts.push(t('wifi.net_no_link'))
  if (n.speed_mbps) facts.push(t('wifi.net_speed', { mbps: n.speed_mbps }))
  if (n.mtu) facts.push(t('wifi.net_mtu', { mtu: n.mtu }))
  if (n.addressing === 'static') facts.push(t('wifi.net_addressing_static'))
  else if (n.addressing === 'dhcp') facts.push(t('wifi.net_addressing_dhcp'))
  return (
    <li className="net-iface" data-testid={`net-iface-${n.name}`}>
      <p className="net-head"><b>{n.name}</b> <span>{kindWord(n.kind)}</span> <span className="net-state" data-up={n.up ? 'up' : 'down'}>{n.up ? t('wifi.net_up') : t('wifi.net_down')}</span></p>
      {n.wifi && <p className="hint-text" data-testid={`net-wifi-${n.name}`}>{wifiWords(n.wifi).join(' · ')}</p>}
      {facts.length > 0 && <p className="hint-text">{facts.join(' · ')}</p>}
      {n.category && <p className="hint-text" data-testid={`net-category-${n.category}`}>{n.category === 'public' ? t('windows.net_public') : n.category === 'private' ? t('windows.net_private') : t('windows.net_domain')}</p>}
      {n.addresses.map((a) => (
        <p key={`${a.address}/${a.prefix}`} className="net-addr"><Copyable text={a.address} shown={`${a.address}/${a.prefix}`} say={say} /></p>
      ))}
    </li>
  )
}

/**
 * The box's network as it is now (`GET /api/network`): every interface that is up with its addresses (each can be copied), the Wi-Fi radios in words, where the
 * Internet goes out, the routes and the DNS servers. Collapsed on a phone, open on a wide screen, and remembered nowhere. It reads on opening and every 10
 * seconds, only while it is open and the page is visible; closed, it asks nothing.
 */
export function NetworkStatus({ mac = false }: { mac?: boolean }) {
  const narrow = typeof window !== 'undefined' && window.matchMedia('(max-width: 699px)').matches
  const [open, setOpen] = useState(!narrow)
  const [info, setInfo] = useState<NetworkInfo | null>(null)
  const [failed, setFailed] = useState(false)
  const [said, setSaid] = useState('')
  const alive = useRef(true)
  useEffect(() => { alive.current = true; return () => { alive.current = false } }, [])

  const load = useCallback(async () => {
    const r = await getNetwork()
    if (!alive.current) return
    if (r) { setInfo(r); setFailed(false) } else setFailed(true)
  }, [])
  useEffect(() => {
    if (!open) return
    let id: number | undefined
    const stop = () => { if (id != null) { window.clearInterval(id); id = undefined } }
    const start = () => { stop(); if (document.visibilityState === 'visible') { void load(); id = window.setInterval(() => { void load() }, REFRESH_MS) } }
    start()
    document.addEventListener('visibilitychange', start)
    return () => { stop(); document.removeEventListener('visibilitychange', start) }
  }, [open, load])

  const up = (info?.interfaces ?? []).filter((n) => n.up)
  const summary = info?.available ? t('wifi.net_summary', { count: up.length }) : undefined
  const routes = info?.routes ?? []
  const defaults = [info?.default_route, info?.default_route_v6].filter((r): r is NetRoute => !!r)
  return (
    <div data-testid="wifi-netstatus">
      <Disclosure title={t('wifi.net_title')} summary={summary} open={open} onToggle={setOpen}>
        {!info && !failed && <p className="hint-text" role="status">{t('wifi.net_loading')}</p>}
        {failed && !info && <p className="hint-text gate-why" role="note" data-testid="net-error">{t('wifi.net_error')}</p>}
        {info && !info.available && <p className="hint-text gate-why" role="note" data-testid="net-unavailable">{tr(info.reason?.key, null, info.reason?.text ?? t('wifi.net_error'))}</p>}
        {info?.available && (
          <>
            <PhoneBlocked blocked={info.phone_blocked} />
            {info.phone_urls && (
              <div data-testid="net-phone">
                <h3 className="subhead">{t('windows.net_phone')}</h3>
                {info.phone_urls.map((u) => <p key={u} className="net-addr"><Copyable text={u} shown={u} say={setSaid} /></p>)}
                {info.phone_urls.length === 0 && <p className="hint-text">{t(mac ? 'macos.no_address' : 'windows.no_address')}</p>}
                {info.phone_urls.some((u) => new URL(u).hostname.endsWith('.local')) && <p className="hint-text">{t(mac ? 'macos.reach_name' : 'windows.reach_name')}</p>}
              </div>
            )}
            <p className="hint-text">{t('wifi.net_hint')}</p>
            <ul className="net-list" aria-label={t('wifi.net_title')}>
              {up.map((n) => <InterfaceRow key={n.name} n={n} say={setSaid} />)}
            </ul>
            {up.length === 0 && <p className="hint-text">{t('wifi.net_none_up')}</p>}
            <p role="status" aria-live="polite" className="net-said" data-testid="net-said">{said}</p>
            <h3 className="subhead">{t('wifi.net_internet')}</h3>
            {defaults.length === 0
              ? <p data-testid="net-default">{t('wifi.net_no_default')}</p>
              : defaults.map((r) => <p key={r.family} data-testid="net-default">{defaultLine(r)}</p>)}
            <h3 className="subhead">{t('wifi.net_dns')}</h3>
            {(info.dns ?? []).length === 0
              ? <p className="hint-text">{t('wifi.net_dns_none')}</p>
              : (info.dns ?? []).map((d) => <p key={d} className="net-addr" data-testid="net-dns"><Copyable text={d} shown={d} say={setSaid} /></p>)}
            <div data-testid="net-routes">
              <Disclosure title={t('wifi.net_routes_title')} summary={t('wifi.net_routes_count', { count: routes.length })}>
                <div className="net-table-wrap">
                  <table className="net-table">
                    <thead><tr><th scope="col">{t('wifi.net_col_to')}</th><th scope="col">{t('wifi.net_col_via')}</th><th scope="col">{t('wifi.net_col_on')}</th><th scope="col">{t('wifi.net_col_metric')}</th></tr></thead>
                    <tbody>
                      {routes.map((r, i) => (
                        <tr key={i}>
                          <td>{r.destination === 'default' ? t('wifi.net_route_default') : r.destination}</td>
                          <td>{r.gateway ?? t('wifi.net_route_direct')}</td>
                          <td>{r.interface}</td>
                          <td>{r.metric ?? ''}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </Disclosure>
            </div>
          </>
        )}
      </Disclosure>
    </div>
  )
}
