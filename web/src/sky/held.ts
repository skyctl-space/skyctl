import type { Status } from '../api'

/**
 * New sky questions wait only for a high-rate video recording (ADR 0072, addendum): never for a single frame, darks, flats, a plan run, a
 * recording in Still mode, or a Video recording with exposures of a second or more. The server decides (`skyapi::recording`); this is the same
 * rule for what the page says.
 */
export function skyHeld(status: Status | null | undefined): boolean {
  if (!status || (status.capture.state !== 'sequence' && status.capture.state !== 'bursts')) return false
  if (status.filter_plan?.phase === 'running' || status.camera?.manual_exposure) return false
  return !status.camera?.controls.some((c) => c.id === 'exposure_us' && c.value >= 1_000_000)
}
