import { useEffect, useState } from 'react'
import { useSharedSetting } from '../settings'
import { t } from '../i18n'

/**
 * Simulated equipment (`[simulator]` in a list of cameras, a mount, a focuser, a filter wheel, a rotator, a guide camera) is for trying the screen, and a box
 * with real gear has no use for it in its dropdowns: hidden unless the person ticks "Show simulators". One setting for the whole box (`ui.show_simulators`,
 * kept on the box with the other display settings, so the phone and the laptop agree), shared by every picker. A simulator that is connected or selected
 * stays in its list, so nothing vanishes under the person.
 */
export const SHOW_SIMULATORS = 'ui.show_simulators'

export function useShowSimulators(): [boolean, (v: boolean) => void] {
  return useSharedSetting<boolean>(SHOW_SIMULATORS, false)
}

export const isSimulator = (driver: string): boolean => driver === 'simulator'

/** The key a picker's option has (`driver|id`). */
export const deviceKey = (d: { driver: string; id: string }): string => `${d.driver}|${d.id}`

/** What a picker lists: everything with the box ticked, else no simulator except the ones named in `keep` (keys: the selected one, the connected one). */
export function visibleDevices<T extends { driver: string; id: string }>(list: T[], show: boolean, keep: (string | null | undefined)[] = []): T[] {
  return show ? list : list.filter((d) => !isSimulator(d.driver) || keep.includes(deviceKey(d)))
}

/** The first choice of a list: a real device before a simulator, and a simulator only while simulators are shown. */
export function firstChoice<T extends { driver: string; id: string }>(list: T[], show: boolean): string {
  const pool = show ? list : list.filter((d) => !isSimulator(d.driver))
  const d = pool.find((x) => !isSimulator(x.driver)) ?? pool[0]
  return d ? deviceKey(d) : ''
}

/** The box beside a picker. */
export function ShowSimulators({ id }: { id: string }) {
  const [show, setShow] = useShowSimulators()
  return (
    <label className="sim-tick" htmlFor={id}>
      <input id={id} type="checkbox" data-testid="show-simulators" checked={show} onChange={(e) => setShow(e.target.checked)} />
      <span>{t('simulators.show')}</span>
    </label>
  )
}

/**
 * The state of one picker: the list it was given, what is selected and what the select shows. The selection is a real device first; while simulators are
 * hidden a simulator is never chosen for the person, and one that was chosen (or is `connected`) stays listed.
 */
export function useDevicePicker<T extends { driver: string; id: string }>(list: T[], connected?: string | null) {
  const [show] = useShowSimulators()
  const [sel, setSel] = useState('')
  useEffect(() => {
    if (!sel || !list.some((d) => deviceKey(d) === sel)) setSel(firstChoice(list, show))
  }, [list, show, sel])
  return { sel, setSel, show, visible: visibleDevices(list, show, [sel, connected]) }
}
