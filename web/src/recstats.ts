import type { AfterMode } from './api'

/**
 * What the "This recording" tiles mean in each save mode. The drive's speed and the "drive too slow" verdict are about the raw stream only
 * (`video`, `video_stack`); a burst stacked from memory (`stack_only`, `best_frames`) is held in the RAM buffer until it is stacked, so the
 * buffer's verdict is about memory, and only the stack (plus, in `best_frames`, the kept raw frames) reaches the drive.
 */
export interface RecStatsIn {
  mode: AfterMode
  needMBs: number
  driveMBs: number
  bufPct: number
  dropped: number
  /** the planned burst, frames, and whether it fits the RAM buffer */
  nFrames: number
  bufFrames: number
  frameBytes: number
  stackBytes: number
  rawKeepPercent: number
  stackKeepPercent: number
}

export interface RecStats {
  /** raw frames are written to the drive as they come */
  writesVideo: boolean
  /** the burst is stacked from memory */
  stacks: boolean
  /** the writer is really falling behind: the camera outruns the drive's speed AND the buffer is filling or frames were dropped */
  driveTooSlow: boolean
  /** the buffer holding the burst is under pressure (the verdict for a burst held in memory) */
  memoryTight: boolean
  /** bytes one burst puts on the drive in this mode */
  savedBytes: number
  /** frames the stack keeps */
  keptFrames: number
}

export function recStats(i: RecStatsIn): RecStats {
  const writesVideo = i.mode === 'video' || i.mode === 'video_stack'
  const stacks = i.mode !== 'video'
  const rawFrac = writesVideo ? 1 : i.mode === 'best_frames' ? i.rawKeepPercent / 100 : 0
  const outruns = i.driveMBs > 0 && i.needMBs > i.driveMBs
  // never from the camera's rate alone: the buffer must be filling up, or frames lost
  const driveTooSlow = writesVideo && outruns && (i.bufPct >= 30 || i.dropped > 0)
  const memoryTight = stacks && (i.bufPct >= 60 || (i.bufFrames > 0 && i.nFrames + 8 > i.bufFrames) || i.dropped > 0)
  const savedBytes = i.nFrames * i.frameBytes * rawFrac + (stacks ? i.stackBytes : 0)
  const keptFrames = Math.max(1, Math.ceil((i.stackKeepPercent / 100) * i.nFrames))
  return { writesVideo, stacks, driveTooSlow, memoryTight, savedBytes, keptFrames }
}
