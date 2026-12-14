/**
 * The RAM buffer, in frames, as the Record tab shows it. While a recording runs it is the number the server sized (`capture.buffer_capacity`);
 * before one starts it is the server's rule (`plan_buffer` in crates/server/src/memory.rs) applied to the plan on the page:
 * the setting, grown to two bursts (plus 8 spare) when bursts are stacked from memory, never more than the free memory allows
 * (`memory.buffer_ceiling_mb`, which the server computes), at least 4 frames and at most 200 000.
 */
export function bufferFrames(o: { running: boolean; actual: number; frameBytes: number; settingMb: number; stacks: boolean; burstFrames: number; ceilingMb: number | null }): number {
  if (o.running && o.actual > 0) return o.actual
  if (!o.frameBytes) return 0
  let budget = o.settingMb * 1048576
  if (o.stacks && o.burstFrames > 0) budget = Math.max(budget, (2 * Math.ceil(o.burstFrames) + 8) * o.frameBytes)
  if (o.ceilingMb != null) budget = Math.min(budget, o.ceilingMb * 1048576)
  return Math.min(200_000, Math.max(4, Math.floor(budget / o.frameBytes)))
}
