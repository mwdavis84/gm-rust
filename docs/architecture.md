# CrabMe architecture

A single Iced daemon owns the main window and conversation pop-outs. Both use the same account and chat state. The desktop talks to an asynchronous service interface so the same UI can run against in-memory fixtures or a live account.

[Campus access](campus.md) documents school membership checks, directory visibility, fixture coverage and unsupported writes.

## Workspace

| Package | Responsibility |
| --- | --- |
| [chat-service](../crates/chat/src/lib.rs) | Async `ChatService` contract, data types and capabilities |
| [local-service](../crates/local/src/lib.rs) | Stateful fake account, group and direct chats, fixtures and mutations |
| [groupme-service](../crates/groupme/src/lib.rs) | Browser sign-in, remembered tokens, HTTP requests, pagination and translation into shared models |
| [CrabMe](../src/main.rs) | Service selection, Iced state and native windows |

[Startup](../src/main.rs) opens an account and loads its conversation list before starting Iced. Debug builds use LocalService. Release builds use SignedOut until login. The default `groupme` feature supplies a connection factory. Debug flags `--local` and `--bench-ui` disable that factory.

Sign-in lives in [groupme-service](../crates/groupme/src/oauth.rs). Release builds first call `resume()`, which reads the token from the [OS credential store](../crates/groupme/src/store.rs) and checks it with `GET /users/me`. The UI receives a `Resume` result: an open service, signed out (a 401 or 403 also forgets the token), or offline (the token is kept). Browser sign-in opens GroupMe with state and a PKCE challenge, then waits on a [per-user hand-off channel](../crates/groupme/src/oauth/handoff.rs). GroupMe redirects to the HTTPS [relay page](../relay/README.md), which opens `crabme://oauth/callback`. The OS starts a second CrabMe process for that link. [Startup](../src/main.rs) passes the link to the waiting process before Iced starts and exits. `ChatService::sign_out` lets the service forget the token without the UI knowing where it is kept. Every request that carries the token goes through one [helper](../crates/groupme/src/api/auth.rs) that counts 401 responses. Five in a row within ten minutes forget the token, stop live updates and send `Live::SignedOut`, which the app handles for the current account epoch by leaving the same way **Sign out** does.

The [account profile](https://dev.groupme.com/docs/v3#users) is separate from group membership. The session keeps a fixed user ID for routing. It serializes profile reads and writes, uploads a new picture through the [image service](https://dev.groupme.com/docs/image_service) when supplied, and posts changed fields to `users/update`. A confirmed response for that ID replaces the in-memory and on-disk profile. Group membership records are independent.

## Following a conversation through the app

1. [Window handling](../src/app/desktop.rs) tracks the layout and focus of each window. [UI widgets](../src/ui.rs) produce messages for [App::update](../src/app.rs). A pop-out has its own window ID but shares the chat’s draft and history.
2. On first load, `App::refresh` asks for cached history before fetching the latest page. The results arrive as `Msg::Cached` and `Msg::History`. The account epoch travels with the task so a result from an earlier session can be ignored.
3. [Message updates](../src/app/events.rs) change the timeline. For example, deleting a known message clears its content and attachments in place. Invalidating an entry increments its version and clears both cached height measurements.
4. [The view](../src/ui.rs) renders the current state. Scrolling toward the top requests older messages. The [media pool](media.md) shares decoded assets between windows.

The [inbox layout](../src/app/organization.rs) keeps local archive markers, folder membership and pin order separate from service membership. Search and keyboard navigation share the filtered list. An incoming message or refreshed summary with a different message ID at the same or a later time clears the local archive marker. Leaving a group still blocks posting. The desktop reads inbox settings at startup and saves them atomically on normal exit.

## Live updates and unread state

The [live service](../crates/groupme/src/api/push.rs) subscribes to the signed-in user's [GroupMe Faye channel](https://dev.groupme.com/tutorials/push) over WebSocket. It tries HTTP long-polling if the socket disconnects. If both transports fail, it periodically refreshes the group list and open chats while reconnecting. Read counts start from GroupMe's group summary. Reaching the newest messages in a focused chat saves a local marker for this account. This does not send read receipts to GroupMe. While reading older messages, use the bottom-right arrow to return to the latest messages. Blue indicates unread messages.

[Conversation activity](../crates/groupme/src/api/push/presence.rs) follows the union of open chats across windows. It uses [community Bayeux channels](https://groupme-js.github.io/GroupMeCommunityDocs/api/ws/) and [five-second typing signals](https://groupme-js.github.io/GroupMeCommunityDocs/api/ws/messageTypes/). The explicit [DM receipt](https://groupme-js.github.io/GroupMeCommunityDocs/api/dms/) posts a single message ID and chat key to v2. The server may update the time on a newer read position. A different returned ID is unconfirmed. A DM needs explicit inbox approval status and no request flag. A request blocks activity for the session.

The [community inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md) lists v4 read_receipts and conversations/mark_all_read. Their disclosure behavior and client access are unverified, so cross-device writes stay disabled. Inbox markers can inform unread counts. They never identify readers. Incoming DM display accepts a matching peer, chat and sent message in a synthetic read_receipt event. Event spelling, delivery, channel control and v2 access are fixture-tested only.

[Desktop notifications](../src/notifications.rs) are triggered by new incoming messages while the app is running. A focused window showing the relevant conversation suppresses the alert. Reading the latest message clears that conversation’s desktop alerts. **Mark all read** clears alerts for the current account’s chats. See [Windows storage and notifications](windows.md) for what survives sign-out.

The desktop keeps a bottom-relative scroll offset for each window and chat during the session. Quoted replies, gallery posts and the first unread marker share a cancellable paging loop. Return restores the saved offset, adjusted for new arrivals. Explicit unread reminders stay local until Latest or Mark all read. The [community v4 lookup](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/messages/#show-a-specific-message) resolves group quote previews. The adapter checks the returned ID and falls back to verified history for missing or unsupported lookups. DMs use history directly. Only synthetic HTTP fixtures have verified the v4 response shape here.

Gallery pages share a cursor across Media and Files. Each window filters its own view. File details are requested in batches from the originating chat. Synthetic group and DM responses containing the same document decoded identically with and without `acceptFiles=1`, including ordinary history and quote fallback. The fixtures cannot establish whether GroupMe omits attachments on unflagged requests. History and quote URLs remain unchanged pending service evidence.

## Cache and platform boundaries

The [GroupMe adapter](../crates/groupme/src/lib.rs) exposes cached history through `ChatService`. Its [disk cache](../crates/groupme/src/cache.rs) belongs to the verified account. Successful writes invalidate affected snapshots. The desktop separately caches row measurements and shares decoded images across windows. Changing a message can require both invalidating the stored page and updating the visible row. See [disk retention and sign-out](windows.md#what-stays-on-disk) and [image memory and caching](media.md#image-memory-and-caching).

The app decides when a notification should appear or clear. A [queue](../src/notifications.rs) serializes those requests through the platform's `Notifier` so a slow delivery cannot overtake a dismissal. For Windows-only features, [startup](../src/main.rs) uses conditional compilation for [camera capture](../src/camera.rs), [playback](../src/player.rs) and [trimming](../src/trim.rs). See [Windows](windows.md), [macOS](macos.md) and [Linux](linux.md) for platform availability.

## Rendering

The [list widget](../src/virtual_list.rs) uses the current Iced viewport for both input and drawing. It stores a cumulative height index and keeps widget trees for the visible rows and a few neighbors. Main and pop-out widths have separate measurement slots. History is anchored at the bottom. Within two viewports of the top the app requests one earlier page, keyed by the oldest message ID. Failures show a retry control.

Keep local interaction within one display refresh whenever possible. Chat selection, search, typing and shortcuts should respond immediately, including when a service is slow. Run network calls and image decoding off the UI thread. Cache unchanged rows and message views, invalidate them on data changes, and limit list layout to the viewport plus a small overscan region. The desktop uses GPU rendering with a software fallback. See [performance checks](testing.md) for the benchmark workload.

[Branding assets](../assets/branding) include the Windows ICO, macOS ICNS, editable SVGs, PNG exports, and light and dark versions of the mascot and wordmark. The wordmark SVGs use Segoe UI Bold. The in-app header uses native text.

## Personal calendar coverage

The [community endpoint inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md) reports GET `/v4/user/events` with `start_date`, `end_date` and `limit`. The [reported event model](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/models.md) associates conversation and event IDs with a personal RSVP status. Neither establishes OAuth access for CrabMe, pending invite inclusion, pagination completeness or inclusive range boundaries. Keep this feed disabled until verified. My Calendar reads existing per-chat boards only. It does not fan out requests on startup or calendar navigation.

## Adding a service

Only the desktop entry point selects concrete services. To add one, implement `ChatService` in its own crate, return an `Arc<dyn ChatService>` and wire the factory in `src/main.rs`. Treat IDs as opaque strings and return history in chronological order. Advertise supported actions in `capabilities()`. Unsupported writes fail by default. Keep network payloads, credentials and fixture data out of the UI. Keep window state, drafts, search and presentation out of the services.

The [desktop tests](../src/app/tests.rs) inject an additional read-only implementation. The [HTTP tests](../crates/groupme/src/api/tests.rs) run the real GroupMe adapter against a local fixture with synthetic credentials. Neither requires a GroupMe account.
