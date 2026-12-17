# CrabMe on Linux

Linux builds are unverified. Use a debug build for the [sample conversations](guide.md) and the release package for desktop integration and [sign-in](#sign-in).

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

## Sign-in

GroupMe redirects to the [relay page](../relay/README.md), which opens a `crabme://` link. The desktop entry declares `x-scheme-handler/crabme` and passes the link as `%u`. After installing the entry, make CrabMe the handler once.

```sh
xdg-mime default CrabMe.desktop x-scheme-handler/crabme
```

The browser asks before opening CrabMe. The new process passes the link to the waiting window through a socket in `$XDG_RUNTIME_DIR/crabme`, or a private directory under the temporary directory, then exits. Only your account can open that directory. A link that arrives when no sign-in is waiting is ignored and CrabMe opens normally.

CrabMe remembers sign-in in the Secret Service (GNOME Keyring or KWallet) over D-Bus. Without a running Secret Service, sign-in still works but is not remembered. CrabMe never falls back to a file. **Sign out** removes the stored token.

Launching the package should show the welcome screen. Check the launcher icon and window grouping. The notification backend uses notify-rust and tracks alerts for the running session. Live alerts require a connected account.
