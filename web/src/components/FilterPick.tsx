import { Status } from '../api'
import { Field } from './ui'
import { t } from '../i18n'

/**
 * The filter of a recording or of one lane: one of the filters of the connected wheel, or "no change" (the wheel is left where it is). With no
 * wheel it is greyed with the reason written under it, never hidden (ADR 0021). The wheel is turned to the filter and read back before the
 * first frame of the recording or lane (ADR 0042).
 */
export function FilterPick({ status, label, value, onChange, deepSky }: { status: Status | null; label: string; value: string; onChange: (v: string) => void; deepSky?: boolean }) {
  const w = status?.filter_wheel ?? null
  const known = !!w && w.filters.includes(value)
  const why = !w
    ? value
      ? t(deepSky ? 'filterpick.no_wheel_deepsky' : 'filterpick.no_filter_wheel_is_connected', { value })
      : t(deepSky ? 'filterpick.no_wheel_deepsky_2' : 'filterpick.no_filter_wheel_is_connected_2')
    : value && !known
      ? t('filterpick.value_is_not_a_filter', { value })
      : w.stuck
        ? t('filterpick.the_wheel_has_not_said')
        : value
          ? t('filterpick.the_wheel_turns_to_it')
          : t('filterpick.the_wheel_stays_where_it')
  return (
    <Field label={label} hint={<span role="note">{why}</span>}>
      {(id) => (
        <select id={id} value={value} disabled={!w && !value} onChange={(e) => onChange(e.target.value)}>
          <option value="">{t('filterpick.no_change')}{w?.filter ? t('filterpick.now_filter', { filter: w.filter }) : ''}</option>
          {w?.filters.map((f, i) => <option key={i} value={f}>{f}</option>)}
          {value && !known && <option value={value}>{value} ({w ? t('filterpick.not_in_this_wheel') : t('filterpick.no_wheel_connected')})</option>}
        </select>
      )}
    </Field>
  )
}
