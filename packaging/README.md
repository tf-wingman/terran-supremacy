# Terran Supremacy installers

## Install and launch

Choose the file built for your system. Run the matching command in the package directory with only one version of that package present.

| System | Install command |
| --- | --- |
| Arch Linux x86-64 | `sudo pacman -U ./terran-supremacy-*.pkg.tar.zst` |
| Ubuntu 26.04 amd64 | `sudo apt install ./terran-supremacy_*ubuntu*_amd64.deb` |
| Debian 13 amd64 | `sudo apt install ./terran-supremacy_*+deb13_amd64.deb` |
| Fedora 45 x86-64 | `sudo dnf install ./terran-supremacy-*.fc45.x86_64.rpm` |
| macOS on Apple silicon | `sudo installer -pkg ./terran-supremacy-*-macos-arm64.pkg -target /` |

Linux packages require a Vulkan driver for the native editor. On Debian 13, enable the PostgreSQL community APT repository before installation so APT can resolve `postgresql-18`. The Debian `postgresql-common` package includes the setup tool at `/usr/share/postgresql-common/pgdg/apt.postgresql.org.sh`.

On macOS, install Postgres.app with version 18 in Applications or use Homebrew's `postgresql@18`. The app bundle is ad hoc signed. The local installer has no Developer ID signature or notarization. The Codex and OpenCode workers require Linux and Bubblewrap.

Open **Terran Supremacy** from the application menu or run `terran-supremacy` as your regular user. On macOS the command is in `/usr/local/bin`. For browser mode run `terran-supremacy --web` and visit http://127.0.0.1:7420/

Each user gets a private PostgreSQL cluster and projects under `${XDG_STATE_HOME:-$HOME/.local/state}/terran-supremacy-v2`. The launcher starts and stops that cluster. Set `TERRAN_DATABASE_URL` to use a dedicated PostgreSQL 18+ database instead. For optional voice and search, set `OPENAI_API_KEY` in the launch environment.

## Rebuild a package

Use the Rust toolchain and build dependencies in the flight manual. Install the native packaging tools for the target host. Arch needs `makepkg` and `fakeroot`, Debian and Ubuntu need `dpkg-dev`, Fedora needs `rpm-build`, and macOS needs Xcode command line tools.

From the same source revision, build the browser assets once with `scripts/web` and copy `web/pkg/` to each build tree. Run `scripts/package` on each target. It builds the release binaries with the lockfile and writes the installer to `/srv/build/terran-supremacy/packages/`. Pass a writable output directory as the first argument to change that location.

## Test an installed copy

Run `scripts/test-package` in a desktop session. On a headless Linux host, install Xvfb, xauth and Mesa's software Vulkan driver, then run `xvfb-run -a -s "-screen 0 1600x960x24" scripts/test-package`.

The test starts a disposable private cluster, downloads the web assets, saves a change, restarts in native mode and verifies the saved data, a rendered frame and shutdown. Set `TERRAN_TEST_FRAME` to an absolute PNG path to keep the frame. The test requires no AI account.
