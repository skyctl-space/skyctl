import { useCallback, useEffect, useState } from 'react'
import { api } from '../../api'

export type Antenna = { options: string[]; choice: string | null; default: string | null; pending_restart: boolean; can_set: boolean }
export type ComputerLock = 'recording' | 'slewing' | 'guiding' | 'flip' | 'run'
/** `GET /api/computer` (computer.rs): what the box is. A null is something the system does not say. */
export interface ComputerFacts {
  model: string | null
  box_id: string | null
  verified_on_hardware: boolean | null
  memory_mb: number | null
  is_pi: boolean
  usb3: 'ok' | 'no_firmware' | 'not_working' | null
  wifi_radio: 'ok' | 'not_working' | null
  bluetooth: 'on' | 'off' | null
  antenna: Antenna | null
  temperature_c: number | null
  nightbase: string | null
  skyctl_os: string | null
  kernel: string | null
  debian: string | null
  uptime_s: number | null
  actions: { restart: boolean; shutdown: boolean; reason: 'no_permission' | 'not_here' | null; locked: ComputerLock | null; ports_on: number; has_ports: boolean }
  simulated: boolean
}

/** The facts, read again every few seconds while a page that shows them is open (a lock comes and goes with the telescope). */
export function useComputer(every = 5000): { facts: ComputerFacts | null; reload: () => Promise<void>; set: (f: ComputerFacts) => void } {
  const [facts, set] = useState<ComputerFacts | null>(null)
  const reload = useCallback(() => api<ComputerFacts>('GET', '/computer').then(set).catch(() => undefined), [])
  useEffect(() => {
    void reload()
    const id = window.setInterval(() => void reload(), every)
    return () => window.clearInterval(id)
  }, [reload, every])
  return { facts, reload, set }
}
