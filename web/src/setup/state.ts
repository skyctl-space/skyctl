import { useSyncExternalStore } from 'react'
import type { Status } from '../api'

/**
 * Whether the first-run wizard is on screen. The setup STATE is on the box (`status.setup.step`, resumable from any device); this is only what this
 * phone did with it: "Not now" (kept per box in localStorage, so a reload does not ask again) and "Run setup again" / "Finish setup" (open it now).
 */
const KEY = 'sk-setup-dismissed'
const listeners = new Set<() => void>()
let version = 0
let again = false // opened by hand (Run setup again, Finish setup): shown whatever the box says
const emit = () => { version++; listeners.forEach((f) => f()) }

export const dismissedFor = (boxId: string | undefined): boolean => {
  try { return !!boxId && localStorage.getItem(KEY) === boxId } catch { return false }
}

export function dismissWizard(boxId: string | undefined): void {
  again = false
  finished = false
  try { if (boxId) localStorage.setItem(KEY, boxId) } catch { /* not kept: it asks again after a reload */ }
  emit()
}

/** Opens the wizard now: Finish setup (a box not done) or Run setup again (a box that is). */
export function openWizard(): void {
  again = true
  try { localStorage.removeItem(KEY) } catch { /* nothing kept */ }
  emit()
}

/** The last screen ("You are done") is up: the box already says `done`, and the sheet stays until the person closes it. */
let finished = false
export function setFinished(on: boolean): void { finished = on; if (!on) again = false; emit() }
export const openedByHand = () => again
export const isFinished = () => finished

/** A snapshot that changes whenever the state does. */
export function useWizardState(): number {
  return useSyncExternalStore((f) => { listeners.add(f); return () => { listeners.delete(f) } }, () => version)
}

/** Is the wizard on screen? While the box has not finished its setup and this phone has not said "Not now"; by hand at any time; and on its last screen. */
export function wizardOpen(status: Status | null): boolean {
  const step = status?.setup?.step
  return finished || again || (!!step && step !== 'done' && !dismissedFor(status?.box?.id))
}

export function useWizardOpen(status: Status | null): boolean {
  useWizardState()
  return wizardOpen(status)
}
