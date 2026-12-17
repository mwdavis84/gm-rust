# CrabMe [![CI](https://github.com/mwdavis84/gm-rust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/mwdavis84/gm-rust/actions/workflows/ci.yml)

An unofficial desktop chat prototype in Rust and Iced. The layout is inspired by GroupMe for Windows 10. Windows is the first test platform.

CrabMe is powered by GroupMe®. GroupMe and Microsoft did not build or endorse it.

[Privacy Policy](PRIVACY.md) · [Terms and Conditions](TERMS.md) · [MIT License](LICENSE) · [GroupMe Terms](https://groupme.com/terms)

The desktop client embeds both Markdown policies at build time. Open **Terms** or **Privacy** on the welcome screen or in the sidebar. The MIT license covers original project work. Dependencies and third-party assets retain their own terms. It grants no GroupMe API access, credentials, content or trademark rights. Register your own app and review the [GroupMe API License Agreement](https://dev.groupme.com/terms) before connecting a build.

**Sign-in currently requires Windows and the OAuth setup below.** Release builds start signed out, without sample data. On other platforms use a debug build for local testing. Do not put credentials, callback URLs, chat content or private screenshots in public issues.

## Desktop builds

- **Windows** — `cargo build --locked --release --bin CrabMe` creates `target/release/CrabMe.exe` with its icon and product metadata embedded.
- **macOS** — Run `sh scripts/package-desktop.sh` on a Mac, then open `target/release/CrabMe.app` to use the bundled Dock icon.
- **Linux** — Run `sh scripts/package-desktop.sh` on Linux. Install the staged `bin` and `share` trees from `target/release/CrabMe-linux` under a common prefix such as `~/.local`. The desktop session needs that prefix's `bin` on its PATH. The launcher, Wayland app ID and X11 window class all use `CrabMe`.

[Branding assets](assets/branding) include the Windows ICO, macOS ICNS, editable SVGs, PNG exports, and light and dark versions of the mascot and wordmark. The wordmark SVGs use Segoe UI Bold. The in-app header uses native text.

## Responsiveness

Keep local interaction within one display refresh whenever possible. Chat selection, search, typing and shortcuts should respond immediately, including when a service is slow. Run network calls and image decoding off the UI thread. Cache unchanged rows and message views, invalidate them on data changes, and limit list layout to the viewport plus a small overscan region. The desktop uses GPU rendering with a software fallback.

Run `./scripts/check-ui.ps1` on a visible Windows desktop when changing these paths. It builds an optimized ui-bench binary with debug assertions and sample data enabled, runs the standard fixture and a larger case with 500 chat previews and 2,005 messages loaded in one conversation, and fails if any action exceeds 25 ms at the 95th percentile. This is a regression threshold for a roughly 60 Hz display. Compare like hardware, display settings and power mode. Use `-BudgetMs` to specify a threshold for another display.

The benchmark drives chat switches, alternating search and composer focus, incremental queries, sidebar scrolling and timeline scrolling through the normal update loop. Each scroll sequence includes a large scrollbar jump. It discards 40 warm-up frames and measures 48 samples per action. The metric is the time from dispatch until the event loop processes the next frame. Physical keyboard, mouse and display latency are outside that measurement. Run `cargo run --profile ui-bench -- --bench-ui --large` for the larger case alone. The most recent run writes `target/ui-benchmark.csv`.

## Run locally

Use stable Rust with the 2024 edition. On Windows the MSVC toolchain needs the C++ build tools and Windows SDK.

```powershell
cargo run --locked --no-default-features
```

This builds the desktop app without the GroupMe adapter. The local account, conversations, history, sent messages, images and likes live in memory and reset on restart. There are 72 conversations. Blue Ridge Crew has 2,005 messages for paging tests. Drag a PNG, JPEG, WebP or animated GIF into a conversation, or use the system file chooser. The local emoji picker has a two-image test pack. Send `https://example.com/` in local mode to exercise the sample link card without making a network request. Drafts and messages are shared with pop-out windows.

`cargo run --locked -- --local` disables sign-in in debug builds. Release builds ignore --local and --bench-ui. Append `--light` to the application arguments for light mode. The theme button switches immediately.

| Shortcut | Action |
| --- | --- |
| Tab / Shift+Tab | Move focus within the active window or dialog. Space or Enter activates a focused button |
| Ctrl+K | Focus chat search |
| Enter | Open the first search result or send a message |
| Shift+Enter | Insert a line break. The composer wraps, grows to four lines, then scrolls vertically |
| Ctrl+C / Cmd+C | Copy the selected message text. Right-click a message to copy the whole message |
| Ctrl+Tab / Ctrl+Shift+Tab | Cycle through matching chats |
| Ctrl+V / Cmd+V | Paste a bitmap or text into the composer |
| Up / Down, Enter | Select and insert a suggested mention |
| Ctrl+O | Open or focus the selected conversation in its own window |
| Esc | Close the image, gallery, picker, or mention suggestions, then clear search or close a pop-out |

## Group management

Open **Settings** in the chat header. At 1,200 logical pixels the main window moves Gallery, Members and Settings to a right pane with a larger portrait. The timeline and composer share an 800-pixel maximum width. Your own successful sends return to the bottom. Consecutive join, leave or removal notices on the same day can be expanded. Deletion events replace known originals in place. If history omits the original entirely, the app suppresses the deletion notice without guessing its position.

In local mode, **Blue Ridge Crew** gives you the owner role. Try changing the group name, topic and picture, or select **My profile in this group** to change your nickname and picture for this group alone. In **Members**, search the list or use the menu beside a person. **Add** supports selecting multiple contacts across searches. **Former** lists past members and **Banned** shows blocked memberships. All changes require confirmation. Local edits reset when you restart the app.

The [shared permission rules](crates/chat/src/groups.rs) reflect [Microsoft's permission options](https://support.microsoft.com/en-us/groupme/what-are-group-permissions-in-groupme) and the [GroupMe web client](https://web.groupme.com/). The [GroupMe adapter](crates/groupme/src/api/management.rs) reads the current group before each write. The server makes the final decision.

| Operation | Who can do it |
| --- | --- |
| Edit your group profile | Active members |
| Change group details, add people, remove regular members | Owners, admins and members in groups that allow everyone to manage the roster |
| See inactive memberships and ban a member who left | Owners and admins |
| Promote or demote admins, remove an admin, transfer ownership, delete the group | Owner |
| Leave | Members other than the owner |

GroupMe uses [membership IDs for removal](https://dev.groupme.com/docs/v3) and [user IDs for ownership transfer](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/). The app pages through [GroupMe contacts](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/contacts/) on demand. **Live invitations may require the official app.** The [community member API notes](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/members/) describe additional verification on member additions. The client uses the current OAuth session and checks asynchronous results for each selected user. It reports rejected, pending or partial results without retrying the write.

## Calendar and polls

Click a chat title to open the details pane. Click outside it or press Escape to dismiss it. At 1,200 logical pixels and above the pane stays beside the conversation. Open **Calendar** or **Polls** there, or use **+** in the composer to attach media and files or create an event or poll. In two columns, the group avatar also opens details. Select the larger avatar there to view it. The **Blue Ridge Crew** sample includes both types a few messages above the bottom.

- [Group polls](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/polls/) support public or anonymous ballots with single or multiple answers. A choice records your vote immediately. Select a checked multiple-choice option again to clear it. Results appear after voting or at the end. Anonymous ballots discard voter IDs. [Poll limits](https://support.microsoft.com/en-us/groupme/troubleshooting-polls-in-groupme) include 2–10 choices and a deadline within 14 days. The creator can end voting early after confirmation. [Published choices are fixed](https://support.microsoft.com/en-us/groupme/how-do-i-add-a-poll-to-a-groupme-chat).
- [Calendar events](https://groupme-js.github.io/GroupMeCommunityDocs/api/conversations/calendar/) follow the system locale and Windows regional preferences. Type a date or time or use the adjacent picker. An all-day event includes the end date shown in the form. The wire format uses an exclusive end. You can add a location, photo, description, links, two reminders, a scheduled call and a daily, weekly, monthly or yearly repeat. Nonrecurring group events can have capacity limits and waitlists. Choose Going, Maybe or Can’t go inline. Select your answer again to withdraw. Details show attendees and creator controls. For series, changes to RSVPs and confirmed cancellations default to a single occurrence.
- The calendar requests a year of history plus upcoming events, following up to ten pages of 100. Older cards load independently. The Cancelled tab can show only items returned by the service or retained in this session. GroupMe may omit removed items. The app uses the v4 RSVP endpoint and v3 event and poll endpoints. Local tests cover these requests with synthetic credentials. Availability on individual OAuth accounts is unverified.
- In a connected session, creating a poll or event immediately posts it in the chat. Votes, RSVPs and confirmed changes affect the real group.

## Windows OAuth development

Debug builds start with local data. Select **Sign in with GroupMe** to open the welcome screen. Release builds open there directly. Review the policies and agree to the terms before starting browser sign-in. After sign-in, groups and [direct messages](https://groupme-js.github.io/GroupMeCommunityDocs/api/dms/) appear together in chronological order. Groups have square avatars. DMs have circles. Select a conversation to load the newest 40 messages and scroll up for older pages. The double check marks all chats read locally. Pull down at the top of the list to refresh. The app also refreshes when returning to the foreground and checks the live connection on chat open. **Sending, reacting and confirming a deletion on the connected account affect real conversations.** Sign out to return to the welcome screen. Only debug builds offer **Back to local chats**.

Click a sender’s avatar for a profile, direct chat and shared groups. Click the member count for a scrollable roster. Hover or right-click a message to reply. A quoted reply links back to its parent, paging older history as needed. Press Escape to cancel a long search. Right-click your own message to request deletion and review the confirmation. Below 600 logical pixels the main window shows one pane at a time. The back arrow or Escape returns to chats.

[Desktop notifications](src/notifications.rs) are triggered by new incoming messages while the app is running. A focused window showing the relevant conversation suppresses the alert. Reading the latest message clears that conversation’s desktop alerts. **Mark all read** clears alerts for the current account’s chats. Windows can clear grouped notifications from earlier sessions. Linux and macOS track notifications for the lifetime of the running app. On macOS, launch the bundled app and grant notification permission. The OS may display previews on the lock screen. Windows registers the per-user application identity `HKCU\Software\Classes\AppUserModelId\CrabMe.Desktop`. Avatar thumbnails are stored in `%LOCALAPPDATA%\CrabMe\notifications` and pruned after a week when new thumbnails are written. Signing out leaves these files and delivered notifications in place.

The [live service](crates/groupme/src/api/push.rs) subscribes to the signed-in user's [GroupMe Faye channel](https://dev.groupme.com/tutorials/push) over WebSocket. It tries HTTP long-polling if the socket disconnects. If both transports fail, it periodically refreshes the group list and open chats while reconnecting. Read counts start from GroupMe's group summary. Reaching the newest messages in a focused chat saves a local marker for this account. This does not send read receipts to GroupMe. While reading older messages, use the bottom-right arrow to return to the latest messages. Blue indicates unread messages.

Hover a reaction count for an anchored list of participant names and avatars. Hover a message to use the group’s default reaction or open the smiley picker. Click a reaction count to join it, click your reaction again to remove it, or choose another to replace it. Each person can have [one reaction per message](https://groupme-js.github.io/GroupMeCommunityDocs/api/conversations/reactions/). The composer smiley adds Unicode emoji and [GroupMe PowerUps](https://groupme-js.github.io/GroupMeCommunityDocs/api/common/emoji/). Search across the catalog or jump between packs using the bottom strip. Pack icons use the contrasting half of each two-theme image. The composer picker stays open for multiple selections. Messages containing only PowerUps display as larger stickers. Backspace removes one at a time. The editor keeps the wire conversion separate from the on-screen graphemes.

## Attachments, mentions and gallery

- Choose **+ → Photos and videos** or **+ → File**, drop files on a chat, or paste a bitmap. A draft can hold ten attachments. The client uses the web client’s 25 MiB photo and 350 MiB video limits. The [v1 file service](https://groupme-js.github.io/GroupMeCommunityDocs/api/uploads/files/) has a [50 MiB limit](https://support.microsoft.com/en-us/groupme/how-do-i-share-a-document-in-groupme). The picker rejects executable and script extensions. Scroll the card strip to see more. Click a card to inspect it or use its circled X to remove it. Pasted bitmaps become PNGs. The picker preserves JPEG, PNG, WebP and GIF bytes, including any embedded metadata. Only Send starts a [GroupMe image upload](https://dev.groupme.com/docs/image_service). The client uploads each file and submits one message with the returned URLs. An interrupted send can leave uploaded files on the image service.
- **Send** immediately puts a pending row in the conversation. Each attachment shows byte progress up to 99% while the service processes it. A check marks each confirmed upload. The message spinner remains until the server confirms the post. A failed send restores the draft. The offline service simulates progress.
- On Windows, selected and captured MP4s open in the trim editor. Drag either end of the timeline to adjust the selection, or scrub between them to preview a frame. Tab to a handle and use the arrow keys for 0.1-second adjustments, or hold Shift for whole seconds. Press Play to resume. **Trim video** renders the selection at the original resolution. **Attach video** keeps an unedited clip unchanged. The editor checks the source duration and selection bounds. No fixed service duration limit was verified. Other platforms attach in-limit MP4s unchanged.
- Oversized photos and Windows videos offer compression before attaching. The original file is unchanged. The image editor limits input to 256 MiB and 100 megapixels. Re-encoding can remove metadata. Animated GIF and WebP inputs use animated GIF output when compressed. Document cards save to a location you choose.
- Opening a group fetches its roster asynchronously. Type `@` to search the roster. Select a name by click or keyboard. Sent and received [mention attachments](https://groupme-js.github.io/GroupMeCommunityDocs/api/common/attachments/) use IDs and text ranges. Mentions appear in bold in history. Edits inside a name unlink it.
- Open the gallery from the chat header. The [gallery service](https://groupme-js.github.io/GroupMeCommunityDocs/api/conversations/gallery/) pages independently from message history using the oldest gallery timestamp. The local Blue Ridge Crew fixture has more than 100 gallery entries to exercise scrolling.
- Click an image, GIF or photo avatar to open the same [viewer](src/viewer.rs). Use the wheel, zoom buttons or two-finger pinch on supported touchscreens. Drag to pan and click the percentage to reset. The viewer requests the original image and bypasses chat thumbnail downsampling for stills. Tap once to toggle the caption. **Jump to message** appears when that message is in the open conversation's loaded history. The download button saves the original file. Escape returns to the gallery or conversation.
- Web links open in the default browser. The first link in a visible message gets a preview from GroupMe's `/v1/urls/preview` endpoint. Embedded HTML is discarded. GroupMe-hosted preview images load automatically. **Load image** contacts the indicated external host directly, which can reveal your IP address to that host.
- On Windows 11 with Windows Camera installed, choose **+ → Camera** for native photo and video capture. Unpackaged builds use [the Windows App SDK picker protocol](https://github.com/microsoft/WindowsAppSDK/blob/main/dev/Interop/CameraCaptureUI/CameraCaptureUI/CameraCaptureUI.cpp) with scoped temporary JPEG and MP4 files. The protocol is an implementation detail and can change with Windows Camera updates. Accept the capture to add it to the draft. Cancel to return without attaching anything. When you press **Send**, the client waits for [GroupMe’s video service](https://groupme-js.github.io/GroupMeCommunityDocs/api/uploads/video/) to finish processing each video and return its poster before posting. Local-only mode keeps the original clip in memory.
- Click a video in a draft, conversation or gallery. On Windows, [MediaPlayer](https://learn.microsoft.com/en-us/windows/apps/develop/media-playback/play-audio-and-video-with-mediaplayer) decodes video on a worker thread. Direct3D frames are displayed inside the originating window at up to 1,280 pixels on the long side. The client hides duplicated GroupMe video URLs and their web previews in messages with a matching video attachment. Use the bottom controls to pause, seek and mute. Escape stops playback. If playback fails, a button offers the system player. Other platforms use the system player. The app downloads clips on demand into temporary MP4 files. It keeps up to four paths per session for replay and attempts cleanup when they are released. The video download limit is 350 MiB.
- To test the embedded player on Windows, run `./scripts/make-video-fixture.ps1` in Windows PowerShell from the repo root, then `cargo test -p CrabMe plays_pauses_and_seeks -- --ignored`. It uses a silent six-second color clip. The separate `desktop_camera_handoff_without_capture` test checks picker availability, file grants and cleanup without opening the camera.

## Rendering and local data

- The [list widget](src/virtual_list.rs) uses the current Iced viewport for both input and drawing. It stores a cumulative height index and keeps widget trees for the visible rows and a few neighbors. Main and pop-out widths have separate measurement slots. History is anchored at the bottom. Within two viewports of the top the app requests one earlier page, keyed by the oldest message ID. Failures show a retry control.
- The [media pool](src/media.rs) shares a job, frame clock and texture handles across windows per resolved URL. Only visible surfaces request redraws. [GroupMe thumbnails](https://dev.groupme.com/docs/image_service) use 60 or 200 physical pixels for avatars and proportional 960 px variants for large stills on the legacy service. GIFs use originals. Newer media URLs can hand off to a GroupMe CDN. The app limits image downloads to 25 MiB, decoded frames to 192 MiB across the pool, and GIFs to 500 frames. Longer loops are truncated. GIF resolution decreases as needed to fit a 32 MiB frame budget.
- The [cache](crates/groupme/src/cache.rs) stores account-specific data under `%LOCALAPPDATA%\CrabMe\cache-v1` on Windows. When first opened, it moves the previous version's cache, including read markers, if no CrabMe cache exists. It contains plaintext profile, group, recent message and reaction data and downloaded images. File names and account directories are hashed. **Sign-out leaves the cache on disk.** Close the app and delete this directory to remove all cached accounts. The OAuth token stays in memory.
- The cache has a 192 MiB limit per account. Group metadata is reused for two minutes, the PowerUp catalog for a day, and downloaded assets for up to three days. A chat can show its cached newest page immediately while refreshing. Messages and group previews expire after 24 hours. The last-read marker file persists until you delete the cache. Expired files are pruned on account open and writes. Successful writes invalidate the affected snapshots. The app always verifies the signed-in identity before opening its cache.

## OAuth setup

1. Register an [OAuth application](https://dev.groupme.com/applications) with the exact callback `https://localhost:47831/oauth/callback`.
2. Put only the public client ID in `.local/client-id` at the repo root or set `GROUPME_CLIENT_ID`. The file lookup assumes the standard Cargo target directory. Never commit credentials or callback URLs containing tokens.
3. Check the current Windows account with `dotnet dev-certs https --check --trust`. If needed, `dotnet dev-certs https --trust` changes the user's trust store to trust a localhost development certificate. Only approve a certificate you intend to trust.
4. Run `cargo run --locked` or use the standalone check below. Use one sign-in flow at a time.

```powershell
cargo run --locked -p groupme-service --bin oauth-check
```

After you type AGREE, the check opens the default browser, receives the callback on IPv4 or IPv6 loopback and verifies the token with `GET /v3/users/me`. It never prints account details or tokens. The Windows listener uses Schannel and the current user's certificate store. No private key export is needed.

Returning users can receive an authorization code with matching state. The app sends a PKCE S256 challenge and exchanges the code and verifier at GroupMe's HTTPS token endpoint. Both the initial direct-token path and the returning-user code path have been observed in Windows testing. Provider enforcement of PKCE has not been established.

[GroupMe's documented flow](https://dev.groupme.com/tutorials/oauth) passes a bearer token in the HTTPS redirect query. Keep the address bar private. The listener checks a one-time browser cookie, validates state when returned, suppresses caching and replaces the browser history entry. API requests use the token header. This is a development callback, pending a production auth and [API terms](https://dev.groupme.com/terms) review. Local sign-out drops the session without revoking the authorization at GroupMe.

## Service boundary

| Package | Responsibility |
| --- | --- |
| [chat-service](crates/chat/src/lib.rs) | Async `ChatService` contract, data types and capabilities |
| [local-service](crates/local/src/lib.rs) | Stateful fake account, group and direct chats, fixtures and mutations |
| [groupme-service](crates/groupme/src/lib.rs) | Windows OAuth, HTTP requests, pagination and translation into shared models |
| [CrabMe](src/main.rs) | Service selection, Iced state and native windows |

Only the desktop entry point selects concrete services. To add one, implement `ChatService` in its own crate, return an `Arc<dyn ChatService>` and wire the factory in `src/main.rs`. Treat IDs as opaque strings and return history in chronological order. Advertise supported actions in `capabilities()`. Unsupported writes fail by default. Keep network payloads, credentials and fixture data out of the UI. Keep window state, drafts, search and presentation out of the services.

The [desktop tests](src/app/tests.rs) inject an additional read-only implementation. The [HTTP tests](crates/groupme/src/api/tests.rs) run the real GroupMe adapter against a local fixture with synthetic credentials. Neither requires a GroupMe account.

```powershell
cargo test --locked -p local-service
cargo test --locked -p groupme-service
cargo test --locked -p CrabMe --no-default-features
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

The ignored Windows toast test sends a synthetic notification, checks its title, preview and avatar markup in notification history and removes the test entry. The optional Windows certificate test binds both loopback addresses on port 47831. It never contacts GroupMe.

```powershell
cargo test --locked -p groupme-service local_tls_roundtrip -- --ignored
```

macOS and Linux builds have not been validated. Their OAuth listeners still need implementation. Desktop alerts on those platforms use [notify-rust](https://docs.rs/notify-rust/latest/notify_rust/struct.Notification.html). Authentication does not persist across restarts. GroupMe may reject DM writes or deletion for a specific session or message. Failed sends restore the draft. Local mode includes direct conversations and image attachments.
