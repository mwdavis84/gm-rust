# CrabMe on Linux

Linux builds are unverified. The OAuth listener is missing. Use a debug build for the [sample conversations](guide.md) and reserve the release package for checking desktop integration.

After [setting up Rust and native dependencies](toolchain.md), run this from a graphical session.

```sh
cargo run --locked --no-default-features
```

The Iced build enables both Wayland and X11. Try resizing through the [three layouts](screenshots.md) and opening a conversation in its own window with Ctrl+O. MP4 playback uses the system player.

## Stage the launcher and icons

```sh
sh scripts/package-desktop.sh
```

The [script](../scripts/package-desktop.sh) stages a signed-out release under `target/release/CrabMe-linux/`. It leaves installation to you. To install for the current user, copy both trees under the same prefix. These commands replace matching files if already installed.

```sh
mkdir -p ~/.local/bin ~/.local/share
cp -R target/release/CrabMe-linux/bin/. ~/.local/bin/
cp -R target/release/CrabMe-linux/share/. ~/.local/share/
```

Ensure the desktop session has `~/.local/bin` on its PATH. If the launcher cannot find CrabMe, check `command -v CrabMe` and the [desktop entry](../assets/CrabMe.desktop). The executable, icon name, Wayland app ID and X11 window class use the same capitalization. The icons live under `share/icons/hicolor`.

Launching the package should show the welcome screen. Check the launcher icon and window grouping. The notification backend uses notify-rust and tracks alerts for the running session. Live alerts require a connected account.
