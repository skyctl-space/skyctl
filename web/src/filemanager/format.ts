import { t } from '../i18n'
import { formatTime } from '../timeofday'
import type { Device, TransferStatus } from './types'

/** 612 GB, 22.4 GB, 1.21 TB: three figures of a size, as the mockups write them. */
export function bytes(n: number | null | undefined): string {
  if (n == null) return '?'
  if (n >= 1e12) return t('filemanager.b_tb', { b: (n / 1e12).toFixed(2) })
  if (n >= 1e11) return t('filemanager.b_gb', { b: Math.round(n / 1e9) })
  if (n >= 1e9) return t('filemanager.b_gb', { b: (n / 1e9).toFixed(1) })
  if (n >= 1e7) return t('filemanager.b_mb', { b: Math.round(n / 1e6) })
  if (n >= 1e6) return t('filemanager.b_mb', { b: (n / 1e6).toFixed(1) })
  return n > 0 ? t('filemanager.value_kb', { value: Math.max(1, Math.round(n / 1e3)) }) : t('filemanager.0_kb')
}

/** "6c1e…77a0": a long id is shortened, a short one (a FAT serial) is written whole. */
export const shortId = (id: string): string => (id.startsWith('path:') ? '' : id.length > 12 ? `${id.slice(0, 4)}…${id.slice(-4)}` : id)

/** Minutes and seconds of a duration: "8 min 12 s", "40 s". */
export function duration(s: number): string {
  const sec = Math.max(0, Math.round(s))
  return sec >= 60 ? t('fm.duration_min_s', { min: Math.floor(sec / 60), s: sec % 60 }) : t('fm.duration_s', { s: sec })
}

/** "about 4 min left", from the server's seconds. */
export const etaWords = (s: number | null | undefined): string => (s == null ? '' : s < 60 ? t('fm.eta_under_a_minute') : t('fm.eta_min', { min: Math.round(s / 60) }))

export const percent = (j: Pick<TransferStatus, 'bytes_done' | 'bytes_total'>): number => (j.bytes_total > 0 ? Math.min(100, Math.floor((100 * j.bytes_done) / j.bytes_total)) : 0)

/** The words for what a device is: Built in, USB 3, USB 2, SD card. */
export function kindWords(d: Device): string {
  if (d.kind === 'internal') return t('fm.kind_internal')
  if (d.kind === 'sd_card') return t('fm.kind_sd')
  if (d.kind === 'usb') return d.link_mbps != null ? (d.link_mbps >= 5000 ? t('fm.kind_usb3') : d.link_mbps > 0 ? t('fm.kind_usb2') : t('fm.kind_usb')) : t('fm.kind_usb')
  return t('fm.kind_fixed')
}

/** A job that is still the person's business: running, or waiting for them. */
export const jobActive = (j: Pick<TransferStatus, 'state'> | null | undefined): boolean => !!j && ['running', 'paused', 'interrupted'].includes(j.state)

/** The clock time of a Unix second, in this device's zone: "10:23". */
export const clock = (unix: number | null | undefined): string => (unix ? formatTime(new Date(unix * 1000), { hour: '2-digit', minute: '2-digit' }) : '')
