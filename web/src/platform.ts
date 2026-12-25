import type { Status } from './api'

export interface PhoneBlockedInfo { reason: 'public' | 'firewall'; network: string }

/** The server runs on Windows (experimental, ADR 0094): what Windows does itself, or what is not built there, is greyed with its reason. */
export const onWindows = (status: Status | null | undefined): boolean => status?.platform === 'windows'

/** Is this page the computer talking to itself (the Windows app's window is `localhost`)? A phone cannot open such an address. */
export const isLoopback = (hostname: string): boolean => hostname === 'localhost' || hostname === '[::1]' || hostname.startsWith('127.')
