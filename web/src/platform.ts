import type { Status } from './api'

/** The server runs on Windows (experimental, ADR 0094): what Windows does itself, or what is not built there, is greyed with its reason. */
export const onWindows = (status: Status | null | undefined): boolean => status?.platform === 'windows'
