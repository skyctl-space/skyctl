import type { Status } from './api'
import { t } from './i18n'

/**
 * Where a shared message sends the person, in the words of the product they are in (owner, 2026-12-30; ui-guidelines, "What goes where"): `messages.ts` is
 * read by the solar and the deep-sky screens, and a sentence that says "the Camera tab" is wrong in the second. A sentence takes `{place}` from here;
 * one that cannot know the product names no place.
 */
export type PlaceId = 'cooler' | 'camera'

export const isDeepSky = (status: Status | null | undefined): boolean => status?.box?.mode === 'deepsky'

export function placeName(status: Status | null | undefined, id: PlaceId): string {
  return t(`place.${id}_${isDeepSky(status) ? 'deepsky' : 'solar'}`)
}
