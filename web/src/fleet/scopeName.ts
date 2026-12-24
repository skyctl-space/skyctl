// With several boxes, a confirmation says which one it acts on (ADR 0093): a wrong-scope action is the worst mis-tap. With the fleet off this is
// null and every confirmation is as it was.
import { t } from '../i18n'

let name: string | null = null
export function setScopeName(n: string | null): void { name = n }
export const scopeName = (): string | null => name
/** A confirm button's words: "Park" alone, or "Park C11" with the fleet on. */
export const named = (action: string): string => (name ? t('fleet.action_named', { action, name }) : action)
