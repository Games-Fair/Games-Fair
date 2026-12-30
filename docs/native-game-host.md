# Downloadable games with a native Day host

Games Fair 3.1.3 · source revision `d4a8e52` · December 26, 2026

**Build a small Rust game SDK, compile each game to a freestanding WebAssembly module and run it inside the Day app using Wasmi.** Games own the rules, animation state, drawing decisions, AI and save schema. The installed host owns the native canvas, controls, clock, input, system services and durable storage. This architecture uses no embedded browser, JavaScript, HTML or DOM on native platforms.

The public API should feel like writing a normal Rust game. The narrow binary interface underneath it lets the host run independently updated code. A new puzzle or a new physics engine fits in a download. A new device capability or a drawing operation the host cannot express needs an SDK and host update.

## Evidence from a native experiment

I ran a headless macOS test with Wasmi 2.0.6, Day 0.8.8 and Rust 1.100. The host read a separate Wasm file at runtime. The guest used the unchanged [Dots and Boxes model](../games/dotsboxes/src/model.rs) and adapted [its tick, hit testing and board drawing](../games/dotsboxes/src/lib.rs) to small SDK types. The binary had zero imports. Test code sent normalized pointer releases and elapsed time, then converted a buffer of rectangles, circles and lines into real Day `Draw` operations.

| Test | Result |
|---|---|
| Optimized board module including serde JSON, without assets, game chrome, text or runtime | 111,892 bytes raw, 47,287 bytes with gzip level 6 |
| Human simulation against the current AI | All 60 edges played, 25 boxes awarded, final score 5–20 |
| Fresh instance after 30 moves | Restored a 368-byte snapshot, reproduced the exact JSON and continued the match |
| Board operations | 98 initially, 123 at completion. Each command occupied 28 bytes in this experiment. |
| Metering | A deliberately insufficient fuel budget trapped the guest call |
| 2,160 animation samples on the development Mac | About 0.053 ms median and 0.065 ms p95 for the guest step, reading its buffer and recording Day operations |

These timings exclude AI decisions, saves, thread handoff, the platform painter and display. The test used a fixed 360 × 780 board and synthetic inputs. It did not run on phones or implement real downloads, the full game UI, sound or on-disk persistence. The small module size excludes code and assets paid for once in the host. The earlier web-build sizes cover a larger set of functionality.

**Determinism needs an explicit decision.** The same model with seed 15 and opening edge 0 produced AI edge 5 on 64-bit native Rust and 29 on wasm32. [Game::random](../games/dotsboxes/src/model.rs#L84) truncates to pointer width before the remainder operation. To match the current 64-bit sequence, use `(self.seed % n as u64) as usize` for nonzero n. Audit similar choices in other games, version the RNG where existing sequences matter and test golden input traces before migrating saves. This finding is preserved in the experiment. The app's behavior is unchanged.

## What to build

| Component | Responsibilities |
|---|---|
| `game-sdk` | Day-independent Rust types for geometry, drawing, input, time, settings, accessible controls, feedback, resources and save hooks. Provide a native test runner and generated Wasm exports. |
| `game-protocol` | Versioned binary encoding, limits, capability negotiation and compatibility fixtures. Keep the schema stable when the SDK, Day or Rust compiler changes. |
| `game-runtime` | Load a verified package, instantiate one VM per open game, meter it, validate output and discard stale replies. Provide a direct in-process implementation of the same interface for testing trusted source during development. |
| Existing [gamekit](../gamekit/src/lib.rs) | Mount one generic native page, translate events, play feedback, render the board and controls, manage the session and coordinate autosaves. Move portable math and game-facing types into the SDK. |
| Existing [app shell](../src/lib.rs) | Replace the hard-coded route, tile, constructor and reset enumerations with stable game IDs, signed catalog metadata and host-managed records. Own the exit control, installation and recovery. |
| Per-game build | Compile a Rust cdylib for [wasm32-unknown-unknown](https://doc.rust-lang.org/rustc/platform-support/wasm32-unknown-unknown.html). Package the module with a manifest, localized catalogs, generated preview, assets, credits and source information. Keep the workspace for development. Remove game dependencies and game-only resources from the final host. |

Use the sibling `daybrite/day-console` checkout as a local implementation reference. Its `src/coreutils.rs` at `eb341d6` already embeds Wasmi and meters programs. Its WASI shell interface would give a game unnecessary machinery. Start with zero guest imports and use a message buffer for inputs and outputs.

## The interface

This is a proposed Rust authoring API. The SDK could implement the binary entry points for any type that satisfies it.

```rust
trait Game {
    fn start(initial: Start, save: Option<Snapshot>) -> Result<Self, LoadError>
    where Self: Sized;
    fn update(&mut self, frame: Frame, effects: &mut Effects) -> Wake;
    fn draw(&self, viewport: Viewport, canvas: &mut Canvas);
    fn controls(&self, ui: &mut Controls);
    fn snapshot(&self) -> Result<Snapshot, SaveError>;
}
```

- `Start` carries a fixed-width seed, player preset, device profile, settings, capabilities, resource IDs and record epoch. `Frame` carries ordered input and lifecycle events, logical dimensions, scale, safe insets, monotonic time and elapsed active time. Include touch ID, phase, timestamp and coordinates, hover, key press/release, text edits and control actions.
- `Wake` can request the next display frame, a deadline, or sleep until input. Feed this into [gamekit's clock](../gamekit/src/animation.rs). Use actual active time for countdowns, bounded fixed steps for physics and zero delta on resume. Run animation easing in the guest. Common native transitions can stay in the host.
- `Canvas` records drawing commands locally. Begin with fills, strokes, paths, text, transforms and clips. Add gradient paints, opacity, rounded caps, reusable sprites, source rectangles and batched drawing as games require them. The SDK can mirror useful Day method signatures to simplify ports.
- `Controls` describes native buttons, labels, toggles, grouped choices, lists, text fields, scrollable panels and accessibility nodes with stable IDs. Diff only when changed, preserving focus and IME composition. Return actions to the guest by ID. Use shared templates for headers, pause, instructions, settings and results. A custom playfield stays freeform within its canvas.
- `Effects` carries requests such as playing a cue, scheduling a haptic pattern, changing cursor visibility or requesting a checkpoint. The host enforces preferences and capabilities. It owns motion subscriptions, orientation and wake locks and releases them on suspension or exit.

### One update across the boundary

1. A mounted Day page collects input. On a wake, submit a single ordered event batch to the game worker. Keep one call in flight. Merge redundant motion or resize events without dropping presses, releases or the timestamp history needed for flick velocity.
2. A generated adapter writes bounded input bytes into guest memory and calls an exported `step`. The guest applies events, advances time and produces a single response containing optional command lists, UI changes, effects, save requests and the next wake. Static boards can return an unchanged flag.
3. The host checks lengths, offsets, schema, finite coordinates, clip/transform stack depth, command counts, asset handles and decoded memory costs. Copy the result before another guest call or memory growth. Use fixed-width fields and explicit byte order. Never cross the boundary with Rust object layouts, pointers to host objects, closures, `AnyPiece`, or raw Day handles.
4. On the UI thread accept the latest valid session and viewport generation, resolve localized text and assets, update native controls and replay the commands into a [Day canvas](https://daybrite.dev/docs/reference/canvas/). Retain the previous valid frame during a delay. Deliver one-shot effects exactly once, independently of redraws. Redrawing the canvas must never advance the simulation.

Day already records a display list and replays it through each platform painter. The portable protocol can map directly to this design. A raw serialization of Day's internal `DrawOp` would couple game releases to framework types and process-local IDs. A full Day `Toolkit` adapter would also require remote measurement, arbitrary widget updates and layout synchronization. Limit v1 to the controls Games Fair actually needs.

### Runtime and package boundaries

- Use [Wasmi fuel](https://github.com/wasmi-labs/wasmi) and [store limits](https://docs.rs/wasmi/latest/wasmi/struct.StoreLimitsBuilder.html) for each instance. Validate the module and its exact import/export list. Bound package size, parsing, initialization, tables, memory, stack, output, decoded resources and host work separately. Fuel limits metered work. Wall time needs separate monitoring. Reject invalid output gracefully and recover from the last checkpoint after a trap. The host always retains exit and pause.
- Keep the guest off the native UI thread. For Chess and Solitaire, use incremental work budgets or separate cancellable instances with generation IDs. The existing [Chess code](../games/chess/src/engine.rs) depends on a Day clock and executor. Replace those dependencies explicitly. A `wasm32` conditional alone cannot distinguish browser code from a freestanding module. Benchmark the heaviest games before choosing whether a second VM backend is worthwhile. For the existing web target, evaluate the same interpreter or direct browser Wasm in a worker with timeout and termination. Direct execution would need its own metering strategy.
- The host downloads a signed catalog and immutable packages over HTTPS, verifies metadata and digests, stages updates, then switches atomically between sessions. Preserve a known-good package and matching save version. Use stable IDs in routes and cached previews so browsing never executes modules. Give the guest no network, arbitrary file access or direct OS calls. Keep installed games playable offline.
- Use generated symbolic keys for game assets and localized messages. Resolve them against the verified package. Keep bundled host resources behind Day's generated accessors. Format messages on the UI thread, returning cached measurements for text fitting when needed. Adapt [sprite loading](../gamekit/src/sprites.rs) to decode verified bytes, including size-bounded rasterization of SVG. Cache native bitmaps per session and release them on exit.
- **Audio needs explicit work.** In Day 0.8.8 the sound API accepts bundled asset names. Android opens app assets and HarmonyOS opens raw resources. Day's global resource opener is installed once. Keep common cues in the host and add a byte-backed or private-file loading path for game-specific clips on each backend. Preload and rate-limit cues. Keep the current fonts in the host initially.
- Save versioned guest bytes under the host-selected game/profile and logical slot. Checkpoint meaningful actions, pause and close. Commit atomically, validate restores and migrate copies. Keep settings, records and progress separate. Import existing `save.*` slots using a fixed mapping. Preserve [reset behavior](../tests/records.rs), including the embedded bests in Block Blast, 2048, Falling Blocks and Fruit Merge. Use a reset epoch so uninstalled or stale games cannot resurrect old records.

## How the 27 games fit

The [per-game inventory](dynamic-games.md#all-27-games) gives the acceptance cases. The native approach requires adapting every page. Only the first six share [BoardGame](../gamekit/src/board_game.rs) today.

| Port together | Games | New work to prove |
|---|---|---|
| Shared board adapter | Dots and Boxes, Same Thing, Button Soccer, Mini Golf, Fruit Merge, Fruit Duel | Replace Day-specific types in the trait with SDK types, retain scoring and menus in the host, add pointer IDs, generated assets, options, commands and sprite sheets. |
| Custom turn-based boards | Pipes, Tic-Tac-Toe, Memory, Flipside, Ludo, Mines, Sudoku | Convert reactive page state to actions and control descriptions. Preserve keyboard navigation, timers, accessibility, undo and adaptive layout. |
| Custom animated boards | 2048, Falling Blocks, Block Blast, Breakout, Match Three | Split input, step and rendering. Preserve gesture previews, hover, cursor, cascades, particles and timed cues. Breakout, Falling Blocks and 2048 currently combine model and page code in a single source file. |
| Search | Chess, Solitaire | Prove search throughput, interruption and save parity with the same positions, limits and clocks across targets. |
| Simultaneous and physics-heavy play | Whack-a-Mole, Snakes, Paint Fight, Pool, Basketball Hoops | Test pointer ownership, high-frequency input and worst-frame time. Batch Paint Fight's 180 × 280 grid into runs or dirty tiles. Preserve Basketball's final swipe samples. |
| Device and private UI | Charades, Impostor | Test motion calibration, wake lock and button fallback for Charades. Use native name entry and obscure private reveals immediately on backgrounding for Impostor. |

## Alternative runtimes

[Day Lite](https://github.com/daybrite/day-lite) is the strongest TypeScript alternative. It already has a package store, QuickJS, native Day pieces, per-app persistence, localization and capability bridges. The local checkout at `dc2f779` and Day 0.8.8's dynamic registry do not establish the full game canvas, input and frame API. Its store uses content hashes for update diffing. Add package authentication and verify runtime limits independently. Type-check at build time. The cost for this collection would be rewriting existing Rust mechanics or supporting two execution engines. Reuse ideas from Day Lite now and consider a TypeScript adapter after the protocol stabilizes.

A native Godot host with [resource packs](https://docs.godotengine.org/en/stable/tutorials/export/exporting_pcks.html) is viable if the team wants to author games as Godot scenes. It would require integrating the engine, isolating scripted packs and porting existing UI and gameplay. [Godot web exports](https://docs.godotengine.org/en/stable/tutorials/export/exporting_for_web.html) depend on browser APIs and WebGL 2. Native dynamic libraries would require target-specific builds and grant native code the process's privileges. Neither is my first choice for this collection.

**First implementation milestone**

Load Dots and Boxes from a local package into a real Day cover with a native scoreboard and pause controls. Verify annotated text, audio, idle sleep, close/reopen and crash recovery. Next stress-test Chess, Paint Fight, Charades and Impostor on phones. Once these cover computation, drawing, sensors and native input, finalize protocol v1 and connect the network installer.
