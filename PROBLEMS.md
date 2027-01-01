# Engineer — Problems & Known Issues

Running list of known problems, limitations, and follow-ups. Add new
entries as they are found; check them off when fixed. Milestone context
lives in `docs/ROADMAP.md` / `docs/TASKS.md`.

Last updated: 2027-01-01

## Build / environment

### P-001 — MuJoCo needs `MUJOCO_DOWNLOAD_DIR` + `LD_LIBRARY_PATH` (M23)
Anything linking `engineer-mujoco` (desktop, tests) requires
`MUJOCO_DOWNLOAD_DIR=/path/to/dir` at build time (build script downloads
MuJoCo 3.17 there) and that dir's `lib/` on `LD_LIBRARY_PATH` at run
time. CI/local docs should set both; a `direnv`/`.cargo/config` wrapper
would remove the footgun. **Status: open.**

### P-002 — Disk fills from `target/` (recurring)
Bevy dev builds are large; linker bus-errors appear at 100% disk.
Mitigation: `python3 scripts/prune_target.py` (keep 2 newest artifact
hashes per crate). **Status: mitigated, recurring.**

## Desktop / UI

### P-003 — Dock dragging needs live verification
Draggable panel docking was fixed at the code level (real
`Sense::drag` grips + payload on `drag_started`) but cannot be driven
headlessly (no xdotool here). Verify by hand: drag a panel header grip
to an edge; confirm strips appear and the panel follows. **Status: open
(needs manual QA).**

### P-004 — Settings pages need a visual once-over
Preferences pages were restacked vertically (Assistant page sections
previously sat side-by-side). Needs a human glance at every page
(General/Layout/Graphics/Assistant/Physics) at small window sizes.
**Status: open (needs manual QA).**

### P-005 — `viewport.screenshot` tool is a stub
Returns a structured `unavailable` result in desktop, CLI, and MCP.
Real capture needs the Bevy renderer's viewport image → PNG (desktop)
or a headless render path (M22+). **Status: open.**

### P-006 — Ask-mode approvals: one at a time
Permission gating parks one tool call for Approve/Deny; further gated
calls are refused with a structured result until the pending one is
resolved. Acceptable for now; a queue would be nicer. **Status: open
(minor).**

## Physics

### P-007 — Servo gains are untuned defaults
The MJCF converter emits kp=50/kv=10 for every joint. Stiff/light or
heavy links will be sluggish or oscillatory. Per-joint gain derivation
from URDF effort/limits (or a Settings override) is follow-up work.
**Status: open.**

### P-008 — Torque mode via `qfrc_applied` is approximate
MuJoCo position servos hold position while torque commands apply as
generalized forces; a cleaner model is per-joint torque actuators
switched by mode. Matters once Chrono coupling (M25) needs honest
torque exchange. **Status: open.**

### P-009 — Chrono FFI build is heavy (M24)
Project Chrono has **no prebuilt binaries** on GitHub (source-only) and
the PyPI `pychrono` wheel is an 11 KB stub; the real `pychrono` needs
conda (not installed). So M24 builds Chrono core+vehicle from source
via CMake (CPU subset, no CUDA/MKL) into `third_party/chrono-install`
(gitignored), linked via a `CHRONO_DIR` env like MuJoCo's
`MUJOCO_DOWNLOAD_DIR`. First build is long and needs disk headroom
(see P-002); run it only when the machine is otherwise idle.
**Status: open (deferred until machine idle).**

## Agent / tools

### P-010 — Agent loop has no streaming tokens
Assistant text arrives per-turn, not token-streamed. Providers already
support streaming in principle; the loop buffers full responses.
**Status: open (minor).**

### P-011 — MCP session is in-memory only
`engineer-mcp` keeps project/joint state for the server's lifetime;
no persistence across restarts (by design — `project.open/save` move
state to disk explicitly). **Status: by design.**
