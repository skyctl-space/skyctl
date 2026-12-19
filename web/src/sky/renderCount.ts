/**
 * Render counters for the perf guard (`web/e2e/sky-perf.spec.ts`): a test sets `window.__rfRenders = {}` and reads the counts back; in normal use the
 * object does not exist and a call costs one property read.
 */
export function countRender(name: string): void {
  const w = window as unknown as { __rfRenders?: Record<string, number> }
  if (w.__rfRenders) w.__rfRenders[name] = (w.__rfRenders[name] ?? 0) + 1
}
