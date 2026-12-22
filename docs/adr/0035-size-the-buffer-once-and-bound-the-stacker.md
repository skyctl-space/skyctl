# 0035. Size the capture buffer once per sequence, hold two bursts, bound the stacker

- Status: Accepted (simulators and unit tests)
- Date: 2026-12-09
- Refines: [0019](0019-shared-frame-ring.md) (the frame ring and stacking from memory)

## Context

On 2026-12-09 a Pi 5 (8 GB) recorded 300-frame bursts every 30 s with stacking from memory. The buffer read 963 frames after a restart, then 899, 669, 473 and about 290 over 90 minutes; at 290 frames (less than one burst plus the one being stacked) every stack was refused with "it would not be finished before the next burst overwrote it", the raw video of each burst was kept, and the drive filled at 1 GB a minute. The recorder's resident memory had gone from 1.5 to 4.3 GB.

What the code did: `Engine::buffer_capacity` was `min(configured MB, 70 % of MemAvailable)`, measured each time a sequence started (every start, resume after a pause or restart of the sequence). `MemAvailable` does not include shared memory: the frame ring of the sequence that had just ended (up to several GB) and the ring the stacker still mapped were not free, so every restart saw less memory, and the smaller buffer was never asked whether it could hold what the burst needs. The fallback to video was a notice per burst, after the fact.

## Decision

1. **One measurement per sequence**, when it starts, and the buffer keeps that size until the sequence ends (it already was not re-measured while one runs; the log line `buffer_sized` now records the inputs). Nothing shrinks it mid-run.
2. **Two bursts.** For a sequence with bursts of known length (frames, or seconds times the camera's rate; for lanes the longest lane) and an after-burst mode that stacks from memory, the buffer is the configured size but at least `2 x burst frames + 8`, as far as memory allows, and never more than 70 % of the free memory after setting aside what the stacker is known to still grow by (its highest resident size less its size now). Two bursts is what lets the next burst be captured while the last one is stacked.
3. **No silent fallback.** If the memory cannot give two bursts, a notice says so at the start of the sequence with the numbers (frames, MB, free memory) and what to change (raise the buffer, fewer frames per burst, a smaller region, free memory). The recording still starts (data is never refused), bursts that cannot be stacked are written as video as before.
4. **Let go of rings.** When a sequence ends and its writer is done, the recorder tells the stacker (`{"t":"release","ring":N}`) to unmap that ring, so the shared memory is freed at once instead of when a later recording hands over another ring; and after each stack and on release the stacker returns freed heap to the system (`malloc_trim`).
5. **Bound the stacker.** `rustflare-stack.service` has `MemoryHigh=1536M` and `MemoryMax=2560M` (its own memory; the ring is charged to the recorder's cgroup), next to `OOMScoreAdjust=500`: if it grows, the kernel stops the stacker, `Restart=` brings it back in 10 s, and the recorder, which sees the connection drop, writes the video of every burst that was waiting and raises a notice. Both limits need the memory cgroup controller (`sudo rustflare-memcg` on a Pi).
6. **Make it visible.** `status.memory` (machine, recorder, stacker, ring, memory pressure) every 5 s, the same in the session log (`mem`), a `memory` event once a minute while recording, and a warning notice when free memory falls under 300 MB or 5 %.

## Alternatives considered

- Re-measure and shrink while a sequence runs - what happened; the buffer must not depend on what the recorder itself has taken.
- Refuse to start a sequence whose buffer cannot hold two bursts - a recording that is only video is still data; the owner decides.
- A preemptive warning about the USB layout - not here (owner's decision in #105).
- jemalloc or `MALLOC_ARENA_MAX` - not needed for the measured growth (see the issue); `malloc_trim` after a stack is enough to test on the Pi first.

## Consequences

- A small configured buffer is raised for stacking sequences; the setting is a floor for everything else. The More page says what the number means.
- On a machine with little memory the notice appears at every start of such a sequence until the burst or the memory changes.
- Not yet seen on the Pi: the limits of the unit, the effect of `malloc_trim` on glibc, the PSS numbers.
