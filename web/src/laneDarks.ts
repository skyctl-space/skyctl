import { useEffect, useState } from 'react'
import { api, reportError, Status } from './api'
import type { Library } from './components/CalibrationModal'
import { recordRequest, savedRecipe } from './recipe'
import { fmtNumber, t } from './i18n'
import type { ProfileId } from './profile'

/** One lane of a recording: what the recorder will ask of the library (ADR 0033; `POST /calibration/check` is the rule a burst uses). */
export interface LaneSpec { name: string | null; exposure_us: number; gain?: number | null; filter?: string | null }
export interface LanePickOf { file: string | null; match: string; differs: string[]; exposure_us?: number | null; gain?: number | null; temp_c?: number | null; written_utc?: string | null }
export interface LaneRow { /** null: the live view's own exposure */ name: string | null; exposure_us: number; gain: number | null; dark: LanePickOf; flat: LanePickOf }
export interface LaneList {
  rows: LaneRow[]
  /** The sensor temperature now. */
  temp: number | null
  /** The rows come from the recording that is running, not from the Record tab's recipe. */
  running: boolean
  recipe: 'prominence' | 'hdr'
}

export const APPLIED = ['exact', 'temperature', 'short']
/** A lane whose stacks would get no dark because none fits (a skipped one is the person's own choice). */
export const lacksDark = (r: LaneRow) => !APPLIED.includes(r.dark.match) && r.dark.match !== 'skipped'

export const msText = (us: number) => t('calline.value_ms', { ms: fmtNumber(us / 1000, { maximumSignificantDigits: 3 }) })
export const laneName = (n: string | null) => n ?? t('lanedarks.live_view')

/** The lanes of the running recording, or of the Record tab's recipe (plus the camera's own exposure when no lane has it); null without lanes. */
export function laneSpecs(status: Status | null, profile: ProfileId): { specs: LaneSpec[]; running: boolean; recipe: 'prominence' | 'hdr' } | null {
  const cam = status?.camera
  if (!cam) return null
  const running = status!.capture.lanes
  if (running?.length) return { specs: running.map((l) => ({ ...l })), running: true, recipe: running.length === 2 && running[1].name === 'prominence' ? 'prominence' : 'hdr' }
  const r = savedRecipe()
  // deep sky takes its darks at the plan's exposure, and a recipe with no lanes has one exposure: the camera's
  if (r.kind === 'plain' || profile === 'deep_sky' || status!.capture.state !== 'idle') return null
  const body = recordRequest(r, cam).body as { lanes?: LaneSpec[] }
  const specs = (body.lanes ?? []).filter((l) => l.exposure_us > 0).map((l) => ({ name: l.name, exposure_us: l.exposure_us, gain: l.gain ?? null, filter: l.filter ?? null }))
  if (!specs.length) return null
  const exp = cam.controls.find((c) => c.id === 'exposure_us')?.value
  const gain = cam.controls.find((c) => c.id === 'gain')?.value ?? null
  if (exp != null && !specs.some((l) => Math.abs(l.exposure_us - exp) <= 0.01 * Math.max(l.exposure_us, exp) && (l.gain ?? gain) === gain)) specs.push({ name: null as unknown as string, exposure_us: exp, gain: null, filter: null })
  return { specs, running: false, recipe: r.kind }
}

/** What the library gives each lane, read again when the lanes or the library change. */
export function useLaneList(status: Status | null, profile: ProfileId, lib: Library | null): LaneList | null {
  const spec = laneSpecs(status, profile)
  const key = spec ? JSON.stringify([spec.specs, spec.running]) : ''
  const [got, setGot] = useState<{ key: string; list: LaneList } | null>(null)
  useEffect(() => {
    if (!spec) return
    let on = true
    api<{ temp_c: number | null; lanes: LaneRow[] }>('POST', '/calibration/check', { lanes: spec.specs })
      .then((a) => on && setGot({ key, list: { rows: a.lanes, temp: a.temp_c, running: spec.running, recipe: spec.recipe } }))
      .catch((e) => reportError(e, t('calibrationmodal.reading_the_calibration_library')))
    return () => { on = false }
  }, [key, lib]) // eslint-disable-line react-hooks/exhaustive-deps
  // while a change of lanes is being read the earlier answer stays, so that the list does not blink
  return spec && got && got.list.running === spec.running ? got.list : null
}
