import { t } from '../../i18n'
import { registerSection, type Ctx, type Summary } from '../registry'
import type { UpdatesInfo } from './api'
import { UpdatesPage } from './UpdatesPage'

/**
 * Settings > Updates (ADR 0098, ADR 0056): the versions this box ran, a note on each, Marked good, and (in the next slices) looking for updates, installing,
 * going back and pinning. The same section on Linux, Windows and macOS. The list's line is what the page, or the status bar's version corner, last read.
 */
let last: UpdatesInfo | null = null

export function rememberUpdates(info: UpdatesInfo): void {
  last = info
}

function summary(c: Ctx): Summary {
  if (last?.local_build) return { text: t('updates.summary_local') }
  return { text: t('updates.summary_running', { version: last?.version ?? c.status?.version ?? '' }) }
}

export function registerUpdatesSection(): void {
  registerSection({
    id: 'updates', title: () => t('updates.title'), icon: 'refresh', group: 'place', order: 35, scope: 'box',
    summary,
    // a note and Marked good disturb nothing; the page greys Install, Go back and Pin while a recording runs, with the reason
    safeDuringRecording: 'partly',
    keywords: ['update', 'upgrade', 'version', 'release', 'notes', 'go back', 'rollback', 'pin', 'apt', 'install', 'new version'],
    render: (c) => <UpdatesPage c={c} />,
  })
}
