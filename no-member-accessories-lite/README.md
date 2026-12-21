# No Member Accessories Lite

The performance-focused Rust/WebAssembly edition of No Member Accessories for Windows x86-64 Sunbird Phoenix.

## Install

1. Open **Settings → Sunbird → Plugins → + File**.
2. Select `dist/no-member-accessories-lite.wasm`.
3. Enable **No Member Accessories Lite** and restart Discord when prompted.

All five category switches are enabled by default. Restart after changing them so existing data is refreshed.

## Why this edition exists

The Lite edition limits its work to **10 member-related gateway events**. It has no REST response interceptors and does not process message-create, message-update, voice, call, channel, or relationship traffic.

Field removal uses Sunbird's native `remove_deep` host operation. One call removes the selected fields recursively, rather than walking every object in JavaScript.

The optimized component is approximately **31 KB** and requests only the `rewrite` grant. It does not request `discord-read`, native-code, HTTP, or other permissions.

## Scope compared with the JavaScript edition

Lite targets member lists and the initial/member data that feeds them. Accessories in unrelated message, profile, DM, and API payloads may remain because those paths are deliberately not intercepted. Use the JavaScript edition when full coverage matters more than minimizing event-processing work.

Actual performance depends on the server, hardware, and animated accessories present. No benchmark is claimed yet. The expected benefit is reduced animated rendering with less plugin-side processing than the full JavaScript edition, not a guaranteed FPS or memory improvement.

## Build

Requirements:

- Rust pinned by `../rust-toolchain.toml` (`nightly-2026-11-20`, with `rust-src` and `wasm32-unknown-unknown`).
- Binaryen's `wasm-opt`.
- A Sunbird source checkout. The SDK dependency is pinned by Git revision in `Cargo.toml`.

From the project root:

```sh
SUNBIRD_ROOT=/path/to/sunbird WASM_OPT=/path/to/wasm-opt sh build-lite.sh
```

The script runs the Rust unit tests, invokes Sunbird's official `plugin-pack`, writes the optimized component to `dist/`, and records its SHA-256.

Run only the unit tests with:

```sh
cargo test --workspace
```

The three tests cover complete field selection, independent category switches, and the 10-event Lite scope. Formatting and Clippy also pass. Live Discord rendering and the full Sunbird runtime harness have not been verified in this environment.
