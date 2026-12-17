import { useState } from 'react'
import { Disclosure, Empty, ErrorLine, Field, Section, Segmented, Switch } from '../components/ui'
import { t } from '../i18n'
import { PanelBody } from './PanelFrame'
import { allPanels } from './registry'
import type { PanelCtx } from './types'

/** `#kit`: the existing components and every registered panel (`#kit/panel/<id>`), for review and for the checks to come. Not linked from any menu. */
export function Kit({ ctx, panel }: { ctx: Omit<PanelCtx, 'region'>; panel: string | null }) {
  const [on, setOn] = useState(true)
  const [one, setOne] = useState('a')
  const c: PanelCtx = { ...ctx, region: 'main' }
  const list = allPanels().filter((p) => !panel || p.id === panel)
  // sample labels are the components' own names, not text for a person: they are not translated
  const name = (s: string) => s
  return (
    <div className="kit" data-scrolls="" data-testid="kit">
      <h2>{t('shell.kit')}</h2>
      {!panel && (
        <Section title={name('Section')}>
          <Field label={name('Field')}>{(id) => <input id={id} defaultValue={name('M 31')} />}</Field>
          <Switch checked={on} onChange={setOn} label={name('Switch')} />
          <Segmented label={name('Segmented')} value={one} options={[{ id: 'a', label: name('A') }, { id: 'b', label: name('B') }]} onChange={setOne} />
          <Disclosure title={name('Disclosure')}><p>{name('Disclosure')}</p></Disclosure>
          <Empty>{name('Empty')}</Empty>
          <ErrorLine error={name('ErrorLine')} />
        </Section>
      )}
      {list.map((p) => (
        <section key={p.id} className="pf" data-panel={p.id} aria-label={t(p.title)}>
          <header className="pf-head"><h2>{t(p.title)}</h2><span className="pf-sum">{p.id}</span></header>
          <PanelBody spec={p} ctx={c} />
        </section>
      ))}
    </div>
  )
}
