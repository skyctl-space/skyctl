import { t } from '../../i18n'

/** "1 h 15", "45 min". */
export function hours(seconds: number): string {
  const m = Math.round(seconds / 60)
  return m >= 60 ? t('targets.h_min', { h: String(Math.floor(m / 60)), m: String(m % 60).padStart(2, '0') }) : t('targets.min', { m: String(m) })
}
