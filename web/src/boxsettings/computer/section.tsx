import { registerSection, type Summary } from '../registry'
import { api } from '../../api'
import { t } from '../../i18n'
import { ComputerPage } from './ComputerPage'
import type { ComputerFacts } from './api'

/**
 * The list's line is a state, like the other rows' ("ASIAIR Plus · 53 °C"). The status does not carry the model or the processor's temperature, so the list asks
 * `GET /api/computer` itself, at most once in 30 s while it is shown, and the next status tick draws what it read. Without both facts it says what it has.
 */
let last: { model: string | null; celsius: number | null } | null = null
let asked = 0
function ask(): void {
  if (Date.now() - asked < 30000) return
  asked = Date.now()
  api<ComputerFacts>('GET', '/computer').then((f) => { last = { model: f.model, celsius: f.temperature_c } }).catch(() => undefined)
}
function summary(): Summary {
  ask()
  const model = last?.model || null
  const celsius = last?.celsius != null ? Math.round(last.celsius) : null
  if (model && celsius != null) return { text: t('computer.summary_model_temp', { model, celsius }) }
  if (model) return { text: model }
  if (celsius != null) return { text: t('computer.summary_temp', { celsius }) }
  return { text: t('computer.summary') }
}

/** Settings > Computer: the box itself (model, USB 3 and Wi-Fi, antenna, temperature, versions) and Restart and Shut down. On every box, a Raspberry Pi included. */
export function registerComputerSection(): void {
  registerSection({
    id: 'computer', title: () => t('computer.title'), icon: 'chip', group: 'place', order: 35, scope: 'box',
    summary,
    // reading is always fine; Restart and Shut down grey themselves with their reason while the telescope works
    safeDuringRecording: 'partly', danger: true,
    keywords: ['restart', 'reboot', 'shut down', 'power off', 'antenna', 'usb 3', 'firmware', 'temperature', 'asiair', 'version', 'nightbase'],
    render: (c) => <ComputerPage c={c} />,
  })
}
