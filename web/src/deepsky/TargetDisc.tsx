import './target.css'

/** The palette of target colours (DESIGN.md, "Target colours"): orange, cyan, violet, green, yellow, then the cycle repeats. */
export const TARGET_COLOURS = 5

/** The colour slot (1 to 5) of target number `n` (1-based, plan order). */
export const targetColour = (n: number) => ((Math.max(1, Math.trunc(n) || 1) - 1) % TARGET_COLOURS) + 1

/** A target's number in its colour: 22 px disc, dark ink. The number always shows, so colour is never the only signal (it alone carries the target in red night). */
export function TargetDisc({ n, hidden }: { n: number; hidden?: boolean }) {
  return <span className="target-disc" data-testid="target-disc" data-colour={targetColour(n)} aria-hidden={hidden || undefined}>{n}</span>
}
