import { ReactNode, useState } from 'react'
import { registerGroup, registerSection } from '../boxsettings/registry'
import { Segmented, Switch } from '../components/ui'
import { t } from '../i18n'
import { useDeviceSetting } from '../shell/device'
import { PRESETS, useLayout } from '../shell/layout'
import { useScreen } from '../shell/sizeClass'
import { Soon } from './Soon'

export const GLOVES_KEY = 'gloves'

/** The Display section (device scope): the gloves density. The Night watch preset picks it too. */
function Display() {
  const [gloves, setGloves] = useDeviceSetting(GLOVES_KEY, false)
  return <Switch checked={gloves} onChange={setGloves} label={t('shell.gloves')} />
}

/** The Layouts section (device scope): the preset of this screen size and Reset all. */
function Layouts() {
  const [gloves, setGloves] = useDeviceSetting(GLOVES_KEY, false)
  const screen = useScreen(gloves)
  const layout = useLayout(screen.size, screen.orientation)
  const [ask, setAsk] = useState(false)
  return (
    <div className="layouts">
      <Segmented label={t('shell.layout_preset')} value={layout.layout.preset} options={PRESETS.map((p) => ({ id: p, label: t(`shell.preset_${p}`) }))}
        onChange={(p) => { layout.preset(p); setGloves(p === 'night') }} />
      {ask ? (
        <div className="confirm" role="alertdialog" aria-label={t('shell.reset_all')}>
          <p>{t('shell.reset_all_ask')}</p>
          <div className="btnrow end">
            <button type="button" onClick={() => setAsk(false)}>{t('shell.cancel')}</button>
            <button type="button" className="danger" onClick={() => { layout.resetAll(); setGloves(false); setAsk(false) }}>{t('shell.reset_all')}</button>
          </div>
        </div>
      ) : <button type="button" className="wide" onClick={() => setAsk(true)}>{t('shell.reset_all')}</button>}
    </div>
  )
}

export function registerDeepSkySettings() {
  registerGroup({ id: 'deepsky', title: () => t('shell.kind_deepsky'), order: 25 })
  const section = (id: string, key: string, order: number, scope: 'box' | 'device', render: () => ReactNode, summary: string) =>
    registerSection({ id, title: () => t(`deepsky.set_${key}`), icon: 'sliders', group: 'deepsky', order, scope, safeDuringRecording: true, summary: () => ({ text: t(summary) }), render })
  section('display', 'display', 5, 'device', () => <Display />, 'shell.summary_layouts')
  section('layouts', 'layouts', 10, 'device', () => <Layouts />, 'shell.summary_layouts')
  for (const [id, key, order, scope] of [['boxes', 'boxes', 20, 'device'], ['notifications', 'notifications', 30, 'box'], ['safety-policy', 'safety_policy', 40, 'box'], ['sequencer', 'sequencer', 50, 'box']] as const) {
    section(id, key, order, scope, () => <Soon line={`deepsky.set_${key}_soon`} />, 'deepsky.coming_soon')
  }
}
