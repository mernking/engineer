<p align="center">
  <img src="assets/logo.svg" alt="Engineer logo" width="140" height="140">
</p>

<h1 align="center">Engineer</h1>

<p align="center">
  <strong>Open-source engineering simulation platform</strong><br>
  Design, program, simulate, and virtually commission complete mechatronic systems — robotics first.
</p>

<p align="center">
  <a href="https://github.com/mernking/engineer/stargazers"><img src="https://img.shields.io/github/stars/mernking/engineer?style=social" alt="GitHub stars"></a>
  <img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License: MIT OR Apache-2.0">
  <img src="https://img.shields.io/badge/rust-1.95%2B-orange?logo=rust" alt="Rust 1.95+">
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-lightgrey" alt="Platforms: Linux, Windows, macOS">
  <img src="https://img.shields.io/badge/status-in%20active%20development-brightgreen" alt="Status: in active development">
</p>

<p align="center">
  <img src="docs/assets/screenshot.png" alt="Engineer desktop application: 3D viewport with grid and axes, scene explorer, properties panel, console, and timeline" width="900">
</p>

## What is Engineer?

Engineer is a cross-platform, extensible **robotics simulation studio** built from scratch in Rust — not a fork of an existing simulator. It combines a Bevy-powered 3D viewport with an egui desktop interface, a shared simulation core, compiled robot programming (C++, C, Python, and Rust — one motor protocol), and — on the roadmap — an internal AI agent, CLI/MCP interfaces, and physics powered by **MuJoCo** (robots/humanoids) and **Project Chrono** (gears, powertrains, tracked vehicles), coupled in lockstep with real MCU firmware.

The interface follows a strict visual system: a monochrome foundation with a single user-configurable accent color, semantic design tokens, and status that never relies on color alone.

## Features (implemented today)

- **Desktop application** — Bevy window + egui shell: menu bar, dockable Scene Explorer / Properties / Console / Timeline panels, status bar, persistent layout.
- **3D viewport** — Bevy PBR pipeline rendered to a texture inside egui; orbit/pan/zoom, camera presets (Iso/Top/Front/Right), perspective/orthographic, engineering grid + RGB axes, Fit-to-model.
- **Robotics foundation** — URDF import (meshes via STL/OBJ, `package://` resolution, diagnostics), forward kinematics with joint-limit clamping, multi-robot world, viewport picking.
- **Joint control** — per-joint sliders with limits and locks; every movable joint is already driven through one uniform value path (the motor API lands with the programming SDK).
- **Timeline** — keyframed joint animation with scrub, playback, speed control; keyframes save with the project.
- **Inverse kinematics** — damped-least-squares position IK (limit-aware), target gizmo with Alt-drag posing in the viewport.
- **Preferences dialog** — sidebar categories (General / Layout / Graphics) with search, named profiles (save/load/import), density, monochrome intensity, viewport settings, and an explicit project-appearance override. Textured materials are **off by default** (flat grayscale); enable URDF colors in Graphics.
- **Theming** — dark/light/system modes, one configurable accent with WCAG contrast derivation, semantic tokens throughout.

## Roadmap

| Milestone | Scope |
|---|---|
| M19 | C++ programming environment (SDK, compiler, editor, isolated execution; universal motor API) |
| M20 | C programming environment |
| M21 | **Internal AI agent** — Anthropic/OpenAI-compatible APIs with your key; scene control, code writing/compiling, screenshots, permissions |
| M22 | CLI + MCP server on the shared tool registry |
| M23 | Physics foundation + MuJoCo (robots/humanoids) |
| M24 | Project Chrono (gears, powertrains, tracked vehicles) |
| M25 | Chrono ↔ MuJoCo coupling (shared clock, force exchange) |
| M26 | Firmware lockstep co-simulation (QEMU ESP32/STM32) |
| M27 | Multi-physics: ngspice circuits, Elmer FEM thermal/EM, wear model |
| M28 | Engineering expansion (mechanical/electrical/embedded/virtual commissioning) |

Every physics domain will be individually switchable in Settings — disable heat, MCU, or electronics on weak hardware and keep the tools you need. Full plan: [`docs/ROADMAP.md`](docs/ROADMAP.md).

## Architecture

```
engineer/
├── apps/engineer-desktop/   # Bevy + egui desktop app (Linux first)
├── crates/
│   ├── engineer-core/       # domain model, URDF, FK/IK, tokens — no bevy, no egui
│   ├── engineer-scene/      # Bevy viewport: cameras, grid, robot spawning, picking
│   └── engineer-ui/         # egui shell, panels, Preferences, theme application
├── examples/robots/         # sample URDF arms (3-DOF and 6-DOF)
└── docs/                    # specs, milestones, ADRs, roadmap
```

Key decisions are recorded as ADRs in [`docs/adr/`](docs/adr/) — including why Bevy hosts the window with egui as chrome rendering into a texture viewport, and why the egui context is attached explicitly.

| Component | Technology |
|---|---|
| Language | Rust (edition 2024) |
| 3D / engine | Bevy 0.20 (wgpu underneath) |
| GUI | egui 0.36 via bevy_egui |
| Robot models | URDF (urdf-rs), STL/OBJ meshes |
| Kinematics | Custom FK + damped-least-squares IK (glam) |
| Physics (planned) | MuJoCo + Project Chrono, CPU-first |
| Agent (planned) | Anthropic / OpenAI-compatible APIs, user-provided key |

## Quick start

```bash
git clone https://github.com/mernking/engineer.git
cd engineer
cargo run -p engineer-desktop   # launches the desktop app (Linux first)
cargo test --workspace          # 125+ tests
```

In the app: **File > Load Sample Robot** (or Open URDF…), drag joints in the Properties panel, pose with Inverse Kinematics, record motion on the Timeline tab.

> **Development note:** first builds compile all of Bevy and take a while on modest hardware. If the disk fills up with build artifacts, `python3 scripts/prune_target.py` reclaims space safely.

## Project status

Milestones M14–M18 are complete (foundation, URDF/FK/joint control, timeline, IK, UI completeness). See [`docs/MILESTONES.md`](docs/MILESTONES.md) for the full history and [`docs/STATUS.md`](docs/STATUS.md) for current state.

## License

Dual-licensed under MIT **or** Apache-2.0 — see [`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE). Dependency licenses are reviewed per milestone (ADR-gated).

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=mernking/engineer&type=Date)](https://star-history.com/#mernking/engineer&Date)

---

<p align="center">
  Engineer — simulate it before you build it.
</p>
