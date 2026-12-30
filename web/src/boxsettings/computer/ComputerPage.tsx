import { useId, useState } from 'react'
import { api } from '../../api'
import { ErrorLine, Section, Segmented, Switch, ToneIcon, useAction } from '../../components/ui'
import { gb } from '../../components/Storage'
import { t } from '../../i18n'
import type { Ctx } from '../registry'
import { ComputerFacts, useComputer } from './api'

const hours = (s: number) => (s >= 86400 ? t('computer.up_days', { days: Math.floor(s / 86400), hours: Math.floor((s % 86400) / 3600) }) : s >= 3600 ? t('computer.up_hours', { hours: Math.floor(s / 3600), minutes: Math.floor((s % 3600) / 60) }) : t('computer.up_minutes', { minutes: Math.floor(s / 60) }))

function Row({ label, value, tone, testid, note }: { label: string; value: string; tone?: 'ok' | 'warn'; testid: string; note?: string }) {
  return (
    <div className="cmp-row" data-testid={testid}>
      <span className="cmp-label">{label}</span>
      <b>{tone && <ToneIcon tone={tone} size={14} />}{tone ? ' ' : ''}{value}</b>
      {note && <small className="hint-text">{note}</small>}
    </div>
  )
}

function Connections({ f }: { f: ComputerFacts }) {
  if (f.usb3 == null && f.wifi_radio == null && f.bluetooth == null) return null
  return (
    <Section title={t('computer.connections')}>
      {f.usb3 != null && <Row testid="cmp-usb3" label={t('computer.usb3')} tone={f.usb3 === 'ok' ? 'ok' : 'warn'} value={t(`computer.state_${f.usb3}`)} note={f.usb3 === 'ok' ? undefined : t(f.usb3 === 'no_firmware' ? 'computer.usb3_no_firmware' : 'computer.usb3_not_working')} />}
      {f.wifi_radio != null && <Row testid="cmp-wifi" label={t('computer.wifi_radio')} tone={f.wifi_radio === 'ok' ? 'ok' : 'warn'} value={t(`computer.state_${f.wifi_radio}`)} note={f.wifi_radio === 'ok' ? undefined : t('computer.wifi_not_working')} />}
      {f.bluetooth != null && <Row testid="cmp-bt" label={t('computer.bluetooth')} value={t(`computer.bt_${f.bluetooth}`)} />}
    </Section>
  )
}

function AntennaBlock({ f, apply }: { f: ComputerFacts; apply: (choice: string) => void }) {
  const why = useId()
  const a = f.antenna
  if (!a) return null
  const none = a.options.length === 0
  const reason = none ? t('computer.antenna_pi_only') : !a.can_set ? t('computer.antenna_no_helper') : null
  return (
    <Section title={t('computer.antenna')}>
      <div data-testid="cmp-antenna">
        <Segmented<string> label={t('computer.antenna')} value={a.choice ?? ''} disabled={!!reason} onChange={apply}
          options={['internal', 'external'].map((id) => ({ id, label: t(`computer.antenna_${id}`), off: none || !a.options.includes(id) ? t('computer.antenna_pi_only') : null }))} />
        {reason ? <p id={why} className="hint-text gate-why" role="note">{reason}</p> : <p className="hint-text">{t('computer.antenna_hint')}</p>}
        {a.pending_restart && <p className="hint-text" role="status" data-testid="cmp-antenna-pending"><ToneIcon tone="warn" size={14} /> {t('computer.antenna_pending')}</p>}
      </div>
    </Section>
  )
}

/** Restart and Shut down: each asks first, in place; Shut down carries the switch for the 12 V ports, on by default and visible, so it is the person's act. */
function Power({ f, onDone }: { f: ComputerFacts; onDone: () => void }) {
  const [asking, setAsking] = useState<'restart' | 'shutdown' | null>(null)
  const [portsOff, setPortsOff] = useState(true)
  const [sent, setSent] = useState<'restart' | 'shutdown' | null>(null)
  const { err, busy, run } = useAction()
  const lock = f.actions.locked
  const offered = f.actions.restart || f.actions.shutdown
  const whyId = useId()
  const reason = !offered ? t(f.actions.reason === 'not_here' ? 'computer.no_actions_here' : 'computer.no_actions_permission') : lock ? t(`computer.locked_${lock}`) : null
  const go = (what: 'restart' | 'shutdown') => run(async () => {
    await api('POST', `/computer/${what}`, what === 'shutdown' ? { ports_off_first: portsOff && f.actions.has_ports } : undefined)
    setAsking(null)
    setSent(what)
    onDone()
  })
  return (
    <Section title={t('computer.restart_and_shutdown')}>
      {sent ? (
        <p className="hint-text" role="status" data-testid="cmp-sent">{t(sent === 'restart' ? 'computer.restarting' : 'computer.shutting_down')}</p>
      ) : asking ? (
        <div className="confirm" role="alertdialog" aria-label={t(asking === 'restart' ? 'computer.restart' : 'computer.shutdown')} data-testid="cmp-ask">
          <p>{t(asking === 'restart' ? 'computer.ask_restart' : 'computer.ask_shutdown')}</p>
          {asking === 'shutdown' && f.actions.has_ports && (
            <Switch label={t('computer.ports_off_first')} checked={portsOff} onChange={setPortsOff} hint={f.actions.ports_on > 0 ? t('computer.ports_off_first_hint', { count: f.actions.ports_on }) : t('computer.ports_off_first_none')} />
          )}
          <div className="btnrow tight">
            <button type="button" className="grow" onClick={() => setAsking(null)}>{t('confirm.cancel')}</button>
            <button type="button" className="danger grow" disabled={busy || !!lock} data-testid="cmp-confirm" onClick={() => void go(asking)}>{t(asking === 'restart' ? 'computer.restart' : 'computer.shutdown')}</button>
          </div>
        </div>
      ) : (
        <div className="btnrow tight">
          <button type="button" data-testid="cmp-restart" disabled={!f.actions.restart || !!lock} aria-describedby={reason ? whyId : undefined} onClick={() => setAsking('restart')}>{t('computer.restart')}</button>
          <button type="button" data-testid="cmp-shutdown" disabled={!f.actions.shutdown || !!lock} aria-describedby={reason ? whyId : undefined} onClick={() => setAsking('shutdown')}>{t('computer.shutdown')}</button>
        </div>
      )}
      {reason && !sent && <p id={whyId} className="hint-text gate-why" role="note" data-testid="cmp-why">{reason}</p>}
      {!sent && <p className="hint-text">{t(f.actions.has_ports ? 'computer.ports_note' : 'computer.restart_note')}</p>}
      <ErrorLine error={err} />
    </Section>
  )
}

/** Settings > Computer: what the box is, whether its parts work, and the few things to do to it. The same on an ASIAIR and on a Raspberry Pi. */
export function ComputerPage({ c }: { c: Ctx }) {
  const { facts: f, reload, set } = useComputer()
  const { err, run } = useAction()
  if (!f) return null
  const pi = c.status?.power?.pi
  const slowed = !!pi && (pi.soft_temp_limit_now || (pi.freq_capped_now && !pi.undervoltage_now))
  const rec = c.storage?.current
  const apply = (choice: string) => void run(async () => { set(await api<ComputerFacts>('PUT', '/computer/antenna', { choice })) })
  return (
    <div className="computer" data-testid="computer-page">
      <div className="cmp-id" data-testid="cmp-id">
        <b>{f.model ?? t('computer.unknown_model')}</b>
        <small className="hint-text">{f.memory_mb != null ? t('computer.memory', { gb: (f.memory_mb / 1024).toFixed(f.memory_mb >= 10240 ? 0 : 1) }) : ''}</small>
      </div>
      {f.verified_on_hardware === false && <p className="hint-text" role="note" data-testid="cmp-unverified"><ToneIcon tone="info" size={14} /> {t('computer.not_checked')}</p>}
      <Connections f={f} />
      <AntennaBlock f={f} apply={apply} />
      <ErrorLine error={err} />
      {f.temperature_c != null && (
        <Section title={t('computer.temperature')}>
          <Row testid="cmp-temp" label={t('computer.processor')} tone={slowed ? 'warn' : 'ok'} value={t(slowed ? 'computer.temp_slowed' : 'computer.temp_full', { celsius: Math.round(f.temperature_c) })} />
        </Section>
      )}
      {rec && (
        <Section title={t('computer.recordings')}>
          <Row testid="cmp-rec" label={t('computer.saved_on')} value={rec.label || rec.path} note={t('computer.free_of', { free: gb(rec.free), total: gb(rec.total) })} />
          <button type="button" className="small" onClick={() => c.openSettings('storage')}>{t('computer.change_drive')}</button>
        </Section>
      )}
      <Section title={t('computer.system')}>
        <Row testid="cmp-skyctl" label={t('computer.skyctl')} value={c.status?.version ?? ''} />
        {f.skyctl_os && <Row testid="cmp-skyctl-os" label={t('computer.skyctl_os')} value={f.skyctl_os} />}
        {f.nightbase && <Row testid="cmp-nightbase" label={t('computer.nightbase')} value={f.nightbase} />}
        {(f.debian || f.kernel) && <Row testid="cmp-os" label={t('computer.debian_kernel')} value={t('computer.debian_kernel_value', { debian: f.debian ?? '?', kernel: f.kernel ?? '?' })} />}
        {f.uptime_s != null && <Row testid="cmp-uptime" label={t('computer.uptime')} value={hours(f.uptime_s)} />}
      </Section>
      <Power f={f} onDone={() => void reload()} />
    </div>
  )
}
