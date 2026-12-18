# Working on CrabMe

CrabMe is an unofficial GroupMe desktop client built with Rust and Iced, inspired by
GroupMe for Windows 10. A feature that makes typing, scrolling or switching chats
noticeably slower is incomplete. Keep local interaction responsive even when
the network stalls.

## Start here

- Read the relevant section of the [architecture guide](docs/architecture.md)
  before changing a service, window or rendering path. Keep design explanations
  in the relevant [feature guide](docs/features/) alongside usage, service
  limitations and fixture coverage. Create a focused page when needed.
  Keep the guide and architecture overview for shared concepts and navigation.
  Link new pages from the closest related page so independent PRs can add
  features without all appending to the same index.
- Use the [toolchain guide](docs/toolchain.md) for setup. Run
  `cargo run --locked --no-default-features` for a local session without the
  GroupMe adapter. The [fixture walkthrough](docs/guide.md) covers sample
  chats, attachments and keyboard shortcuts.
- Windows is the primary tested platform. Keep macOS and Linux builds in mind.
  Check [Windows](docs/windows.md), [macOS](docs/macos.md) and
  [Linux](docs/linux.md) before assuming a native feature is available.

## Sequence the work

- Fetch main and the open PR heads before claiming a task. Check comments,
  failing checks and blocked merges first. Finish those before opening more
  work in the affected area.
- Inspect the files and behaviors touched by each pending branch with
  `git diff --stat origin/main...<head>`. Keep one open change per shared
  flow, such as sending, group membership or timeline rendering. Sequence
  dependent work after its prerequisite merges. A clean textual merge can
  still combine incompatible state transitions.
- Keep a structural migration in its own PR. Pause dependent changes until
  it lands. Rebase outstanding branches in dependency order, moving each
  feature into its new home and keeping both sides' regression tests. Check
  for changed remote heads before publishing an authorized rebase. Use a
  lease tied to the observed commit and stop if another writer advanced it.
- Before pushing, run `./scripts/check-overlap.ps1 -Pending @('origin/other-branch')`
  with the relevant fetched PR refs. It checks committed tips against main
  and each pending branch without switching branches. Review shared paths
  even when the script finds no conflict. Recheck after merges. If changes
  repeatedly collide at the same insertion point, extract that responsibility
  before continuing the queue.

## Change the right layer

For a new chat feature, follow the data from the service to the screen.

1. Define shared types, operations and capabilities in
   [chat-service](crates/chat/src/lib.rs). Treat IDs as opaque strings.
   Keep unsupported writes disabled by default.
2. Implement the behavior in [local-service](crates/local/src/lib.rs) with
   synthetic, stateful fixtures. Make the interaction testable without an account.
   Include useful edge cases such as permission denial or an empty result.
3. Translate GroupMe payloads in [groupme-service](crates/groupme/src/lib.rs).
   Keep HTTP, OAuth, wire types and cache paths out of the UI. Only
   [startup](src/main.rs) should select the concrete service.
4. Handle state transitions in [App::update](src/app.rs) and its
   [submodules](src/app). Check the account epoch before applying asynchronous
   results. Route responses to the chat that requested them, even if selection
   has changed. Keep shared history and drafts consistent across pop-outs.
5. Render through [the Iced view](src/ui.rs) and [reusable controls](src/ui).
   Keep window-specific focus and layout in [desktop state](src/app/desktop.rs).
   Isolate OS calls behind a small interface or platform module. Provide a
   fallback or disable unavailable actions.

### Keep changes local to a feature

- Use a feature module under `src/app/` for state transitions and a matching
  module under `src/ui/` for views. Keep the window shell, guard order and
  routing in the roots. Add a typed action and delegate to the module for
  multi-step operations. Keep preview setup out of production history handling.
- Put endpoint-specific logic under `crates/groupme/src/api/`. Keep the
  shared service contract small. Delegate substantial fixture behavior to
  local modules, following `directory.rs` and `membership.rs`.
- Add cases to the relevant [desktop suite](src/app/tests/) or
  [adapter suite](crates/groupme/src/api/tests/), or beside the implementation.
  Their parent test modules own shared fixture setup. During a file move,
  compare test inventories and run all suites, including the local-only build.

## Protect responsiveness

- Keep network calls, blocking file access, image decoding and transcoding off
  the UI thread. Show cached content while refreshing. Reserve stable space for
  pending content so rows and the chat list do not jump.
- Preserve [list virtualization](src/virtual_list.rs), widget reuse and early
  paging. Avoid cloning or measuring the whole history per frame. When a row
  changes, invalidate its cached view and measurements for both window widths.
- Reuse the [media pool](src/media.rs) for identical resolved URLs across
  windows. Share downloads, decoded frames and animation timing. Request
  appropriately sized thumbnails and use the original in the viewer.
- Preserve the reader's position when prepending history or receiving messages
  away from the bottom. Follow incoming messages at the bottom. Sending your
  own message returns to the latest messages.

## Keep desktop interactions consistent

- Follow the [desktop design guidelines](docs/design.md) for each UI change.
  Choose controls by intent, keep the content prominent and reveal dependent
  tools on demand. Review the actual fixture screens before publishing.

- Use a bubble-free timeline with a distinct color for the user's own messages.
  Reuse theme colors, typography, spacing and icons. Format dates and times
  through [regional helpers](src/regional.rs).
- Check the affected flow in one, two and three columns, both themes and any
  relevant pop-out. Compare the [fixture screenshots](docs/screenshots.md).
  Test long names, wrapped text and empty, loading and error states.
- Keep animations short and interruptible. Open and close the conversation area
  smoothly. Switching directly between open chats must be instant.
- Preserve Tab order, keyboard activation, Escape and focus restoration.
  Confirm destructive actions and sign-out. Cancelling must leave state intact.

## Work safely with GroupMe

- Start with the [official API](https://dev.groupme.com/docs/v3). Check
  [community documentation](https://github.com/groupme-js/GroupMeCommunityDocs)
  for gaps. Document assumptions and cover observed payloads with sanitized
  fixtures. Keep any authorized web-client inspection read-only.
- Honor service capabilities and server permissions. Handle rejected writes
  and reconcile optimistic state. Invalidate affected cached data after success.
- When changing sync, test overlapping pages, late responses and duplicate
  events from [live updates](crates/groupme/src/api/push.rs). Preserve
  chronological order. Respect rate limits and avoid retrying writes that
  could create duplicates.
- Use synthetic accounts, media and messages in tests, screenshots and docs.
  Get explicit authorization before sending messages, uploading content or
  changing live account or group data.
- Keep credentials, certificates, callback URLs containing tokens, private
  messages and account caches out of logs, commits and issue reports.
  Keep OAuth tokens in memory or the OS credential store, never in files or
  the cache. Treat cached chat data as sensitive.
- Treat remote content as untrusted. Preserve [media limits and link privacy](docs/media.md),
  including user consent before fetching external preview images.

## Verify the change

Add a regression test for a bug fix. Exercise service behavior independently
using [HTTP fixtures](crates/groupme/src/api/tests.rs) and test UI state with
[injected services](src/app/tests.rs). Cover unsupported operations and failure
paths without requiring live credentials.

For code changes, run the checks in [CI](.github/workflows/ci.yml) from the
repository root on a suitable host.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --locked -p CrabMe --no-default-features
cargo build --locked -p groupme-service --bins
cargo build --locked --release --bin CrabMe
```

- For changes to chat selection, search, typing or scrolling, run
  `./scripts/check-ui.ps1` on a visible Windows desktop. Compare both workloads
  against the [benchmark budget](docs/testing.md#responsiveness). Investigate
  regressions before changing thresholds.
- For native integrations, see the [optional platform tests](docs/testing.md).
  Report which platforms and checks ran and what remains unverified.
- For documentation-only changes, verify paths, links and commands against
  the checkout and run `git diff --check`.

## Keep changes reviewable

- For new work, branch from updated `main`. Use an isolated worktree when
  another task owns the checkout. Preserve unrelated local changes.
- Keep commits focused. Explain new dependencies and check their licenses,
  maintenance, platform support and impact on binary size.
- Exclude build artifacts, local configuration and private data. Push, open a
  pull request, merge or publish a release only when requested.
