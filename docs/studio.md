# Life Studio

Life Studio is a private, offline-first Conway `B3/S23` workspace built directly
on `life-core`. It deliberately has no runtime JavaScript framework, component
library, CDN, analytics, update checker, or online pattern service.

## Open it privately

From a clone of the private repository:

```powershell
cargo viewer
```

This builds the optimized WASM engine and native TypeScript modules, starts an
HTTP server on an ephemeral `127.0.0.1` port, and opens Firefox. The browser
needs HTTP rather than a `file://` URL because module workers, WASM, and shader
assets use browser security boundaries.

Useful launcher options:

```powershell
cargo viewer -- --no-open
cargo viewer -- --port 4173
cargo viewer -- --no-open --stay-open --port 4173
```

The private `Studio browser and portable build` workflow produces a Windows ZIP.
While logged into the GitHub CLI:

```powershell
gh run list --workflow studio.yml --limit 1
gh run download <run-id> -n Life-Studio-windows-x86_64-<commit-sha>
```

The extracted `Life-Studio.exe` embeds all browser assets. Double-clicking it
binds a random loopback port, opens Firefox or the default browser, and exits
after the local page heartbeat stops. The build is unsigned, so Windows may show
a reputation warning. Its ZIP also contains a checksum and dependency evidence.

## Studio behavior

- The first launch opens paused on the Life sampler. Later launches restore the
  most recent document from IndexedDB.
- **New** opens a visual chooser. Selecting a pattern atomically replaces both
  the current cells and generation-zero seed, clears history, and frames the new
  world. Opening an RLE uses the same lifecycle.
- **Restart** returns to the current world's generation-zero seed. **Clear cells**
  is deliberately different: it empties the current frame as an undoable edit,
  so Restart can still recover the world. The empty state offers a direct route
  to the chooser or the pencil.
- Pencil, eraser, selection move/copy, explicit pattern stamps, deterministic
  random fill, clear, and RLE dropping are atomic edits.
- Edits retain the current absolute generation. Editing from the past discards
  the future timeline branch.
- Ordinary play records every generation as exact birth/death deltas. The default
  128 MiB budget can be changed to 32, 64, 256, or 512 MiB; oldest complete
  entries are evicted first.
- Explicit forward jumps of at least 64 generations run Hashlife in a disposable
  worker. Cancellation terminates that worker and leaves the committed world and
  history untouched. Successful jumps appear as timeline discontinuities.
- Opening RLE replaces the seed and honors `#P x y`. Dropping or importing as a
  stamp ignores the source origin and positions the bounding box at the pointer.
- Exported RLE includes `#P` so coordinates beyond JavaScript's safe integer
  range survive exact round trips.

## Controls

| Action | Mouse or keyboard |
|---|---|
| Play/pause | `Space` or transport button |
| Step | `.` or step button |
| New world | `N`, `Ctrl+N`, or **New** |
| Restart current world | `Shift+R` or **Restart** |
| Pan | middle-drag |
| Zoom | wheel, anchored under the pointer |
| Pencil / eraser | `P` / `E` |
| Selection | `S`; drag inside the selection to move, hold `Alt` to copy |
| Pattern stamp / random fill | `T` / `R` |
| Undo / redo retained history | `Ctrl+Z` / `Ctrl+Y` |
| Frame living cells | `F` |
| Delete selected cells | `Delete` or `Backspace` |
| Cancel preview or jump | `Escape` |

The primary interaction target is desktop Firefox. Narrow layouts remain usable,
but touch-specific pan, pinch, and selection gestures are deferred.

## Rendering and visual policy

WebGPU renders instanced quads and a procedural grid. The camera keeps a BigInt
anchor and submits only camera-relative floats, preserving exact positions across
the signed 64-bit world. GPU buffers grow by powers of two and are recreated
after device loss. If initialization or rendering fails, the studio switches to
Canvas 2D and exposes a retry control.

Living cells are cyan. A birth briefly enters through coral, and a death leaves a
short violet trace. Grid, glow, flashes, and trails communicate state or scale;
there is no ambient decorative animation. Effects reduce automatically at noisy
zoom/population levels, have individual toggles, and become immediate under
`prefers-reduced-motion`.

## Privacy and security

- The application makes no internet request. Its only fetches are same-origin
  WASM/shader assets and the portable host's loopback heartbeat.
- The native host binds `127.0.0.1`, never `0.0.0.0` or a LAN interface.
- It serves a fixed embedded route table in portable mode. Directory development
  mode canonicalizes paths and rejects traversal, encoded paths, backslashes,
  oversized requests, and non-loopback peers.
- Responses include a restrictive Content Security Policy, `nosniff`, a
  same-origin opener policy, no-referrer policy, and correct WASM MIME type.
- Simulation data and history never leave the machine. Current document state is
  stored in IndexedDB; bounded history exists only in worker memory.

## Verification

Local correctness remains intentionally light:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm --prefix apps/studio run typecheck
npm --prefix apps/studio test
```

GitHub Actions performs the expensive work: optimized WASM builds, payload budget,
Firefox interactions, Canvas screenshot comparisons, accessibility scanning,
WebGPU/fallback smoke tests, portable Windows packaging, and a nightly million-cell
scenario. Browser reports, traces, screenshots, and performance evidence are
available as private workflow artifacts.
