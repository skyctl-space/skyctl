import type { Lane } from './data'

/** One small picture per lane of the night (the story's rows and the timeline's labels). */
export type LaneName = Lane | 'sky' | 'night' | 'needs'
const PATHS: Record<LaneName, string> = {
  sky: 'M20 14A8 8 0 1 1 10 4a6.5 6.5 0 0 0 10 10z',
  night: 'M5 6h14M5 12h14M5 18h9',
  run: 'M5 6h14M5 12h14M5 18h9',
  camera: 'M12 3a2 2 0 0 1 2 2v9a4 4 0 1 1-4 0V5a2 2 0 0 1 2-2z',
  guiding: 'M3 9h18v6H3zM7 9v6',
  focus: 'M4 5l8 14 8-14',
  mount: 'M12 4a3 3 0 1 1 0 6 3 3 0 0 1 0-6zM12 10v4M12 14l-5 7M12 14l5 7',
  box: 'M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0zM12 17v4',
  needs: 'M12 4l9 16H3zM12 10v4M12 17v.5',
}
export function LaneIcon({ lane }: { lane: LaneName }) {
  return (
    <svg className="lg-icon" viewBox="0 0 24 24" width="15" height="15" aria-hidden="true" focusable="false">
      <path d={PATHS[lane]} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}
