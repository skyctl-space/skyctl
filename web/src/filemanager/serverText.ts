import { t, tr } from '../i18n'
import type { Params } from '../i18n'
import { bytes } from './format'
import type { PlanCheck, PlanRefusal } from './types'

/** A message the server made from a key (ADR 0053): in the page's language when the catalog has it, else the server's English (or the catalog's English when the server sent no text). */
export function serverText(key: string, params: Params | undefined, english?: string): string {
  return tr(key, params, english ?? t(`srv.${key}`, params))
}

/** One line of a plan's checks. */
export const checkText = (c: PlanCheck): string => serverText(c.key, c.params, c.text)

/** Why one item was refused or skipped; a FAT32 refusal is written with the size in words, as the mockups do. */
export function refusalText(r: { reason_key: string; params?: Record<string, string> }): string {
  if (r.reason_key === 'transfer.refuse.fat32') return t('fm.refuse_fat32', { file: r.params?.file ?? '', size: bytes(Number(r.params?.size ?? 0)) })
  return serverText(r.reason_key, r.params)
}
export const refusedText = (r: PlanRefusal): string => refusalText(r)
