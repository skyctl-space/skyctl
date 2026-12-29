// rustflare-legacy:file (the drive folder from before the rename stays in use, so the page names it)
// What the server (ADR 0096) sends for the file manager's storage devices and for a copy or move between them.

export interface Device {
  /** The filesystem UUID (or `path:<folder>:<dev>` for a folder of the computer's own disk): the identity, never the mount point. */
  id: string
  label: string
  kind: 'internal' | 'sd_card' | 'usb' | 'fixed'
  fstype: string | null
  total: number | null
  free: number | null
  read_only: boolean
  problem: string | null
  capture: boolean
  folder: 'skyctl' | 'rustflare' | null
  folder_used: number | null
  max_file_bytes: number | null
  link_mbps: number | null
  removable: boolean
  in_use_by: ('recording' | 'stacker' | 'download' | 'transfer')[]
  identity: { uuid: string | null; size: number | null; usb_serial: string | null }
  duplicate_id: boolean
  reserve_bytes: number
  cluster: number
}
export interface DevicesAnswer { devices: Device[]; stale?: boolean; age_s?: number }

export interface PlanCheck { key: string; level: 'ok' | 'warn' | 'block'; params: Record<string, string>; text: string }
export interface PlanUnit { name: string; kind: string; files: number; bytes: number; keep_source: boolean }
export interface PlanRefusal { path: string; reason_key: string; params?: Record<string, string> }
export interface Plan {
  token: string; op: 'copy' | 'move'; units: PlanUnit[]; files: number; bytes: number; needed_bytes: number; free: number; free_after: number
  reserve_bytes: number; lands_in: string; skipped: { path: string; reason_key: string }[]; refused: PlanRefusal[]; checks: PlanCheck[]
  estimate_s: number; can_start: boolean; from: { device: string; label: string }; to: { device: string; label: string }
}

export type JobStateWord = 'running' | 'paused' | 'interrupted' | 'done' | 'done_with_problems' | 'cancelled' | 'failed'
export type ReasonKey = 'recording' | 'device_gone' | 'read_only' | 'full' | 'restart' | 'identity_changed'
/** `status.transfer`: the small object of the job line and the status bar. */
export interface TransferStatus {
  id: string; op: 'copy' | 'move'; state: JobStateWord; reason_key: ReasonKey | null; reason_label: string | null
  from_label: string; to_label: string; bytes_done: number; bytes_total: number; files_checked: number; files_total: number
  rate_bytes_s: number; eta_s: number | null
}
export interface JobUnit {
  name: string; kind: string; state: 'waiting' | 'copying' | 'checked' | 'moved' | 'refused' | 'failed'
  files: number; bytes: number; file_state: 'copying' | 'flushing' | 'checking' | null; file_percent: number | null; keep_source: boolean
}
export interface Job extends TransferStatus {
  error: string | null; started_unix: number; ended_unix: number | null; record: string | null; problems: number
  skipped: { path: string; reason_key: string }[]; repointed: { pins: number; missing: string[] } | null; library_copy: boolean
  from: { device: string; label: string }; to: { device: string; label: string }
  units: JobUnit[]; files: { path: string; state: string; note: string | null }[]
}
export interface TransferAnswer { job: Job | null; last: Job[] }
