import { useEffect } from 'react'
import type { Status } from '../api'
import { noLongerFit } from '../calline'
import { useCalLine } from '../useCalLine'
import { setCalProblem, setPlanLaneProblem } from '../messages'
import { lacksDark, useLaneList } from '../laneDarks'
import { useLibrary } from './CalibrationModal'

/** Tells the status bar when a dark or flat that fitted stops fitting (nothing is drawn); never for a step that was only to do. */
export function CalSignal({ status }: { status: Status | null }) {
  const lib = useLibrary(status, !!status?.camera)
  const { steps, profile } = useCalLine(status, lib)
  const running = !!status?.capture.lanes
  const p = noLongerFit(running ? steps.filter((s) => s.kind !== 'dark') : steps)
  useEffect(() => { setCalProblem(p ? { kinds: p.kinds, words: p.words, sig: p.sig } : null) }, [p?.sig]) // eslint-disable-line react-hooks/exhaustive-deps
  // before Start: a lane of the Record tab's recipe with no dark (shown only on the Record tab, never a question at Start)
  const lanes = useLaneList(status, profile, lib)
  const lacking = lanes && !lanes.running ? lanes.rows.filter((r) => r.name !== null && lacksDark(r)).map((r) => r.name as string) : []
  const sig = lacking.join('|')
  useEffect(() => { setPlanLaneProblem(lacking.length ? { names: lacking, sig } : null) }, [sig]) // eslint-disable-line react-hooks/exhaustive-deps
  return null
}
