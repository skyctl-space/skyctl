import { registerSection, type Ctx } from '../registry'
import { t } from '../../i18n'
import { PowerOutputsPage } from './PowerOutputsPage'

/** Settings > Power outputs (ADR 0095): the names, uses and power-on states of the box's 12 V ports. Absent on a box that declares none. */
function summary(c: Ctx): string {
  const ports = c.status?.power_outputs?.ports ?? []
  const on = ports.filter((p) => p.boot_on)
  if (!on.length) return t('powerout.summary_off', { ports: ports.length })
  return t('powerout.summary_on', { ports: ports.length, count: on.length, number: on[0].number })
}

export function registerPowerOutputsSection(): void {
  registerSection({
    id: 'power-outputs', title: () => t('powerout.title'), icon: 'plug', group: 'place', order: 25, scope: 'box',
    when: (c) => (c.status?.power_outputs ? 'show' : 'hide'),
    summary: (c) => ({ text: summary(c) }),
    // the page greys nothing: the power-on states may change at any time, and the switches' locks are the card's
    safeDuringRecording: true,
    keywords: ['12 v', 'port', 'dew', 'heater', 'outputs', 'dc'],
    render: (c) => <PowerOutputsPage c={c} />,
  })
}
