/**
 * How many frames a dark or a flat dark takes when nobody chose a number: it follows the exposure, because short frames are fast (owner, 2026-12-24). The server has
 * the same rule (`skyctl_capture::default_dark_frames`) for a request without `frames`; the server's table is a unit test there, the page's is checked in `e2e/darks-flats.spec.ts`.
 */
/** The most the temporary raw frames of a DEFAULT run take on the drive (they are deleted once the master is read back). A typed number is not limited by it. */
export const DARK_FRAMES_BYTES = 8e9
export const FLAT_FRAMES = 50

const byExposure = (us: number | null) => (us == null ? 30 : us < 100_000 ? 300 : us < 1_000_000 ? 100 : us < 10_000_000 ? 50 : 30)

/** `capped` is true when large frames made it fewer than the exposure asks for. */
export function defaultDarkFrames(exposureUs: number | null, frameBytes: number): { count: number; capped: boolean } {
  const want = byExposure(exposureUs)
  const fit = frameBytes > 0 ? Math.max(30, Math.floor(DARK_FRAMES_BYTES / frameBytes)) : want
  return { count: Math.min(want, fit), capped: fit < want }
}

/** The bytes of one raw frame of the open camera. */
export const rawFrameBytes = (cam: { width: number; height: number; bits: number } | null | undefined) => (cam ? cam.width * cam.height * (cam.bits > 8 ? 2 : 1) : 0)

/** About how long `count` frames take, in seconds: the exposure, or the camera's own frame time when that is longer (only known at the exposure it runs now). */
export function takeSeconds(count: number, exposureUs: number, camFps: number | null): number {
  return Math.max(1, count * Math.max(exposureUs / 1e6, camFps && camFps > 0 ? 1 / camFps : 0))
}
