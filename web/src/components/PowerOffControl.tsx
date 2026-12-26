import { api, Status } from '../api'
import { ErrorLine, Switch, useAction } from './ui'
import { t } from '../i18n'
import { onDesktop, onMac } from '../platform'

/**
 * What happens when a recording finishes by itself (a set number of repeats or cycles, or a limit), asked for here and armed for that one recording:
 * the camera's cooler is switched off, and/or the Pi is powered off. A power-off sends
 * the mount home first, waits for the mount and the stacking, then counts down 60 s and can be cancelled. Never after a stop or a failure.
 * The mount going home is the first of them and sits here with the others (it used to be inside Advanced): one place for what happens at the end.
 */
export function PowerOffControl({ status, home, setHome, running, until }: { status: Status | null; home: boolean; setHome: (on: boolean) => void; /** the recording runs until Stop: it never finishes by itself */ until?: boolean; /** a recording is running: the mount switch shows what it started with and cannot change */ running?: boolean }) {
  const { err, run } = useAction()
  const po = status?.power_off
  const available = !!status?.power_off_available
  const cooler = status?.camera?.cooler
  const hasCooler = !!cooler?.available
  const never = until ? t('untilstop.never_finishes') : null
  const why = !available ? t(onDesktop(status) ? (onMac(status) ? 'macos.power_off' : 'windows.power_off') : 'poweroffcontrol.powering_the_pi_off_needs') : null
  return (
    <div className="poweroff" role="group" aria-label={t('poweroffcontrol.when_the_recording_finishes_by')}>
      <h3 className={running ? 'grp' : 'sr-only'}>{t('poweroffcontrol.when_the_recording_finishes_by')}</h3>
      <Switch label={t('poweroffcontrol.send_the_mount_home')} checked={!until && (running ? !!status?.capture.home_when_done || !!po : home || !!po)} disabled={!status?.mount || !!po || !!running || !!until} describedBy={never ? 'until-never' : undefined} onChange={setHome}
        hint={running ? t('poweroffcontrol.fixed_when_started') : !status?.mount ? t('poweroffcontrol.connect_the_mount_first_aim') : po ? t('poweroffcontrol.the_pi_powers_off_after') : t('poweroffcontrol.guiding_stops_and_the_mount')} />
      {hasCooler && (
        <Switch label={t('poweroffcontrol.switch_the_camera_s_cooler')} checked={!!status?.cooler_off_when_done} disabled={!!until} describedBy={never ? 'until-never' : undefined}
          onChange={(on) => run(() => api('PUT', '/cooler-off-when-done', { enabled: on }))}
          hint={t('poweroffcontrol.the_cooler_is_switched_off')} />
      )}
      <Switch label={t('poweroffcontrol.power_off_the_pi_when')} checked={!!po} disabled={!available || (!!until && !po)} describedBy={never ? 'until-never' : why ? 'poweroff-why' : undefined}
        onChange={(on) => run(() => api('PUT', '/power-off-when-done', { enabled: on }))}
        hint={t('poweroffcontrol.when_a_recording_with_a', { hasCooler: hasCooler ? t('poweroffcontrol.a_cooler_that_is_on') : '' })} />
      {never && <p className="gate-why hint-text" id="until-never" role="note">{never}</p>}
      {why && <p className="gate-why hint-text" id="poweroff-why" role="note">{why}</p>}
      {po && <p role="status" aria-live="polite"><b>{po.phase === 'countdown' ? t('poweroffcontrol.power_off_in_seconds_left', { seconds_left: po.seconds_left }) : po.phase === 'armed' ? t('poweroffcontrol.armed') : t('poweroffcontrol.waiting_to_power_off')}</b> · {po.message}</p>}
      <ErrorLine error={err} />
    </div>
  )
}
