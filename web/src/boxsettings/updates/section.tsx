import { t } from '../../i18n'
import { registerSection, type Ctx, type Summary } from '../registry'
import { lastUpdates } from './store'
import { UpdatesPage } from './UpdatesPage'

/**
 * Settings > Updates (ADR 0098, ADR 0056): looking for updates, the versions this box ran, a note on each, Marked good, and (in the next slices) installing,
 * going back and pinning. The same section on Linux, Windows and macOS. The list's line is what the page, or the status bar's version button, last read.
 */
function summary(c: Ctx): Summary {
  const i = lastUpdates()
  if (i?.local_build) return { text: t('updates.summary_local') }
  if (i?.install && i.install.phase !== 'ended') return { text: t('updates.summary_installing', { version: i.install.to ?? '' }) }
  if (i?.install?.result === 'went_back') return { text: t('updates.summary_went_back', { version: i.install.from ?? '' }) }
  if (i?.pin.on) return { text: t('updates.summary_pinned', { version: i.version }) }
  if (i?.state === 'available' && i.check.latest) return { text: t('updates.summary_available', { latest: i.check.latest }), tag: t('updates.tag_new') }
  if (i?.state === 'up_to_date') return { text: t('updates.summary_up_to_date', { version: i.version }) }
  return { text: t('updates.summary_running', { version: i?.version ?? c.status?.version ?? '' }) }
}

export function registerUpdatesSection(): void {
  registerSection({
    id: 'updates', title: () => t('updates.title'), icon: 'refresh', group: 'place', order: 35, scope: 'box',
    summary,
    // looking, a note and Marked good disturb nothing; the page greys Install, Go back and Pin while a recording runs, with the reason
    safeDuringRecording: 'partly',
    keywords: ['update', 'upgrade', 'version', 'release', 'notes', 'go back', 'rollback', 'pin', 'apt', 'install', 'new version'],
    render: (c) => <UpdatesPage c={c} />,
  })
}
