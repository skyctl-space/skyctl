// What Review reads: the plan's targets with their light across nights (`/api/plans/{id}/progress`) and the frames of the chosen night's runs
// (`/api/run/{id}/frames`). Nothing here changes a file: the one write is *Put back*, a mark in the run's own list.
import { useCallback, useEffect, useState } from 'react'
import { api, type Status } from '../../api'
import { t as tr } from '../../i18n'
import type { PlanDoc, PlanTargetDoc } from '../plan/api'
import { baseId } from '../mosaic/model'
import { activeBlocks } from '../capture/model'

export interface Frame {
  n: number; file: string; node: string; filter: string; t: string | null; exposure_s: number | null; temp_c: number | null
  hfr_px: number | null; stars: number; size: number | null
  left_out: { reason: 'no_stars' | 'few_stars' | 'large_stars' } | null; put_back: boolean
  panel_id?: string; panel?: string
}
export interface RunTarget { id: string; object_id: string | null; name: string | null }
export interface NightFrame extends Frame { runId: string; objectId: string | null }
/** Seconds of light per filter (`""`: no filter). */
export type Light = Record<string, number>
export interface TargetProgress { id: string; object_id: string; name: string; goal_h: Record<string, number>; panels?: { id: string; label: string; enabled: boolean; kept_s: Light; done: boolean }[]; nights: { run_id: string; started: string; kept_s: Light }[] }

/** The night a moment belongs to: the local date of the evening it began on (noon to noon). */
export function nightOf(ms: number): string {
  const d = new Date(ms - 12 * 3600_000)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}

// the three cards ask the same questions at the same moment: they share one request
const recent = new Map<string, { at: number; p: Promise<unknown> }>()
function shared<T>(path: string): Promise<T> {
  const hit = recent.get(path)
  if (hit && Date.now() - hit.at < 1000) return hit.p as Promise<T>
  const p = api<T>('GET', path)
  recent.set(path, { at: Date.now(), p })
  p.catch(() => recent.delete(path))
  return p
}
/** After a write the next reading is a new one. */
export const forget = () => recent.clear()

/** A length of light in words. */
export const span = (s: number) => (s >= 3600 ? tr('deepsky.review.hm', { h: Math.floor(s / 3600), m: Math.floor((s % 3600) / 60) }) : s >= 60 ? tr('deepsky.review.m', { m: Math.round(s / 60) }) : tr('deepsky.review.seconds', { value: Math.round(s) }))

const sum = (into: Light, more: Light) => { for (const [f, s] of Object.entries(more)) into[f] = (into[f] ?? 0) + s; return into }
export const totalOf = (l: Light) => Object.values(l).reduce((a, b) => a + b, 0)

export function useProgress(planId: string | null, changed: string): TargetProgress[] {
  const [targets, setTargets] = useState<TargetProgress[]>([])
  useEffect(() => {
    if (!planId) { setTargets([]); return }
    let alive = true
    shared<{ targets: TargetProgress[] }>(`/plans/${encodeURIComponent(planId)}/progress`).then((r) => { if (alive) setTargets(r.targets) }).catch(() => {})
    return () => { alive = false }
  }, [planId, changed])
  return targets
}

export interface Run { id: string; night: string }

/** Every run this page knows of: those that left light on a plan target, the plan run on the status and the last hand run. */
export function runsOf(progress: TargetProgress[], status: Status | null): Run[] {
  const out = new Map<string, string>()
  for (const t of progress) for (const n of t.nights) {
    const ms = Date.parse(n.started)
    if (Number.isFinite(ms)) out.set(n.run_id, nightOf(ms))
  }
  for (const r of [status?.plan_run, status?.hand_run]) if (r?.run_id && r.started_unix) out.set(r.run_id, nightOf(r.started_unix * 1000))
  return [...out].map(([id, night]) => ({ id, night })).sort((a, b) => a.night.localeCompare(b.night) || a.id.localeCompare(b.id))
}

interface Answer { run_id: string; targets: RunTarget[]; frames: Frame[]; pending: number }

/** The frames of these runs, in the order taken; asked again while the box is still measuring, when a frame is counted and after `reload`. */
export function useNightFrames(runIds: string[], changed: string): { frames: NightFrame[]; pending: number; reload: () => void } {
  const key = runIds.join('|')
  const [got, setGot] = useState<{ key: string; frames: NightFrame[]; pending: number }>({ key: '', frames: [], pending: 0 })
  const [again, setAgain] = useState(0)
  useEffect(() => {
    let alive = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const load = async () => {
      const answers = await Promise.all(key.split('|').filter(Boolean).map((id) => shared<Answer>(`/run/${encodeURIComponent(id)}/frames`).catch(() => null)))
      if (!alive) return
      const frames: NightFrame[] = []
      let pending = 0
      for (const a of answers) {
        if (!a) continue
        pending += a.pending
        const object = new Map((a.targets ?? []).map((x) => [x.id, x.object_id]))
        for (const f of a.frames) frames.push({ ...f, runId: a.run_id, objectId: object.get(f.node.split('.')[0]) ?? null })
      }
      setGot({ key, frames, pending })
      if (pending > 0) timer = setTimeout(load, 2000)
    }
    void load()
    return () => { alive = false; if (timer) clearTimeout(timer) }
  }, [key, changed, again])
  const reload = useCallback(() => setAgain((n) => n + 1), [])
  // another night's frames are never shown under this one while its own are on the way
  return { frames: got.key === key ? got.frames : [], pending: got.key === key ? got.pending : 0, reload }
}

export function keptLight(frames: NightFrame[]): Light {
  return frames.reduce<Light>((a, f) => (f.left_out || f.exposure_s == null ? a : sum(a, { [f.filter]: f.exposure_s })), {})
}

export function plannedLight(t: PlanTargetDoc | undefined): Light {
  if (!t) return {}
  return activeBlocks(t).reduce<Light>((a, b) => sum(a, { [b.filter ?? '']: b.count * b.exposure_s * (t.rounds ?? 1) }), {})
}

/** The kept frame with the smallest stars (then the most of them). */
export function bestOf(frames: NightFrame[]): NightFrame | null {
  const good = frames.filter((f) => !f.left_out && f.hfr_px != null)
  return good.reduce<NightFrame | null>((best, f) => (!best || f.hfr_px! < best.hfr_px! || (f.hfr_px === best.hfr_px && f.stars > best.stars) ? f : best), null)
}

/** The strip under the plot: the first, one from the middle, the best, up to two left out and the latest, each once, in the order taken. */
export function stripOf(frames: NightFrame[]): NightFrame[] {
  const out = [frames[0], frames[Math.floor((frames.length - 1) / 2)], bestOf(frames), ...frames.filter((f) => f.left_out).slice(0, 2), frames[frames.length - 1]]
  const pick = new Set(out.filter((f): f is NightFrame => !!f))
  return frames.filter((f) => pick.has(f))
}

export const keyOf = (f: NightFrame) => `${f.runId}/${f.n}`
export const thumbUrl = (f: NightFrame, large?: boolean) => `/api/run/${encodeURIComponent(f.runId)}/frames/${f.n}/thumb.jpg${large ? '?size=large' : ''}`

/** The folders of the drive these frames are in (what *Download the night* puts in one .tar). */
export const foldersOf = (frames: NightFrame[]) => [...new Set(frames.map((f) => f.file.split('/').slice(0, -1).join('/')).filter(Boolean))]

export type TargetState = 'planned' | 'running' | 'waiting' | 'done'
export function targetState(doc: PlanDoc, t: PlanTargetDoc, status: Status | null, keptFrames: number, plannedFrames: number): TargetState {
  const r = status?.plan_run
  if (r && r.plan_id === doc.id && !['done', 'ended', 'stopped', 'failed'].includes(r.state)) {
    const now = r.target_id ? baseId(r.target_id) : null
    if (now === t.id) return 'running'
    const at = doc.form.targets.findIndex((x) => x.id === t.id), cur = doc.form.targets.findIndex((x) => x.id === now)
    return cur >= 0 && at < cur ? 'done' : 'waiting'
  }
  return keptFrames > 0 && keptFrames >= plannedFrames ? 'done' : 'planned'
}
