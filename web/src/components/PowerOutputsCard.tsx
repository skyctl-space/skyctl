import { useEffect, useRef, useState } from 'react'
import { api, PowerOutputs, PowerPort, Status } from '../api'
import { openSettings } from '../boxsettings/route'
import { useCard } from '../pictureCard'
import { t } from '../i18n'
import { PictureCard } from './PictureCard'
import { InlineConfirm } from './InlineConfirm'
import { ErrorLine, useAction } from './ui'

/** What the person calls a port: the name they gave it, else its number. */
export const portName = (p: PowerPort) => p.name ?? t('powerout.port_n', { number: p.number })

/**
 * The ports as the page shows them: the status, or the answer to a change until the status has caught up (so a switch does not flip back for a moment).
 */
export function usePorts(status: Status | null): { data: PowerOutputs | null; change: (path: string, body: unknown) => Promise<void> } {
  const [answer, setAnswer] = useState<PowerOutputs | null>(null)
  const seen = JSON.stringify(status?.power_outputs ?? null)
  useEffect(() => { setAnswer(null) }, [seen])
  const change = async (path: string, body: unknown) => { setAnswer(await api<PowerOutputs>('PUT', `/power/outputs/${path}`, body)) }
  return { data: status?.power_outputs ? (answer ?? status.power_outputs) : null, change }
}

/** A heater's power: − and + and a slider, sent when the finger lets go of it. */
function Level({ port, send }: { port: PowerPort; send: (duty: number) => void }) {
  const [at, setAt] = useState(port.duty)
  const held = useRef(false)
  useEffect(() => { if (!held.current) setAt(port.duty) }, [port.duty])
  const commit = () => { if (held.current) { held.current = false; send(at) } }
  const step = (by: number) => { const v = Math.min(100, Math.max(5, at + by)); setAt(v); send(v) }
  return (
    <div className="po-level">
      <button type="button" aria-label={t('powerout.less', { name: portName(port) })} disabled={at <= 5} onClick={() => step(-5)}>−</button>
      <input type="range" min={5} max={100} step={5} value={at} aria-label={t('powerout.power_of', { name: portName(port) })} aria-valuetext={t('powerout.percent', { duty: at })}
        onChange={(e) => { held.current = true; setAt(Number(e.target.value)) }} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
      <button type="button" aria-label={t('powerout.more', { name: portName(port) })} disabled={at >= 100} onClick={() => step(5)}>+</button>
      <b>{t('powerout.percent', { duty: at })}</b>
    </div>
  )
}

/** The switches of every port: in the card on the picture, and in Settings on the deep-sky screen, which has no rail. */
/** `select` makes it Settings' one list: each row also opens that port's editor when tapped (not on its switch). */
export function PowerSwitches({ status, select }: { status: Status | null; select?: { id: string; onSelect: (id: string) => void } }) {
  const { data, change } = usePorts(status)
  const { err, busy, run } = useAction()
  const [asking, setAsking] = useState<string | null>(null)
  // the question goes when what it was about changed: the port went off, or became locked
  useEffect(() => { if (asking && !data?.ports.some((p) => p.id === asking && p.on && !p.locked)) setAsking(null) }, [asking, data])
  if (!data) return null
  const volts = status?.power?.pi?.input_v
  const set = (p: PowerPort, body: { on?: boolean; duty?: number }) => void run(() => change(p.id, body))
  return (
    <div className={select ? 'po-list' : 'po-card'}>
      {!select && <div className="po-head"><h3>{t('powerout.outputs')}</h3>{volts != null && <span>{t('powerout.volts_in', { volts: volts.toFixed(1) })}</span>}</div>}
      {data.ports.map((p) => {
        const why = !p.available ? t('powerout.not_available') : p.locked && p.on ? t(`powerout.locked_${p.role}_${p.locked}`) : null
        return (
          <div key={p.id} className="po-port" data-testid={`port-${p.id}`}>
            {select ? (
              <div className="po-listrow">
                <button type="button" className="po-row" aria-pressed={p.id === select.id} data-testid={`port-row-${p.id}`} onClick={() => select.onSelect(p.id)}>
                  <span className="po-num" aria-hidden="true">{p.number}</span>
                  <span className="po-row-main"><b>{portName(p)}</b><small>{p.role === 'none' ? t('powerout.not_used') : t(`powerout.role_${p.role}`)}</small></span>
                </button>
                <label className={`switch ${why ? 'is-disabled' : ''}`}>
                  <input type="checkbox" role="switch" checked={p.on} disabled={!!why || busy} aria-label={portName(p)} aria-describedby={why ? `po-why-${p.id}` : undefined}
                    onChange={(e) => { if (!e.target.checked && p.role === 'mount') setAsking(p.id); else set(p, { on: e.target.checked }) }} />
                  <span className="sw-text" />
                  <span className="sw-track" aria-hidden="true"><span className="sw-knob" /></span>
                </label>
              </div>
            ) : (
            <label className={`switch ${why ? 'is-disabled' : ''}`}>
              <span className="po-num" aria-hidden="true">{p.number}</span>
              <input type="checkbox" role="switch" checked={p.on} disabled={!!why || busy} aria-describedby={why ? `po-why-${p.id}` : undefined}
                onChange={(e) => { if (!e.target.checked && p.role === 'mount') setAsking(p.id); else set(p, { on: e.target.checked }) }} />
              <span className="sw-text"><span className="sw-label">{portName(p)}</span></span>
              <span className="sw-track" aria-hidden="true"><span className="sw-knob" /></span>
            </label>
            )}
            {why && <p id={`po-why-${p.id}`} className="gate-why hint-text po-why" role="note">{why}</p>}
            {asking === p.id && (
              <InlineConfirm label={t('powerout.confirm_title')} title={t('powerout.confirm_title')} text={t('powerout.confirm_text')} action={t('powerout.switch_off')}
                onCancel={() => setAsking(null)} onConfirm={() => { setAsking(null); set(p, { on: false }) }} />
            )}
            {p.on && p.role === 'dew_heater' && p.can_dim && <Level port={p} send={(duty) => set(p, { duty })} />}
          </div>
        )
      })}
      <ErrorLine error={err} />
    </div>
  )
}

/** "Power" on the rail: the box's 12 V ports, live. Its rail button exists only on a box that declares ports. */
export function PowerOutputsCard({ status }: { status: Status | null }) {
  const [open, , closeIt] = useCard('powerout')
  const there = !!status?.power_outputs
  useEffect(() => { if (open && status && !there) closeIt() }, [open, there]) // eslint-disable-line react-hooks/exhaustive-deps
  if (!open || !there) return null
  return (
    <PictureCard id="powerout" home="left" title={t('rail.power')} label={t('powerout.title')} testId="powerout-card" onClose={closeIt}>
      <PowerSwitches status={status} />
      <p className="hint-text">{t('powerout.settings_hint')}{' '}<button type="button" className="linklike" onClick={() => { closeIt(); openSettings('power') }}>{t('powerout.settings_link')}</button></p>
    </PictureCard>
  )
}
