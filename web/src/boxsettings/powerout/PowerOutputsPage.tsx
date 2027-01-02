import { useEffect, useState } from 'react'
import type { PowerPort, PowerRole } from '../../api'
import type { Ctx } from '../registry'
import { PowerSwitches, usePorts } from '../../components/PowerOutputsCard'
import { ErrorLine, Field, Segmented, useAction } from '../../components/ui'
import { t } from '../../i18n'

const ROLES: PowerRole[] = ['mount', 'camera', 'dew_heater', 'other', 'none']

/** One editor for the selected port: beside the list where there is room, below it on a phone. */
function Editor({ port, send }: { port: PowerPort; send: (body: Record<string, unknown>) => void }) {
  const [name, setName] = useState(port.name ?? '')
  useEffect(() => { setName(port.name ?? '') }, [port.name])
  const saveName = () => { if (name.trim() !== (port.name ?? '')) send({ name }) }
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
      {!data.boot_known && <p className="err" role="alert">{t('powerout.boot_unknown')}</p>}
      {/* one list: the row opens the port's editor, its switch switches the port now and the computer keeps it for the next power-on */}
      <div className="po-split">
        <PowerSwitches status={c.status} select={{ id: port.id, onSelect: setSelected }} />
        <Editor key={port.id} port={port} send={(body) => void run(() => change(`${port.id}/config`, body))} />
      </div>
      <ErrorLine error={err} />
    </>
  )
}
