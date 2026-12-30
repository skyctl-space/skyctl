import { registerSection, type Ctx } from '../registry'
import { t } from '../../i18n'
import { PowerSettings } from '../../components/PowerSettings'
import { Section } from '../../components/ui'
import { PowerOutputsPage } from './PowerOutputsPage'

/** The 12 V ports' line for the list (ADR 0095). */
function portsLine(c: Ctx): string {
  const ports = c.status?.power_outputs?.ports ?? []
  const on = ports.filter((p) => p.boot_on)
  if (!on.length) return t('powerout.summary_off', { ports: ports.length })
  return t('powerout.summary_on', { ports: ports.length, count: on.length, number: on[0].number })
}

/**
 * Settings > Power: the supply (a Pi's under-voltage and the stop, a battery, keep awake: the old "Power and computer") and, where the box declares 12 V
 * ports, the ports (the old "Power outputs", ADR 0095, unchanged). Absent, not greyed, where the machine has neither (a Pi 4 has no battery and no ports).
 */
export function registerPowerSection(): void {
  registerSection({
    id: 'power', title: () => t('power.title'), icon: 'power', group: 'place', order: 30, scope: 'box',
    when: (c) => { const pw = c.status?.power; return c.status?.power_outputs || (pw && (pw.battery || pw.pi || pw.can_sleep || pw.has_lid)) ? 'show' : 'hide' },
    summary: (c) => {
      const pw = c.status?.power
      const supply = pw?.battery ? t('moretab.battery_percent_charging', { percent: Math.round(pw.battery.percent), charging: pw.battery.charging || pw.battery.on_ac ? t('moretab.mains') : '' })
        : pw?.pi?.undervoltage_now ? t('power.under_voltage') : pw?.pi?.input_v != null ? t('settings.power_supply_v', { volts: pw.pi.input_v.toFixed(2) }) : pw?.awake_held ? t('moretab.keeping_awake') : ''
      const text = [supply, c.status?.power_outputs ? portsLine(c) : ''].filter(Boolean).join(' · ')
      return { text, tone: pw?.pi?.undervoltage_now ? 'warn' : undefined }
    },
    // the supply's choices and the ports grey themselves while a recording runs
    safeDuringRecording: 'partly',
    keywords: ['battery', 'supply', 'sleep', 'awake', 'lid', 'voltage', '12 v', 'port', 'dew', 'heater', 'outputs', 'dc'],
    render: (c) => (
      <>
        {c.status?.power && <Section title={t('power.supply')}><PowerSettings status={c.status} /></Section>}
        {c.status?.power_outputs && <Section title={t('power.outputs')}><PowerOutputsPage c={c} /></Section>}
      </>
    ),
  })
}
