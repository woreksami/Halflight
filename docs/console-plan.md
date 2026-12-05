# Plan: console-like play on an RTX 3060 8 GB (no Resizable BAR)

Local notes, not for publishing. Written 2026-11-29.

## Where a frame goes today (logs and timeline of 2026-11-29)

- 14-18 real fps without frame generation, ~44-66 ms a frame, scene at 960x540-1113x626 under DLSS.
- The GPU's own work: 17-25 ms a frame. That alone would give 40-55 fps.
- The layer's own work, mostly in series with the GPU: ~20 ms preparing submissions, 6-10 ms copying
  back, waits whenever 256 lists are in flight.
  - Of the preparing: lists' steps 11-12 ms, the heaps' records 9.5 ms, copies in card memory 6.7 ms.
    4,400 of 5,700 refresh flushes are known to copy nothing.
- Video memory: 9.2 GB used against a 7.1 GB budget late in a session; "no room, new textures wait".
  This causes flicker, black textures and stutter.
- Shaders: translated once and cached. Freezes are first-time pipelines; F1 → Preload shaders removes most.

## Goal, in steps

1. **25 real fps, no crashes, no flicker**: memory under budget and the CPU work halved.
2. **30 real fps stable** (1% lows over 25): the preparing thread overlaps the GPU.
3. **Console picture**: particles, reflections and lights right, then the scene resolution raised.

## Work, in order (gain first, risk second)

1. **Memory under budget** (flicker, black textures, stutter)
   - The texture-marks relay (`VICTORY_SAMPLED_RELAY`, f431762) froze the game 2 minutes in. Find why:
     run a short session on the diagnostics build with `VICTORY_D3D12_DEBUG=1`.
   - Suspects: the explicit COMMON→COPY barriers on a buffer other queues mark at the same time; the
     copy list sent from a recording thread.
   - Fallback without marks: start eviction earlier (`VICTORY_SLOT_EVICT_PERCENT`), or keep only the
     lower levels of big textures picked by index.
2. **Less CPU work a frame** (the ~30 ms)
   - Skip the refresh flushes known to copy nothing before they are planned.
   - Split a submission's preparing over two threads in a row (the project's own next step).
   - Fewer heap-record pages swept a frame (202 pages a frame now).
3. **More frames in flight**: the descriptor heap is full (1,000,000 slots, 262,144 dynamic).
   - Free dynamic slots when the card has run a list, not when its flight is landed.
   - Then raise `VICTORY_LATE_WAIT_LISTS` past 256.
4. **Particles drawn as squares** (smoke, fire, blood, explosions)
   - Not the shaders: all 266 particle programs translate.
   - Not channel remaps: they are kept.
   - Not the quad builders' half-wave form: fixed in e0dca7a, the squares stayed.
   - Next: capture one particle draw. Check its texture slots and whether the sprite atlas has a host
     copy, since textures waiting for room are a suspect.
5. **Reflections and ghosting**
   - 13 reflection programs are left out on purpose (the wave-wide form wrote garbage).
   - Try them in the exact forms one at a time, each in a short run.
6. **Tinted white light**: compare with `VICTORY_AMBIENT=0` and `VICTORY_PROBE_NEUTRAL=0`. The layer's
   stand-ins for the missing indirect light are the suspects.
7. **Keep up with upstream** (by hand when asked, never on a timer)
   - trustno1-coder/VIctory-NVIDIA releases.
   - xcl-dev/xcl's nvidia-dev work: thread limits, split wave64 LDS ordering.

## Rules for this work

- Every new switch off by default. The user's working settings stay as they are until a test passes.
- One change per test run, and say what it could break.
- Nothing pushed or posted without the user's OK. No mention of the title anywhere public.
- Ask before running anything heavy on the GPU (a driver reset happened once).
