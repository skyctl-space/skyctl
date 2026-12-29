import { useCallback, useEffect, useRef, useState } from 'react'
import { api, reportError } from '../api'
import { t } from '../i18n'
import type { Device, DevicesAnswer, Job, TransferAnswer, TransferStatus } from './types'

/** Every storage device, read again every few seconds while the screen is open. A late answer keeps the last one on the screen (the drives are busy during a recording). */
export function useDevices(poll = 4000) {
  const [data, setData] = useState<DevicesAnswer | null>(null)
  const ok = useRef(0)
  const failures = useRef(0)
  const load = useCallback(() => api<DevicesAnswer>('GET', '/storage/devices').then((d) => { ok.current = Date.now(); failures.current = 0; setData(d); return d }).catch((e) => {
    failures.current += 1
    if (!ok.current || failures.current >= 5) reportError(e, t('fm.reading_the_places'))
    return null
  }), [])
  useEffect(() => {
    load()
    const id = window.setInterval(load, poll)
    return () => window.clearInterval(id)
  }, [load, poll])
  return { devices: data?.devices ?? null, stale: !!data?.stale, age: data?.age_s ?? 0, load }
}

/** The full job behind `status.transfer`: asked every 1.5 s while it is the person's business, once after it ended. */
export function useJob(st: TransferStatus | null | undefined) {
  const [job, setJob] = useState<Job | null>(null)
  const id = st?.id
  const state = st?.state
  const load = useCallback(() => api<TransferAnswer>('GET', '/transfer').then((a) => {
    setJob(a.job && (!id || a.job.id === id) ? a.job : a.last.find((j) => j.id === id) ?? a.job ?? null)
  }).catch(() => { /* the next turn asks again */ }), [id])
  useEffect(() => {
    if (!id) { setJob(null); return }
    load()
    if (state !== 'running' && state !== 'paused') return
    const i = window.setInterval(load, 1500)
    return () => window.clearInterval(i)
  }, [id, state, load])
  return { job: id ? job : null, load }
}

/** Drives this page ejected: kept for the visit so that a card says EJECTED until the drive comes back (the server no longer lists it). */
export interface Ejected { id: string; label: string; at: number; device: Device }
const KEY = 'rf-fm-ejected'
export function readEjected(): Ejected[] {
  try { return JSON.parse(sessionStorage.getItem(KEY) ?? '[]') as Ejected[] } catch { return [] }
}
export function rememberEjected(d: Device) {
  const list = readEjected().filter((e) => e.id !== d.id)
  list.push({ id: d.id, label: d.label, at: Math.floor(Date.now() / 1000), device: d })
  sessionStorage.setItem(KEY, JSON.stringify(list))
}
export function forgetEjected(ids: string[]) {
  const list = readEjected().filter((e) => !ids.includes(e.id))
  sessionStorage.setItem(KEY, JSON.stringify(list))
}
