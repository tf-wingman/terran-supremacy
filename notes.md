# Terran Supremacy development handoff

Start with the [game design](README.md) and [locked stack](DIRECTIVES/SPECS/STACKS.MD).
Build the native Bevy desktop game first. The web build follows. The CLI is
deferred. This checkout contains design documents only. No game build or
database migration has run yet.

## What was checked on the original machine

These results apply to the original Arch Linux machine. Repeat the checks
on the destination before installing packages.

- Vulkan detected the NVIDIA RTX 4090 Laptop GPU. About 145 GB of disk space
  was free in the workspace.
- The Wayland, X11, ALSA and udev development libraries were present, along
  with GCC, Clang, CMake, pkgconf and the Vulkan loader.
- Rust stable and the `wasm32-unknown-unknown` target were installed.
  Codex and OpenCode executables were present. Agent connections are untested.
- PostgreSQL 18 accepted connections. The `adjutant` login role was missing.
  The database setup below was suggested but has not been run.
- Bluetooth was active and PipeWire was installed. The development account
  had a terminal-only session with no Wayland display, visible microphone
  or detected PlayStation controller. Gameplay testing is still pending.

## On the destination machine

Run these checks as the development user. Use a terminal inside that user's
KDE Plasma Wayland session for graphics and audio checks.

```bash
id -un
echo "$XDG_SESSION_TYPE $WAYLAND_DISPLAY"
df -h .
pacman -Q base-devel gcc make cmake clang pkgconf wayland wayland-protocols \
  libxkbcommon libx11 libxcursor libxrandr libxi systemd-libs alsa-lib \
  pipewire pipewire-alsa wireplumber vulkan-icd-loader vulkan-tools postgresql
pkg-config --modversion wayland-client xkbcommon libudev alsa
vulkaninfo --summary
wpctl status
rustup show
command -v codex opencode
pg_isready
```

### Administrator setup

The development account has no sudo access. Ask the machine administrator
to install any missing system dependencies, verify the Vulkan driver for
that machine's GPU and ensure the local PostgreSQL server is running.

For a fresh setup with the Linux account `adjutant`, the administrator can
run the following commands. Substitute the destination development username
in both commands if it differs. Skip creation of an existing role or database
and verify its ownership and permissions before reusing it.

```bash
sudo -u postgres createuser --no-superuser --no-createdb --no-createrole adjutant
sudo -u postgres createdb --owner=adjutant terran_supremacy
```

As the development user, verify access through the local PostgreSQL socket.

```bash
psql -X -w -d terran_supremacy -c 'SELECT current_user, current_database();'
```

If authentication fails, check the host's local PostgreSQL authentication
policy with the administrator. Keep credentials outside Git. Use a dedicated
Terran Supremacy database independent of Wingman and player projects.

### Setup without sudo

- Use rustup for stable Rust and Cargo. If needed for the web build, run
  `rustup target add wasm32-unknown-unknown`.
- Install project-specific WASM tooling and SQLx CLI as needed once the
  Cargo workspace exists. Fetch Bevy and other Rust dependencies with Cargo.
- Set up local agent connections, Whisper models and project configuration
  under the development account. Keep models and runtime data outside Git.

### Before the first playtest

Connect a DualShock 4 or DualSense by USB or Bluetooth. Select a working
microphone in KDE and verify it appears under Sources in `wpctl status`.
Run the game from the same active Wayland session. Test both sticks, buttons,
voice capture and spoken replies without keyboard, mouse or trackpad input.
