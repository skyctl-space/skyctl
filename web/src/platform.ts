import type { Status } from './api'

export interface PhoneBlockedInfo { reason: 'public' | 'firewall' | 'macos_firewall'; network: string }

/** The server runs on Windows (ADR 0094). */
export const onWindows = (status: Status | null | undefined): boolean => status?.platform === 'windows'
/** The server runs on a Mac (ADR 0094). */
export const onMac = (status: Status | null | undefined): boolean => status?.platform === 'macos'
/** The server is a desktop app on a computer somebody sits at (Windows or macOS): what the system does itself, or what is not built there, is greyed with its reason. */
export const onDesktop = (status: Status | null | undefined): boolean => onWindows(status) || onMac(status)

/** Is the page's address one that only this device can open: the Windows app's window (`localhost`), or the iPhone app, which passes a plain http box through the phone itself (`127.0.0.1`)? Another phone cannot open it. */
export const isLoopback = (hostname: string): boolean => hostname === 'localhost' || hostname === '[::1]' || hostname.startsWith('127.')

/** The page is shown by the SkyCtl app for iPhone, iPad or Android, which adds `SkyCtlApp/<version>` to the browser's name. Only for what the page says; never for access. */
export const inPhoneApp = (): boolean => /\bSkyCtlApp\//.test(navigator.userAgent)

/** The host to tell another device: the page's own, or that of `address` (one the box gave) where the page's own opens only here. */
export const hostToShare = (address: string | null | undefined): string => (isLoopback(window.location.hostname) && address ? new URL(address).host : window.location.host)
