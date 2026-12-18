# CrabMe on Windows

Install the [MSVC build tools](toolchain.md). For a local demo run `cargo run --locked --no-default-features`. To build a signed-out executable with the GroupMe adapter, run the following from the repository root.

```powershell
cargo build --locked --release --bin CrabMe
```

The output is `target/release/CrabMe.exe`. The [build script](../build.rs) embeds the icon and product metadata.

## Development sign-in

Follow the [setup steps](../README.md#connect-to-groupme). Environment variables take precedence over the `.local` files. [Sign-in](../crates/groupme/src/oauth.rs) looks for Cargo.toml three levels up from the executable, so set `GROUPME_CLIENT_ID` and `GROUPME_CALLBACK_URL` if you move the binary or change the target layout.

When sign-in starts, CrabMe registers itself for `crabme://` links under `HKCU\Software\Classes\crabme`, pointing at the running executable. No administrator rights are needed. The browser opens GroupMe. GroupMe redirects to the [relay page](../relay/README.md), which opens `crabme://oauth/callback`. Windows starts a second CrabMe process for that link. It passes the link to the waiting window over a named pipe that only your account can write to, then exits without opening a window. A link that arrives when no sign-in is waiting is ignored and CrabMe opens normally. Delete the `crabme` key to remove the handler.

Debug builds start with local data. Select **Sign in with GroupMe** to open the welcome screen. Release builds open there directly. Review the policies and agree to the terms before starting browser sign-in. Only debug builds offer **Back to local chats**.

To isolate browser and relay problems, close any active sign-in flow and run this check instead of the desktop flow.

```powershell
cargo run --locked -p groupme-service --bin oauth-check
```

After you type AGREE, the check opens the default browser, receives the callback through the relay and verifies the token with `GET /v3/users/me`. It neither reads nor saves the remembered sign-in, and never prints account details or tokens. Its last line says whether GroupMe returned the token directly or an authorization code, and whether state came back. While it runs, `crabme://` links open the check. The next sign-in from CrabMe points them back at CrabMe.

Returning users can receive an authorization code with matching state. The app sends a PKCE S256 challenge and exchanges the code and verifier at GroupMe's HTTPS token endpoint. Both the initial direct-token path and the returning-user code path have been observed in Windows testing. Provider enforcement of PKCE has not been established.

[GroupMe's documented flow](https://dev.groupme.com/tutorials/oauth) passes a bearer token in the HTTPS redirect query. The relay host receives it in the request line, so keep its request logging off. The relay forwards only the token, code, state and error values, strips them from the address bar and sets no-store, no-referrer and a hash-only content security policy. CrabMe accepts one callback, only while its own sign-in waits (up to four minutes), and requires matching state with any authorization code. GroupMe may omit state from the direct-token redirect, so a token without state is still accepted during that wait. API requests use the token header. Pending a production auth and [API terms](https://dev.groupme.com/terms) review.

## Remembered sign-in

After a browser sign-in, CrabMe verifies the token with `GET /v3/users/me` and stores it in Windows Credential Manager as a generic credential for the `CrabMe` service and `groupme-token` account. Credential Manager protects it with your Windows sign-in. At launch, release builds check the stored token with GroupMe before showing chats. A 401 or 403 removes the token and shows the welcome screen. While you use CrabMe, five consecutive 401 responses within ten minutes to requests made with the token also remove it, stop live updates and return to the welcome screen with "GroupMe ended this session. Sign in again." A success resets the count. Other errors, including 403, which GroupMe also uses for permission denied on a group, don't count. If GroupMe can't be reached, the token is kept and **Sign in** tries it again without the browser. Debug builds start with sample chats, and **Sign in** reuses the stored token. **Sign out** removes the token but does not revoke the authorization at GroupMe. To revoke it, change your GroupMe password or remove CrabMe from your GroupMe account's connected apps.

If the callback fails, check the registered URL character for character against `GROUPME_CALLBACK_URL`, open the relay URL to confirm it strips the query, and confirm that `HKCU\Software\Classes\crabme\shell\open\command` names the CrabMe executable you are running.

## What stays on disk

Local inbox settings survive sign-out. Close CrabMe and remove `%LOCALAPPDATA%\CrabMe\inbox.json` to clear all accounts’ pins, folders, archives and notification preferences. This file contains account and conversation IDs, folder assignments, pin order and archived message IDs and timestamps in plain text. It excludes draft text and message bodies.

The [cache](../crates/groupme/src/cache.rs) stores account-specific data under `%LOCALAPPDATA%\CrabMe\cache-v1` on Windows. When first opened, it moves the previous version's cache, including read markers, if no CrabMe cache exists. It contains plaintext profile, group, recent message and reaction data and downloaded images. File names and account directories are hashed. **Sign-out leaves the cache on disk.** Close the app and delete this directory to remove all cached accounts. The OAuth token stays in memory and Credential Manager, never in the cache.

The cache has a 192 MiB limit per account. Group metadata is reused for two minutes, the PowerUp catalog for a day, and downloaded assets for up to three days. A chat can show its cached newest page immediately while refreshing. Messages and group previews expire after 24 hours. The last-read marker file persists until you delete the cache. Expired files are pruned on account open and writes. Successful writes invalidate the affected snapshots. The app always verifies the signed-in identity before opening its cache.

## Notifications

[Desktop notifications](../src/notifications.rs) are triggered by new incoming messages while the app is running. A focused window showing the relevant conversation suppresses the alert. Reading the latest message clears that conversation’s desktop alerts. **Mark all read** clears alerts for the current account’s chats. Windows can clear grouped notifications from earlier sessions. The OS may display previews on the lock screen. Windows registers the per-user application identity `HKCU\Software\Classes\AppUserModelId\CrabMe.Desktop`. Avatar thumbnails are stored in `%LOCALAPPDATA%\CrabMe\notifications` and pruned after a week when new thumbnails are written. Signing out requests removal of generated thumbnails and clears CrabMe’s Windows notification history. Sender-only and generic previews skip avatar downloads. System notification settings can override sounds.

## Camera and video

On Windows 11 with Windows Camera installed, choose **+ → Camera** for native photo and video capture. Unpackaged builds use [the Windows App SDK picker protocol](https://github.com/microsoft/WindowsAppSDK/blob/main/dev/Interop/CameraCaptureUI/CameraCaptureUI/CameraCaptureUI.cpp) with scoped temporary JPEG and MP4 files. The protocol is an implementation detail and can change with Windows Camera updates. Accept the capture to add it to the draft. Cancel to return without attaching anything. When you press **Send**, the client waits for [GroupMe’s video service](https://groupme-js.github.io/GroupMeCommunityDocs/api/uploads/video/) to finish processing each video and return its poster before posting. Local-only mode keeps the original clip in memory.

On Windows, selected and captured MP4s open in the trim editor. Drag either end of the timeline to adjust the selection, or scrub between them to preview a frame. Tab to a handle and use the arrow keys for 0.1-second adjustments, or hold Shift for whole seconds. Press Play to resume. **Trim video** renders the selection at the original resolution. **Attach video** keeps an unedited clip unchanged. The editor checks the source duration and selection bounds. No fixed service duration limit was verified. See [portable video export](features/video-export.md) for GIFs, poster frames and additional MP4 edits.

See [media playback](media.md) and [Windows integration tests](testing.md) for player behavior and fixture checks.
