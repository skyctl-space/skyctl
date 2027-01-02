import { useEffect, useState } from 'react'
import type { PowerPort, PowerRole } from '../../api'
import type { Ctx } from '../registry'
import { portName, PowerSwitches, usePorts } from '../../components/PowerOutputsCard'
import { ErrorLine, Field, Segmented, useAction } from '../../components/ui'
import { t } from '../../i18n'

const ROLES: PowerRole[] = ['mount', 'camera', 'dew_heater', 'other', 'none']

const badge = (p: PowerPort) => (!p.available ? t('powerout.badge_unknown') : !p.on ? t('powerout.badge_off') : p.duty < 100 ? t('powerout.percent', { duty: p.duty }) : t('powerout.badge_on'))

/** One editor for the selected port: beside the list where there is room, below it on a phone. */
function Editor({ port, send }: { port: PowerPort; send: (body: Record<string, unknown>) => void }) {
  const [name, setName] = useState(port.name ?? '')
  const [level, setLevel] = useState(port.boot_duty)
  useEffect(() => { setName(port.name ?? '') }, [port.name])
  useEffect(() => { setLevel(port.boot_duty) }, [port.boot_duty])
  const saveName = () => { if (name.trim() !== (port.name ?? '')) send({ name }) }
  const commit = () => { if (level !== port.boot_duty) send({ boot_duty: level }) }
  const locked = port.locked && (port.role === 'mount' || port.role === 'camera') ? t(`powerout.locked_${port.role}_${port.locked}`) : null
  return (
    <div className="po-editor" data-testid="port-editor">
      <h4>{t('powerout.port_n', { number: port.number })}</h4>
      <Field label={t('powerout.name')}>{(id) => (
        <input id={id} type="text" maxLength={40} value={name} placeholder={t('powerout.port_n', { number: port.number })}
          onChange={(e) => setName(e.target.value)} onBlur={saveName} onKeyDown={(e) => { if (e.key === 'Enter') saveName() }} />
      )}</Field>
      <div className="field">
        <label>{t('powerout.used_for')}</label>
        <Segmented label={t('powerout.used_for')} value={port.role} onChange={(role) => send({ role })}
          options={ROLES.map((id) => ({ id, label: t(`powerout.role_${id}`), off: locked && id !== 'mount' && id !== 'camera' ? locked : null }))} />
        <div className="hint-text">{t(`powerout.role_hint_${port.role}`)}</div>
      </div>
      <div className="field">
        <label>{t('powerout.at_power_on')}</label>
        <Segmented label={t('powerout.at_power_on')} value={port.boot_on ? 'on' : 'off'} onChange={(v) => send({ boot_on: v === 'on' })}
          options={[{ id: 'off', label: t('powerout.off') }, { id: 'on', label: t('powerout.on') }]} />
        <div className="hint-text">{t('powerout.at_power_on_hint')}</div>
      </div>
      {port.role === 'dew_heater' && port.can_dim && (
        <Field label={t('powerout.heater_at_power_on')} hint={t('powerout.heater_at_power_on_hint')}>{(id) => (
          <div className="po-level">
            <input id={id} type="range" min={5} max={100} step={5} value={level} disabled={!port.boot_on} aria-valuetext={t('powerout.percent', { duty: level })}
              onChange={(e) => setLevel(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit} />
            <b>{t('powerout.percent', { duty: level })}</b>
          </div>
        )}</Field>
      )}
    </div>
  )
}

export function PowerOutputsPage({ c }: { c: Ctx }) {
  const { data, change } = usePorts(c.status)
  const { err, run } = useAction()
  const [selected, setSelected] = useState<string | null>(null)
  if (!data) return null
  const port = data.ports.find((p) => p.id === selected) ?? data.ports[0]
  return (
    <>
      <p className="hint-text">{t('powerout.intro', { count: data.ports.length })}</p>
      <div className="po-intro">
        <p><b>{t('powerout.all_off')}</b></p>
        <p className="hint-text">{t('powerout.box_applies')}</p>
      </div>
      {/* the switches are here too, not only on the rail: "At power-on" below changes what happens at the next power-on and switches nothing now */}
      <PowerSwitches status={c.status} />
      {!data.boot_known && <p className="err" role="alert">{t('powerout.boot_unknown')}</p>}
      <div className="po-split">
        <ul className="po-rows">
          {data.ports.map((p) => (
            <li key={p.id}>
              <button type="button" className="po-row" aria-pressed={p.id === port.id} data-testid={`port-row-${p.id}`} onClick={() => setSelected(p.id)}>
                <span className="po-num" aria-hidden="true">{p.number}</span>
                <span className="po-row-main">
                  <b>{portName(p)}</b>
                  <small>{t('powerout.row_line', { role: p.role === 'none' ? t('powerout.not_used') : t(`powerout.role_${p.role}`), state: p.boot_on ? t('powerout.on') : t('powerout.off') })}</small>
                </span>
                <span className={`po-badge ${p.on ? 'on' : ''}`}>{badge(p)}</span>
              </button>
            </li>
          ))}
        </ul>
        <Editor key={port.id} port={port} send={(body) => void run(() => change(`${port.id}/config`, body))} />
      </div>
      <ErrorLine error={err} />
    </>
  )
}
