import { AfterMode } from './api'
import { t } from './i18n'

/** One name per concept, used by the cards, the Start strip, the summaries and the guide. */
export const AFTER_MODE_NAME: Record<AfterMode, string> = {
  get video() { return t('vocab.keep_video') },
  get video_stack() { return t('vocab.video_stack') },
  get stack_only() { return t('vocab.stack_only') },
  get best_frames() { return t('vocab.best_frames_stack') },
}
