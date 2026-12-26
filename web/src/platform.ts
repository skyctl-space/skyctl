import type { Status } from './api'

export interface PhoneBlockedInfo { reason: 'public' | 'firewall' | 'macos_firewall'; network: string }

/** The server runs on Windows (experimental, ADR 0094). */
export const onWindows = (status: Status | null | undefined): boolean => status?.platform === 'windows'
/** The server runs on a Mac (experimental, ADR 0094). */
export const onMac = (status: Status | null | undefined): boolean => status?.platform === 'macos'
/** The server is a desktop app on a computer somebody sits at (Windows or macOS): what the system does itself, or what is not built there, is greyed with its reason. */
export const onDesktop = (status: Status | null | undefined): boolean => onWindows(status) || onMac(status)

/** Is this page the computer talking to itself (the Windows app's window is `localhost`)? A phone cannot open such an address. */
export const isLoopback = (hostname: string): boolean => hostname === 'localhost' || hostname === '[::1]' || hostname.startsWith('127.')
