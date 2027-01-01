import type { Status } from '../api'
import { fmtNumber, t } from '../i18n'

/**
 * Where true north is compared with a hand compass, from the World Magnetic Model the box computes for the site (`status.site.magnetic_declination_deg`,
 * degrees, magnetic north east of true north positive). Information for a first rough polar alignment; it never moves anything. Nothing is shown before
 * the site is saved or outside the model's years.
 */
export function MagneticNote({ status, testId }: { status: Status | null; testId?: string }) {
  const d = status?.site?.magnetic_declination_deg
  if (d == null) return null
  const deg = fmtNumber(Math.abs(d), { minimumFractionDigits: 1, maximumFractionDigits: 1 })
  const text = Math.abs(d) < 0.05 ? t('site.magnetic_zero') : d > 0 ? t('site.magnetic_west', { deg }) : t('site.magnetic_east', { deg })
  return <p className="hint-text" role="note" data-testid={testId ?? 'magnetic-note'}>{text}</p>
}
