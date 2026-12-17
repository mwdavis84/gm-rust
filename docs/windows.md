# CrabMe on Windows

Install the [MSVC build tools](toolchain.md). For a local demo run `cargo run --locked --no-default-features`. To build a signed-out executable with the GroupMe adapter, run the following from the repository root.

```powershell
cargo build --locked --release --bin CrabMe
```

The output is `target/release/CrabMe.exe`. The [build script](../build.rs) embeds the icon and product metadata.

## Development sign-in

Follow the [OAuth setup steps](../README.md#connect-to-groupme-on-windows). The environment variable takes precedence over the client ID file. The [listener](../crates/groupme/src/oauth/windows.rs) looks for Cargo.toml three levels up from the executable, so use `GROUPME_CLIENT_ID` if you move the binary or change the target layout.

Debug builds start with local data. Select **Sign in with GroupMe** to open the welcome screen. Release builds open there directly. Review the policies and agree to the terms before starting browser sign-in. Only debug builds offer **Back to local chats**.

To isolate browser and certificate problems, close any active sign-in flow and run this check instead of the desktop flow.

```powershell
cargo run --locked -p groupme-service --bin oauth-check
```

After you type AGREE, the check opens the default browser, receives the callback on IPv4 or IPv6 loopback and verifies the token with `GET /v3/users/me`. It never prints account details or tokens. The Windows listener uses Schannel and the current user's certificate store. No private key export is needed.

Returning users can receive an authorization code with matching state. The app sends a PKCE S256 challenge and exchanges the code and verifier at GroupMe's HTTPS token endpoint. Both the initial direct-token path and the returning-user code path have been observed in Windows testing. Provider enforcement of PKCE has not been established.

[GroupMe's documented flow](https://dev.groupme.com/tutorials/oauth) passes a bearer token in the HTTPS redirect query. Keep the address bar private. The listener checks a one-time browser cookie, validates state when returned, suppresses caching and replaces the browser history entry. API requests use the token header. This is a development callback, pending a production auth and [API terms](https://dev.groupme.com/terms) review. Local sign-out drops the session without revoking the authorization at GroupMe.

If the callback fails, check the registered URL character for character, confirm that port 47831 is available on loopback and verify the certificate in the same Windows account running CrabMe. The [local TLS test](testing.md) exercises the listener without contacting GroupMe.

## What stays on disk

The [cache](../crates/groupme/src/cache.rs) stores account-specific data under `%LOCALAPPDATA%\CrabMe\cache-v1` on Windows. When first opened, it moves the previous version's cache, including read markers, if no CrabMe cache exists. It contains plaintext profile, group, recent message and reaction data and downloaded images. File names and account directories are hashed. **Sign-out leaves the cache on disk.** Close the app and delete this directory to remove all cached accounts. The OAuth token stays in memory.

The cache has a 192 MiB limit per account. Group metadata is reused for two minutes, the PowerUp catalog for a day, and downloaded assets for up to three days. A chat can show its cached newest page immediately while refreshing. Messages and group previews expire after 24 hours. The last-read marker file persists until you delete the cache. Expired files are pruned on account open and writes. Successful writes invalidate the affected snapshots. The app always verifies the signed-in identity before opening its cache.

## Notifications

[Desktop notifications](../src/notifications.rs) are triggered by new incoming messages while the app is running. A focused window showing the relevant conversation suppresses the alert. Reading the latest message clears that conversation’s desktop alerts. **Mark all read** clears alerts for the current account’s chats. Windows can clear grouped notifications from earlier sessions. The OS may display previews on the lock screen. Windows registers the per-user application identity `HKCU\Software\Classes\AppUserModelId\CrabMe.Desktop`. Avatar thumbnails are stored in `%LOCALAPPDATA%\CrabMe\notifications` and pruned after a week when new thumbnails are written. Signing out leaves these files and delivered notifications in place.

## Camera and video

On Windows 11 with Windows Camera installed, choose **+ → Camera** for native photo and video capture. Unpackaged builds use [the Windows App SDK picker protocol](https://github.com/microsoft/WindowsAppSDK/blob/main/dev/Interop/CameraCaptureUI/CameraCaptureUI/CameraCaptureUI.cpp) with scoped temporary JPEG and MP4 files. The protocol is an implementation detail and can change with Windows Camera updates. Accept the capture to add it to the draft. Cancel to return without attaching anything. When you press **Send**, the client waits for [GroupMe’s video service](https://groupme-js.github.io/GroupMeCommunityDocs/api/uploads/video/) to finish processing each video and return its poster before posting. Local-only mode keeps the original clip in memory.

On Windows, selected and captured MP4s open in the trim editor. Drag either end of the timeline to adjust the selection, or scrub between them to preview a frame. Tab to a handle and use the arrow keys for 0.1-second adjustments, or hold Shift for whole seconds. Press Play to resume. **Trim video** renders the selection at the original resolution. **Attach video** keeps an unedited clip unchanged. The editor checks the source duration and selection bounds. No fixed service duration limit was verified. Other platforms attach in-limit MP4s unchanged.

See [media playback](media.md) and [Windows integration tests](testing.md) for player behavior and fixture checks.
