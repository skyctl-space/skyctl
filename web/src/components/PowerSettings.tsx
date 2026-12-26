import { api, Status } from '../api'
import { ErrorLine, Segmented, Switch, ToneIcon, useAction } from './ui'
import { t, rich } from '../i18n'
import { onDesktop, onMac } from '../platform'

type KeepAwake = 'recording' | 'always' | 'never'

/** What the machine reports about its power, in words, and the three choices that act on it. Shown only where there is something to show. */
export function PowerSettings({ status }: { status: Status | null }) {
  const { err, run } = useAction()
  const p = status?.power
  if (!p) return null
  const set = (patch: Record<string, unknown>) => run(() => api('PUT', '/power', patch))
  const b = p.battery
  const pi = p.pi
  const canSleep = p.can_sleep || p.has_lid
  const uvStop = p.settings.undervoltage_stop_s
  return (
    <div className="power">
      {pi && (
        <div role="group" aria-label={t('powersettings.power_supply')}>
          <p className="hint-text">
            {pi.undervoltage_now
              ? <><ToneIcon tone="warn" size={14} />{' '}{rich('powersettings.under_voltage_right_now_the')}</>
              : <><ToneIcon tone="ok" size={14} />{' '}{t('powersettings.the_supply_is_fine_now')}</>}
            {pi.input_v != null ? <>{' '}{rich('powersettings.input_input_v_v', { input_v: pi.input_v.toFixed(2) })}{p.lowest_input_v != null && p.lowest_input_v < pi.input_v - 0.05 ? <>{' '}{t('powersettings.lowest_seen_lowest_input_v', { lowest_input_v: p.lowest_input_v.toFixed(2) })}</> : null}.</> : null}
            {p.undervoltage_events > 0 ? <>{' '}{t('powersettings.undervoltage_events_under_voltage_episode', { undervoltage_events: p.undervoltage_events })}{p.undervoltage_events === 1 ? '' : 's'}{' '}{t('powersettings.since_skyctl_started')}</> : null}
            {pi.undervoltage_since_boot && p.undervoltage_events === 0 ? <>{' '}{t('powersettings.under_voltage_has_happened_since')}</> : null}
          </p>
          {pi.usb_max_current != null && (
            <p className="hint-text" data-testid="usb-current">
              {t('powersettings.usb_current_limit')}{' '}<b>{pi.usb_max_current ? t('powersettings.lifted_usb_max_current_enable') : 'default'}</b>.{' '}
              {pi.usb_max_current
                ? t('powersettings.the_usb_ports_may_draw')
                : t('powersettings.a_raspberry_pi_5_keeps')}
            </p>
          )}
          <Segmented<string> label={t('powersettings.if_the_supply_stays_too')} value={String(uvStop)} onChange={(v) => void set({ undervoltage_stop_s: parseFloat(v) })}
            options={[{ id: '0', label: t('powersettings.only_warn') }, { id: '10', label: t('powersettings.stop_after_10_s') }, { id: '60', label: t('powersettings.stop_after_60_s') }]} />
          <p className="hint-text">{t('powersettings.stopping_saves_what_was_recorded')}</p>
        </div>
      )}
      {b && (
        <div role="group" aria-label={t('powersettings.battery')}>
          <p className="hint-text">
            <ToneIcon tone={b.charging || b.on_ac ? 'ok' : b.percent <= 15 ? 'warn' : 'info'} size={14} />{' '}{rich('powersettings.battery_percent', { percent: Math.round(b.percent) })}{' '}{b.charging ? 'charging' : b.on_ac ? t('powersettings.on_the_mains') : 'discharging'}
            {b.minutes_left != null ? <>{t('powersettings.about')}{' '}{b.minutes_left >= 90 ? `${(b.minutes_left / 60).toFixed(1)} h` : t('powersettings.minutes_left_min', { minutes_left: Math.round(b.minutes_left) })}{' '}{t('powersettings.left')}</> : null}.
          </p>
          <Switch label={t('powersettings.stop_and_save_a_recording')} checked={p.settings.low_battery_stop} onChange={(v) => void set({ low_battery_stop: v })}
            hint={t('powersettings.at_low_battery_percent_while', { low_battery_percent: p.settings.low_battery_percent })} />
          {p.settings.low_battery_stop && (
            <>
              <Segmented<string> label={t('powersettings.stop_at')} value={String(p.settings.low_battery_percent)} onChange={(v) => void set({ low_battery_percent: parseFloat(v) })}
                options={['5', '10', '15'].map((x) => ({ id: x, label: `${x}%` }))} />
              <Switch label={t('powersettings.then_power_the_computer_off')} checked={p.settings.low_battery_poweroff} onChange={(v) => void set({ low_battery_poweroff: v })}
                hint={t('powersettings.after_20_seconds_once_the')} />
            </>
          )}
          {p.low_battery_action && <p className="hint-text" role="status">{p.low_battery_action === 'poweroff' ? t('powersettings.the_recording_was_stopped_and') : t('powersettings.the_recording_was_stopped_and_2')}</p>}
        </div>
      )}
      {onDesktop(status) && <p className="hint-text gate-why" role="note">{t(onMac(status) ? 'macos.battery' : 'windows.battery')}</p>}
      {canSleep && (
        <div role="group" aria-label={t('powersettings.keep_the_computer_awake')}>
          <Segmented<KeepAwake> label={t('powersettings.keep_the_computer_awake')} value={p.settings.keep_awake} onChange={(v) => void set({ keep_awake: v })}
            options={[{ id: 'recording', label: t('powersettings.while_recording_or_tracking') }, { id: 'always', label: t('powersettings.always_while_running') }, { id: 'never', label: t('powersettings.never') }]} />
          <p className="hint-text">
            {p.awake_held ? <><ToneIcon tone="ok" size={14} />{' '}{t('powersettings.the_computer_is_being_kept')}</> : t('powersettings.not_holding_the_computer_awake')}
            {p.awake_error ? <>{' '}{t('powersettings.awake_error_the_computer_may', { awake_error: p.awake_error })}</> : null}
          </p>
          <p className="hint-text">{t('powersettings.stops_the_computer_sleeping')}{p.has_lid ? t('powersettings.or_closing_the_lid_putting') : ''}{' '}{t('powersettings.in_the_middle_of_a')}</p>
        </div>
      )}
      <ErrorLine error={err} />
    </div>
  )
}
