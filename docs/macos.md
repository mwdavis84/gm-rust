# CrabMe on macOS

macOS builds are unverified. macOS delivers `crabme://` sign-in links as Apple Events, which CrabMe does not handle yet, so GroupMe sign-in is unavailable. Once handled, the bundle will also need a `CFBundleURLTypes` entry for `crabme`. Remembered sign-in would use the login Keychain. Use a debug build to explore chats. After [installing the toolchain](toolchain.md), run the following on a Mac.

```sh
cargo run --locked --no-default-features
```

Try Cmd+C on selected message text and Cmd+V with a bitmap in the composer. Videos open in the system player. See the [fixture guide](guide.md) for other checks.

## Check the app bundle

```sh
sh scripts/package-desktop.sh
open target/release/CrabMe.app
```

The [packaging script](../scripts/package-desktop.sh) copies the release binary and [Dock icon](../assets/branding/CrabMe.icns) into the bundle, writes the version from Cargo.toml and validates Info.plist with `plutil`. The bundle identifier is `app.crabme.desktop`. The script does not sign or notarize the bundle.

Expect the welcome screen in this release build. Check the Dock icon and open **Terms** or **Privacy** to verify the embedded documents. For notification testing with a connected account, the macOS backend requires the bundled app and notification permission. Local previews cannot verify live alerts.
