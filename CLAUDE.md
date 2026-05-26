# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

`ztop` — a cross-platform (Linux + Windows) terminal system monitor written in Rust 2024. CPU, memory, disk, network, GPU, and processes in a single ratatui screen.

## Commands

```
cargo build --release                       # default: nvidia feature on
cargo build --release --no-default-features # drop nvml-wrapper (NVIDIA live stats)
cargo run                                   # dev run
cargo test                                  # tests
cargo fmt --all -- --check                  # CI fmt gate
cargo clippy --all-targets -- -D warnings   # CI clippy gate (warnings = error)
```

Linux build needs system deps (for `wgpu` adapter enumeration): `pkg-config libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libudev-dev`. The CI workflow in `.github/workflows/linux.yml` is the canonical list.

There are no separate per-test commands beyond `cargo test`; the codebase has no integration test files and very few unit tests.

## Architecture

**Single-threaded tick loop, one mutable `App`.** `main.rs` sets up the terminal (alternate screen + raw mode + mouse capture) and runs a 1 s poll loop: read events → maybe exit, otherwise on tick boundary call `app.tick(delta)` then `ui::draw`. There is no async runtime.

**State lives in `App` (`src/app.rs`).** It owns `sysinfo::System`, `Users`, `Networks`, `DiskState`, the `GpuShared` (`Arc<Mutex<Vec<GpuRow>>>`), input mode, sort/filter/category, and the *derived* `visible: Vec<(depth, index)>` that the process table renders. Any input that changes filtering, sorting, category, or the tree toggle must call `rebuild_visible()` — the table never re-sorts during draw.

**Data sources fan out under `src/system/`** — one module per concern (`process`, `disk`, `network`, `gpu`, `boot`). They expose plain row structs (`ProcRow`, `DiskRow`, `IfaceStats`, `GpuRow`); the UI layer never touches `sysinfo` directly.

**GPU is the one async-ish piece.** `gpu::init()` enumerates adapters once via `wgpu::Instance::enumerate_adapters` (works on Vulkan/DX12/Metal — no vendor SDK needed), then, when the `nvidia` feature is on, spawns a background thread that polls NVML and writes into the shared `Arc<Mutex<Vec<GpuRow>>>`. The UI reads under that mutex each draw. Anything we can't measure stays `None` and renders as `N/A`.

**`ProcessRefreshKind` is deliberately narrow** (`with_cpu`, `with_memory`, `with_user(OnlyIfNotSet)`). Don't add cmdline/env/disk-IO refreshes without measuring — opening process handles is the dominant per-tick cost on Windows. CPU usage needs two samples to be meaningful; `App::new` does a 200 ms warm-up sleep before the first frame for that reason.

**Input is modal (`src/event.rs`).** `App::mode` is one of `Normal | Search | Filter | ConfirmKill | SignalPrompt | RenicePrompt`. `handle_prompt` routes keystrokes to whichever prompt is active; the filter prompt updates `App.filter` (and rebuilds visible) live on every keystroke, while search only commits on `Enter`. Process actions (`kill_pid` / `signal_pid` / signals 1/2/3/6/9/14/15/17/19) go through `sysinfo::Process::kill` / `kill_with`; renice is currently unimplemented and intentionally flashes an N/A message.

**UI layout is height-adaptive (`src/ui/mod.rs::plan_layout`).** Header + process + footer are always rendered. Overview is added when terminal height ≥ 18; disk+gpu row when ≥ 30. Sub-panel heights also scale with available height. When changing layouts, update `plan_layout` rather than per-panel constraints.

**Mouse-row mapping uses `App.proc_rect`** — the process panel caches its last `Rect` during draw so `event::handle_mouse` can translate a click row back into a visible index. Don't remove that cache without rewiring the click path.

## Conventions

- `#[cfg(feature = "nvidia")]` gates all NVML use. Anything outside that cfg must compile and run with `--no-default-features`.
- `#[cfg(windows)]` / `#[cfg(not(windows))]` for platform branches. `system/process.rs` has Windows-specific service account names; keep new Windows-specific names there.
- CI clippy is `-D warnings`. Fix lints; don't `#[allow]` to suppress them unless there's a real reason.
- Process CPU% follows htop convention (100% = one core), not Task Manager's normalized %. Don't "fix" this — it's intentional and documented in README.
