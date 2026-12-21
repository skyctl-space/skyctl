import { useEffect } from 'react'
import type { Status } from '../api'
import { noLongerFit } from '../calline'
import { useCalLine } from '../useCalLine'
import { setCalProblem } from '../messages'
import { useLibrary } from './CalibrationModal'

/** Tells the status bar when a dark or flat that fitted stops fitting (nothing is drawn); never for a step that was only to do. */
export function CalSignal({ status }: { status: Status | null }) {
  const lib = useLibrary(status, !!status?.camera)
  const { steps } = useCalLine(status, lib)
  const p = noLongerFit(steps)
  useEffect(() => { setCalProblem(p ? { kinds: p.kinds, words: p.words, sig: p.sig } : null) }, [p?.sig]) // eslint-disable-line react-hooks/exhaustive-deps
  return null
}
