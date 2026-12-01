# Local LLM Fit Checker

**A Windows desktop app that tells you which local GGUF models will actually run well on your PC — before you download 20 GB of weights.**

Local LLM Fit Checker scans the machine it runs on (CPU, RAM, GPUs, VRAM), loads a bundled catalog of GGUF models, estimates the memory and decode speed each model would need, and lists only the models classified **Run well**. Everything happens locally: no cloud calls, no telemetry, no model downloads.

Built with **Tauri 2 + React 19 + TypeScript + Rust**.

> **Current status:** working prototype, demo-ready on suitable hardware. Build, catalog conversion, fit estimation, and MSI packaging are verified (see [§3](#3-verified-status)); hardware scanning is implemented and must be smoke-tested on the demo machine (see [§9.2](#92-manual-smoke-test)). On the 2 GB-VRAM development laptop the recommendation list will be empty because no catalog model fits — see [Demo hardware](#demo-hardware-read-this-first) before presenting.

---
## Contents

1. [Executive summary](#1-executive-summary)
2. [What the app does](#2-what-the-app-does)
3. [Architecture](#3-architecture)
4. [Repository map](#4-repository-map)
5. [Prerequisites](#5-prerequisites)
6. [Quick start (development)](#6-quick-start-development)
7. [Build the Windows installer](#7-build-the-windows-installer)
8. [Testing](#8-testing)
9. [How the estimator works](#9-how-the-estimator-works)
10. [Catalog format and data pipeline](#10-catalog-format-and-data-pipeline)
11. [Customization cookbook](#11-customization-cookbook)
12. [Command cheat sheet](#12-command-cheat-sheet)

---

## 1. Executive summary

Choosing a local LLM is usually guesswork: people download a 15 GB GGUF, discover their GPU has 4 GB of VRAM, and give up. This app answers one question in under a second:

> **Which models in this catalog will run well on this machine, and how fast?**

The answer comes from a transparent, bandwidth-bound model:

- **Memory** = model file size + KV-cache size + runtime overhead.
- **Speed** = memory bandwidth ÷ bytes read per token × efficiency.
- **Fit** = required memory ≤ 80% of available VRAM/RAM **and** estimated speed above a minimum.

The result is a short list of models that fit comfortably, with an estimated `tokens/s` and the memory they need. The app is deliberately read-only: it never downloads, loads, or executes a model.

**Why it matters for the demo:** it is a local-first, privacy-preserving decision tool for the “can my PC run this?” question that every team adopting local AI asks.

---

## 2. What the app does

| Capability | Behaviour |
|---|---|
| CPU detection | Brand string, physical cores, logical threads (`sysinfo`) |
| RAM detection | Total, available, used; usage bar in the UI |
| GPU detection | Hardware adapters via DXGI; software adapters skipped; integrated/dedicated classified by name heuristics |
| VRAM detection | Dedicated VRAM from DXGI; free/used VRAM and memory clock from NVML on NVIDIA GPUs |
| Catalog | 121 GGUF files across 5 repositories, bundled with the app |
| Fit estimation | Memory (weights + KV cache + overhead), decode speed, `RunWell` / `Tight` / `WontRun` |
| Recommendations | Returns only `RunWell` models, with estimate details |
| Privacy | No network access at runtime; catalog is local |
| Packaging | Windows MSI installer with WebView2 bootstrapper |

The UI is a single page:

1. **CPU** and **System memory** cards.
2. **Graphics processors** cards (one per hardware adapter).
3. **Model recommendations** section.
4. **Refresh** button that re-scans and re-runs the estimator.

---

## 3. Architecture

```mermaid
flowchart TD
    UI["React UI<br/>src/App.tsx"] -->|invoke scan_hardware| CMD["Tauri command layer<br/>src-tauri/src/lib.rs"]
    UI -->|invoke get_model_recommendations| CMD

    CMD --> SYS["sysinfo<br/>CPU + RAM"]
    CMD --> DXGI["DXGI<br/>GPU adapters + VRAM"]
    DXGI --> NVML["NVML<br/>free VRAM + clocks"]

    CMD --> CAT["Bundled catalog<br/>resources/catalog.json"]
    CAT --> NORM["normalize<br/>group / dedupe / metadata"]
    NORM --> CONV["convert<br/>estimator Model"]
    CONV --> EST["memory + speed + classifier"]
    EST -->|RunWell only| UI
```

**Request flow**

1. `App` mounts and invokes `scan_hardware`.
2. Rust builds a `HardwareInfo` from `sysinfo`, DXGI, and NVML, and returns it as camelCase JSON.
3. `App` invokes `get_model_recommendations` with that hardware and a context size (currently hard-coded to `4096`).
4. Rust loads the bundled catalog, normalizes it, converts each model to the estimator shape, and classifies it.
5. Only `RunWell` models are returned; the frontend renders them.
6. Pressing **Refresh** repeats steps 1–5.

**Technology choices**

| Layer | Choice | Why |
|---|---|---|
| Shell | Tauri 2 | Small native binary, Rust backend, WebView2 UI |
| UI | React 19 + Vite 8 + TypeScript 6 | Fast iteration; typed contract with the backend |
| Hardware | `sysinfo`, DXGI, NVML | No admin rights; vendor-neutral GPU enumeration; NVIDIA telemetry |
| Data | Bundled JSON catalog | Offline-first, inspectable, no runtime network dependency |

---

## 4. Repository map

```text
local-llm-fit-checker/
├─ src/                              React frontend
│  ├─ App.tsx                        Page, invoke calls, hardware cards
│  ├─ App.css                        Dark theme and responsive grid
│  ├─ components/
│  │  ├─ ModelCard.tsx               Intended recommendation card (currently unused)
│  │  └─ Recommendations.tsx         Earlier component (unused; stale contract)
│  └─ main.tsx                       React entry point
├─ src-tauri/
│  ├─ src/
│  │  ├─ lib.rs                      Tauri commands, hardware scan, GPU enumeration
│  │  ├─ main.rs                     Desktop entry point
│  │  ├─ catalog/
│  │  │  ├─ types.rs                 Catalog JSON schema (serde)
│  │  │  ├─ loader.rs                Resolves and parses the bundled catalog
│  │  │  ├─ normalize.rs             Grouping, shard checks, metadata mapping
│  │  │  └─ convert.rs               NormalizedModel → estimator Model
│  │  ├─ estimator/
│  │  │  ├─ types.rs                 Hardware, Model, Estimate, enums
│  │  │  ├─ memory.rs                Memory formula + 80% headroom rule
│  │  │  ├─ speed.rs                 Bandwidth-bound speed formula
│  │  │  ├─ classifier.rs            Device selection + RunWell/Tight/WontRun
│  │  │  ├─ recommendations.rs       Batch helper (unused by the command)
│  │  │  └─ tests.rs                 Estimator unit tests
│  │  └─ hardware/
│  │     └─ bandwidth.rs             RAM/GPU bandwidth formulas + NVML lookup
│  ├─ resources/catalog.json         Bundled model catalog (121 entries)
│  ├─ capabilities/default.json      Tauri permissions for the main window
│  ├─ icons/                         App icons (MSI requires icon.ico)
│  └─ tauri.conf.json                Window, bundle, resources, icons
├─ dist/                             Built frontend (gitignored)
├─ index.html                        HTML shell
├─ package.json                      npm scripts and dependencies
├─ vite.config.ts                    Dev server on fixed port 1420
└─ README.md                         This guide
```

> `src/components/ModelCard.tsx` and `Recommendations.tsx` are leftovers from an earlier API shape. They are not imported by `App.tsx`; see [§12.6](#126-render-real-cards-instead-of-raw-json) before reusing them.

---

## 5. Prerequisites

### Operating system

- **Windows 10 1809+ or Windows 11, x64.** GPU enumeration is Windows-only (`#[cfg(windows)]`); on other platforms the app compiles but reports zero GPUs.
- **WebView2 Evergreen Runtime.** Windows 11 includes it; Windows 10 usually has it via Edge. The MSI is configured to download the bootstrapper if it is missing (internet required at install time).

### Toolchain

| Tool | Version used | Notes |
|---|---|---|
| Node.js | 24.21.0 | Use Node 20.19+ or 22.12+ (Vite 8 requirement); LTS is fine |
| npm | 11.19.0 | Ships with Node |
| Rust | 1.99.1 stable, MSVC | Edition 2024 requires Rust 1.85+; use the `stable-x86_64-pc-windows-msvc` toolchain |
| Visual Studio Build Tools | 2022 | “Desktop development with C++” workload + Windows 10/11 SDK |
| WebView2 | 158.x on the dev machine | Runtime only; no SDK needed |

### Install (PowerShell)

```powershell
winget install OpenJS.NodeJS.LTS
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools `
  --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"

rustup default stable-x86_64-pc-windows-msvc
```

Verify:

```powershell
node --version      # v24.x or v22.x
npm --version
rustc --version     # 1.85+ stable, *-msvc
cargo --version
```

If `rustc` reports a GNU toolchain, switch it:

```powershell
rustup default stable-x86_64-pc-windows-msvc
```

### First-build network access

The first `npm install`, the WiX download used by the MSI bundler, and the WebView2 bootstrapper all need internet. Later builds are offline-capable.

---

## 6. Quick start (development)

From the repository root:

```powershell
npm ci
npm run tauri dev
```

- `npm ci` installs exactly the versions in `package-lock.json` (use `npm install` if you are intentionally updating dependencies).
- `npm run tauri dev` starts Vite on **http://localhost:1420** and opens the native window.
- The first Rust compile takes several minutes; later runs are incremental.
- Vite hot-reloads frontend changes. Rust changes trigger a recompile and app restart.

---

## 7. Build the Windows installer

```powershell
npm run tauri build
```

The command:

1. runs `npm run build` (`tsc && vite build`),
2. compiles Rust in release mode (LTO enabled; ~2–5 minutes),
3. bundles the MSI with WiX.

### Outputs (verified)

| Artifact | Path |
|---|---|
| Release executable | `src-tauri/target/release/local-llm-fit-checker.exe` |
| MSI installer | `src-tauri/target/release/bundle/msi/local-llm-fit-checker_0.1.0_x64_en-US.msi` |
| Bundled catalog copy | `src-tauri/target/release/resources/catalog.json` |
| Built frontend | `dist/` |

The MSI was **2.08 MiB** on 2026-11-30. It is small because WebView2 is not embedded; the installer downloads the bootstrapper when needed.

### Install and run

1. Double-click the MSI.
2. Because the installer is unsigned, Windows SmartScreen may warn: **More info → Run anyway**.
3. Follow the installer prompts (elevation may be requested).
4. Launch **local-llm-fit-checker** from the Start menu.
5. Uninstall via **Settings → Apps → Installed apps**.

---

## 8. Testing

### 8.1 Automated checks

Run these from the repository root before every demo:

```powershell
# 1. Rust unit tests (8 tests)
cargo test --manifest-path src-tauri/Cargo.toml

# 2. TypeScript type-check
npx tsc --noEmit

# 3. Frontend production build
npm run build

# 4. Full installer build (frontend build + Rust release compile + WiX bundling)
npm run tauri build
```

Expected:

| Check | Expected |
|---|---|
| `cargo test` | `8 passed; 0 failed` |
| `npx tsc --noEmit` | no output, exit 0 |
| `npm run build` | `✓ built`, JS ≈ 225 kB, CSS ≈ 2.3 kB |
| `npm run tauri build` | `Finished 1 bundle`, MSI path printed |

The tests cover:

- KV cache grows with context length.
- Speed scales linearly with bandwidth.
- Mixture-of-Experts models use active parameters when present.
- Adjustment multipliers change memory and speed independently.
- The classifier always returns a valid class.
- Catalog v2 `head_dim_k` is mapped to `head_dim`.
- KV-cache precision defaults to F16 (2 bytes).
- Auxiliary `MTP/` files are skipped.

**Not covered by automated tests:** DXGI/NVML hardware probing, catalog loading through `AppHandle`, the React UI, MSI installation, and the actual GPU/CPU throughput. Those are covered by the manual checklist below.

### 8.2 Manual smoke test

Run on the demo machine after installing the MSI.

| # | Action | Expected |
|---|---|---|
| 1 | Launch the app | Window opens; no blank screen; no error card |
| 2 | Read the CPU card | Brand string, physical cores, logical threads populated |
| 3 | Read the memory card | Total RAM plausible; used + available ≈ total |
| 4 | Read the GPU cards | Each physical adapter appears; software adapters are absent; VRAM shown |
| 5 | Click **Refresh** | Button shows “Scanning…”, then returns to “↻ Refresh”; values update |
| 6 | Watch the WebView console and the dev terminal | WebView: `Catalog loaded: Catalog version: …, models: 121`; terminal: coverage counters are 121/121 |
| 7 | Read recommendations | JSON array; on an 8 GB-or-larger NVIDIA GPU it is non-empty |
| 8 | Resize the window | Grid collapses to one column below 700 px |
| 9 | Close and relaunch | App starts cleanly; no stale error |
| 10 | Uninstall via Settings | Removes the app cleanly |

**Pass criteria for the demo:** items 1–6 and 8–10 always pass; item 7 passes on the chosen demo machine.

---

## 9. How the estimator works

All estimator code is in `src-tauri/src/estimator/`.

### 9.1 Memory

```text
KV cache = 2 × layers × kv_heads × head_dim × context_length × kv_bytes_per_element

GPU memory = file_size + KV cache + 1 GiB
CPU memory = file_size + KV cache + 768 MiB
```

- `kv_bytes_per_element` is 2 (F16) when the catalog does not specify it.
- The factor `2` in the KV formula accounts for key **and** value tensors.
- GPU overhead is larger because of CUDA/driver/context allocations.

A model is considered to fit with headroom only when:

```text
required_memory ≤ 0.80 × available_memory
```

The 20% reserve absorbs fragmentation, driver overhead, and other applications.

### 9.2 Speed

```text
bytes_per_token = active_parameters × bytes_per_parameter   (MoE)
                = file_size                                 (dense)

bytes_per_parameter = file_size ÷ parameters                (when available)

speed = (bandwidth_GB_s × 1e9 ÷ bytes_per_token) × 0.60
```

- `0.60` is the efficiency factor for real-world decode versus theoretical bandwidth.
- For dense models, every token streams the whole file, so speed is bandwidth ÷ file size.
- For MoE models, only active parameters are streamed; the catalog currently does not supply active-parameter counts, so MoE models are treated as dense (conservative).

### 9.3 Device selection

```text
if VRAM > 0 and GPU memory ≤ VRAM:        use GPU
else if RAM > 0 and CPU memory ≤ RAM:     use CPU
else:                                     WontRun
```

The classifier prefers the GPU and does not compare GPU vs CPU speed. If a GPU fits but is bandwidth-starved, it can be classified `Tight` even when the CPU would be faster.

### 9.4 Classification

| Class | Condition |
|---|---|
| `RunWell` | Memory fits with 20% headroom **and** speed ≥ 15 tok/s on GPU (≥ 8 tok/s on CPU) |
| `Tight` | A device fits, but headroom or speed is below the bar |
| `WontRun` | Neither GPU nor CPU has enough memory |

Only `RunWell` models are returned to the frontend. `Tight` and `WontRun` are counted in the terminal diagnostics but not shown in the UI.

### 9.5 Worked example

Take a 4.0 GB model with 32 layers, 8 KV heads, head dimension 128, context 4096, F16 KV:

```text
KV cache = 2 × 32 × 8 × 128 × 4096 × 2
         = 536,870,912 bytes (0.5 GiB)

GPU memory = 4.0 GB + 0.5 GiB + 1 GiB ≈ 5.6 GB
```

On an 8 GB GPU:

- 80% of 8 GB = 6.4 GB → memory fits.
- Speed = 300 GB/s ÷ 4.0 GB × 0.60 ≈ **45 tok/s** → above 15.
- Result: **RunWell**, `device = Gpu`.

On a 2 GB GPU:

- 5.6 GB > 2 GB → GPU rejected.
- CPU memory ≈ 5.3 GB; if available RAM is 6.4 GB, 80% = 5.1 GB → CPU also does not fit with headroom.
- Result: **WontRun** (or `Tight` with more RAM, but CPU speed is currently 0 — see below).

### 9.6 The CPU bandwidth gap

`to_estimator_hardware()` in `src-tauri/src/lib.rs` currently sets:

```rust
ram_bandwidth_gbps: 0.0,
```

Because `estimate_speed()` returns 0 when bandwidth is 0, **CPU-only models can never reach the 8 tok/s threshold**. Only NVIDIA GPUs get a non-zero bandwidth (via NVML). Consequences:

- On AMD/Intel GPUs, bandwidth is 0 → speed 0 → `Tight`.
- On machines without NVIDIA GPUs, the list is empty.
- The CPU fallback exists but is effectively disabled.

[§12.3](#123-enable-cpu-estimates-ram-bandwidth) shows how to fix it.

---

## 10. Catalog format and data pipeline

### 10.1 Location and lifecycle

| Stage | Path |
|---|---|
| Source of truth | `src-tauri/resources/catalog.json` |
| Dev runtime copy | `src-tauri/target/debug/resources/catalog.json` |
| Release runtime copy | `src-tauri/target/release/resources/catalog.json` |
| Installed app | `<install dir>/resources/catalog.json` |
| Resolved by Rust | `BaseDirectory::Resource` → `resources/catalog.json` |

The catalog is copied at build time by `tauri-build` because it is listed in `bundle.resources`. It is **not** read from the source tree at runtime.

Current catalog:

| Property | Value |
|---|---|
| Schema version | `2.0.0` |
| Catalog version | `2026.11.26.115423` |
| Generated at | 2026-11-26T11:54:23Z |
| Models | 121 files |
| Repositories | 5 |
| File sizes | 3.2 GB – 66.2 GB |
| Context lengths | 131,072 / 262,144 / 524,288 |
| Head dimensions | 128 (105 models), 64 (16 models) |
| Sharded entries | 2 BF16 models, `shard_count = 2`, one catalog record each |

### 10.2 Top-level schema

```json
{
  "schema_version": "2.0.0",
  "catalog_version": "2026.11.26.115423",
  "generated_at": "2026-11-26T11:54:23Z",
  "model_count": 121,
  "content_sha256": "…",
  "models": []
}
```

`content_sha256` is currently ignored by the loader. `model_count` is informational and not validated against `models.length`.

### 10.3 Model entry fields

| Field | Required by backend? | Used for |
|---|---|---|
| `id` | Yes (deserialization) | Identity |
| `repo_id` | Yes | Grouping, display |
| `file_name` | Yes | Grouping, shard detection |
| `download_url` | Yes | Future install flow (not used yet) |
| `file_size_bytes` | Yes | Memory and speed |
| `quantization` | Yes | Grouping, display |
| `model_name` | No | Display (falls back to repo name) |
| `layers` | **Yes** | KV cache |
| `kv_heads` | **Yes** | KV cache |
| `head_dim` **or** `head_dim_k` / `head_dim_v` | **Yes** | KV cache |
| `context_length` | **Yes** | Clamps selected context |
| `kv_bytes_per_element` | No (defaults to 2) | KV cache |
| `parameters` | No | Active parameters and bytes/parameter for MoE |
| `attention_heads`, `embedding_length` | No | Metadata |
| `downloads`, `license`, `last_modified` | No | Metadata |

If an estimator field is missing, that model is skipped with a terminal log line such as:

```text
Conversion failed for <model>: Missing head dimension: <model>
```

If a base field (`id`, `repo_id`, `file_name`, `download_url`, `file_size_bytes`, `quantization`) is missing or malformed, serde rejects the whole catalog and the UI shows a recommendations error card.

If `normalize_catalog` itself fails (incomplete shards, duplicate files), the whole command returns an error and the UI shows a recommendations error card.

### 10.4 Normalization rules

`src-tauri/src/catalog/normalize.rs`:

1. Skips files whose path contains a segment named `MTP` (auxiliary speculative-decoding files).
2. Groups files by `repo_id | quantization | filename stem`.
3. Shard handling is **intended** to parse `…-00001-of-00002.gguf` and validate that all shards are present and consistent. The current `shard_info()` parser splits on the last `-` before checking `-of-`, so standard shard names are treated as standalone records. The bundled catalog has one record per BF16 model (with the total file size), so this does not affect current results — fix the parser before adding per-shard records.
4. Sums `file_size_bytes` across the files of a group (for a multi-shard group, this is the total model size).
5. Picks the first available metadata value from the group.
6. Falls back to `head_dim_k` / `head_dim_v` for `head_dim`.
7. Defaults `kv_bytes_per_element` to `2` (F16).


### 10.5 Adding a model

1. Append an entry to `src-tauri/resources/catalog.json`.
2. Use a unique `id`, and keep `file_size_bytes` as a number.
3. Provide `layers`, `kv_heads`, `head_dim` (or `head_dim_k`/`head_dim_v`), and `context_length`.
4. Rebuild (`npm run tauri build`) or copy the file to the dev resource directory and restart.
5. Check the terminal: `Complete metadata` should increase.


> The catalog is data, not code. If you regenerate it from a script, keep the field names in sync with `src-tauri/src/catalog/types.rs`.

---

## 11. Customization cookbook

* 11.1 Change the context size
* 11.2 Tune the estimator
* 11.3 Enable CPU estimates (RAM bandwidth)
* 11.4 Add GPU bandwidth for AMD/Intel
* 11.5 Show catalog version in the UI
* 11.6 Render real cards instead of raw JSON
* 11.7 Sort and limit recommendations
* 11.8 Rebrand the app
* 11.9 Add a new Tauri command
* 11.10 Packaging and branding
* 11.11 Add tests

---

## 12. Command cheat sheet

| Task | Command |
|---|---|
| Install dependencies | `npm ci` |
| Run the desktop app | `npm run tauri dev` |
| Run the web UI only (backend calls fail) | `npm run dev` |
| Type-check | `npx tsc --noEmit` |
| Build the frontend | `npm run build` |
| Preview the built frontend | `npm run preview` |
| Run Rust tests | `cargo test --manifest-path src-tauri/Cargo.toml` |
| Run one Rust test | `cargo test --manifest-path src-tauri/Cargo.toml maps_head_dim_k` |
| Build the MSI | `npm run tauri build` |
| Regenerate icons | `npm run tauri icon path\to\icon.png` |
| Show Tauri environment | `npx tauri info` |
| Clean rebuild | `Remove-Item -Recurse -Force src-tauri\target, node_modules, dist; npm ci` |
| Check port 1420 | `Get-NetTCPConnection -LocalPort 1420` |
