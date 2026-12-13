import { api, Status } from '../api'
import { ErrorLine, Switch, useAction } from './ui'

/**
 * What happens when a recording finishes by itself (a set number of repeats or cycles, or a limit), asked for here and armed for that one recording:
 * the camera's cooler is switched off, and/or the Pi is powered off. A power-off sends
 * the mount home first, waits for the mount and the stacking, then counts down 60 s and can be cancelled. Never after a stop or a failure.
 * The mount going home is the first of them and sits here with the others (it used to be inside Advanced): one place for what happens at the end.
 */
export function PowerOffControl({ status, home, setHome }: { status: Status | null; home: boolean; setHome: (on: boolean) => void }) {
  const { err, run } = useAction()
  const po = status?.power_off
  const available = !!status?.power_off_available
  const cooler = status?.camera?.cooler
  const hasCooler = !!cooler?.available
  const why = !available ? "Powering the Pi off needs the permission the package installs (a polkit rule): it is not there. Reinstall the package." : null
  return (
    <div className="poweroff" role="group" aria-label="When the recording finishes by itself">
      <h3 className="rec-end-title">When the recording finishes by itself</h3>
      <Switch label="Send the mount home when the recording finishes" checked={home || !!po} disabled={!status?.mount || !!po} onChange={setHome}
        hint={!status?.mount ? 'Connect the mount first (Aim tab).' : po ? 'The Pi powers off after the mount is home, so this stays on while that is armed.' : 'Guiding stops and the mount slews to its home position, which suits an unattended plan. Not when you press Stop or the recording fails.'} />
      {hasCooler && (
        <Switch label="Switch the camera's cooler off when the recording finishes by itself" checked={!!status?.cooler_off_when_done}
          onChange={(on) => run(() => api('PUT', '/cooler-off-when-done', { enabled: on }))}
          hint="The cooler is switched off at once. The Pi stays on. Not when you press Stop or the recording fails." />
      )}
      <Switch label="Power off the Pi when the recording finishes by itself" checked={!!po} disabled={!available} describedBy={why ? 'poweroff-why' : undefined}
        onChange={(on) => run(() => api('PUT', '/power-off-when-done', { enabled: on }))}
        hint={`When a recording with a set number of repeats, cycles, frames or time finishes: the mount goes home${hasCooler ? ', a cooler that is on is switched off' : ''}, the stacking finishes, a 60 second countdown (switch this off to cancel) and the Pi powers off. Not when you press Stop or the recording fails. The Pi cannot be switched on again from here: use its power button.`} />
      {why && <p className="gate-why hint-text" id="poweroff-why" role="note">{why}</p>}
      {po && <p role="status" aria-live="polite"><b>{po.phase === 'countdown' ? `Power off in ${po.seconds_left} s` : po.phase === 'armed' ? 'Armed' : 'Waiting to power off'}</b> · {po.message}</p>}
      <ErrorLine error={err} />
    </div>
  )
}
