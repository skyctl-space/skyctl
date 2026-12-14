import { useRef } from 'react'
import { Status } from './api'
import { t } from './i18n'

/**
 * What the guiding looks like on screen. While the target is held (guiding on, target found) it is one steady state, `holding`, with the error as a
 * number beside it. A warning appears only for a real condition: the target is lost, the guider is dead reckoning or paused, or the error has
 * stayed above the limit for OFF_TARGET_S. Not a word that follows the error from second to second.
 */
export type HoldState = 'idle' | 'holding' | 'off_target' | 'dead_reckoning' | 'paused' | 'lost'
export interface Hold { state: HoldState; guiding: boolean; errorPx: number | null; limitPx: number; ok: boolean; warn: boolean; bad: boolean; reason: string }

/** How long the error has to stay beyond the limit before it is called off target (the guider needs a while to pull in after a slew). */
export const OFF_TARGET_S = 30

/**
 * The error beyond which the target counts as off, relative to what is followed: about the target's radius (a planet 30 px across is off at 15 px, the Sun
 * at a few hundred), at least 15 px, and never more than a tenth of the frame. It is left again at 60 % of that, so an error hovering at the limit does not flicker.
 */
export function offLimit(status: Status | null | undefined): number {
  const radius = status?.tracking?.radius ?? status?.sun?.radius ?? 0
  const frame = Math.min(status?.camera?.width ?? 0, status?.camera?.height ?? 0)
  const cap = frame > 0 ? frame * 0.1 : 200
  return Math.max(15, Math.min(radius > 0 ? radius : cap, cap))
}

/** The hold state for the screen. Keeps a little memory between renders (the hysteresis and the time spent off target), so call it once per component. */
export function useHold(status: Status | null | undefined): Hold {
  const over = useRef(false)
  const since = useRef<number | null>(null)
  const g = status?.guiding
  const guiding = g?.state === 'guiding'
  const errorPx = g?.error_px ?? null
  const limitPx = offLimit(status)
  if (!guiding || errorPx == null) { over.current = false } else if (over.current) { if (errorPx < limitPx * 0.6) over.current = false } else if (errorPx > limitPx) over.current = true
  if (over.current) { if (since.current == null) since.current = Date.now() } else since.current = null
  const offLong = since.current != null && Date.now() - since.current > OFF_TARGET_S * 1000
  let state: HoldState = 'idle'
  let reason = ''
  if (guiding) {
    if (status?.tracking?.lost && g?.dead_reckoning) { state = 'dead_reckoning'; reason = t('hold.the_target_is_out_of') }
    else if (status?.tracking?.lost) { state = 'lost'; reason = t('hold.the_target_is_lost') }
    else if (g?.held) { state = 'paused'; reason = t('hold.guiding_is_paused_until_the') }
    else if (offLong) { state = 'off_target'; reason = t('hold.off_target_by_errorpx_px', { errorPx: errorPx?.toFixed(0), OFF_TARGET_S }) }
    else { state = 'holding'; reason = t('hold.holding_the_target') }
  }
  return { state, guiding, errorPx, limitPx, ok: state === 'holding', warn: state === 'off_target' || state === 'dead_reckoning' || state === 'paused', bad: state === 'lost', reason }
}
