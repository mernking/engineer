# Engineer

Open-source engineering simulation platform (Rust). Initial focus: robotics.

See `docs/MILESTONES.md` for phase/milestone status. See `note.md` for the full specification.

## Build

```sh
cargo build
```

Binaries: `engineer-desktop`, `engineer-cli`, `engineer-mcp`.

## Run desktop

```sh
./target/debug/engineer-desktop
```

Place a `robot.urdf` next to the binary (sample provided).
