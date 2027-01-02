import { registerSection } from '../registry'
import { t } from '../../i18n'
import { ComputerPage } from './ComputerPage'

/** Settings > Computer: the box itself (model, USB 3 and Wi-Fi, antenna, temperature, versions) and Restart and Shut down. On every box, a Raspberry Pi included. */
export function registerComputerSection(): void {
  registerSection({
    id: 'computer', title: () => t('computer.title'), icon: 'chip', group: 'place', order: 35, scope: 'box',
    summary: () => ({ text: t('computer.summary') }),
    // reading is always fine; Restart and Shut down grey themselves with their reason while the telescope works
    safeDuringRecording: 'partly', danger: true,
    keywords: ['restart', 'reboot', 'shut down', 'power off', 'antenna', 'usb 3', 'firmware', 'temperature', 'asiair', 'version', 'nightbase'],
    render: (c) => <ComputerPage c={c} />,
  })
}
