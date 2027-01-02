/**
 * The More rows that moved to Settings (ADR 0056) and the section that now holds each. An old id (a notice's action, a remembered `ui.more_open`, a link from
 * an earlier version) is forwarded here and never an error. `guides` has no section: the ? in the header opens the guides.
 */
export const MOVED_TO_SETTINGS: Record<string, string> = {
  site: 'site', storage: 'storage', power: 'power', advanced: 'advanced', buffer: 'advanced', startup: 'advanced',
  foldernames: 'help', sessionlog: 'help', diagnostics: 'help', about: 'help', language: 'language', security: 'security',
}
/** Ids that More used to have and no longer has anywhere (`display` is a card on the picture). */
export const GONE_FROM_MORE = ['guides', 'display']
/** Settings sections that were merged into another (2026-12-29: Power outputs joined Power, which was Power and computer): a link to the old id opens the new one. */
export const RENAMED_SECTIONS: Record<string, string> = { 'power-outputs': 'power', 'power-and-computer': 'power' }
