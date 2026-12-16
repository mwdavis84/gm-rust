# gm-rust

An unofficial desktop chat prototype in Rust and Iced. The layout is inspired by GroupMe for Windows 10. Windows is the first test platform.

## Responsiveness

Keep local interaction within one display refresh whenever possible. Chat selection, search, typing and shortcuts should respond immediately, including when a service is slow. Run network calls and image decoding off the UI thread. Cache unchanged rows and message views, invalidate them on data changes, and limit list layout to the viewport plus a small overscan region. The desktop uses GPU rendering with a software fallback.

Run `./scripts/check-ui.ps1` on a visible Windows desktop when changing these paths. It builds the release binary, runs the standard fixture and a 500-preview sidebar, and fails if any action exceeds 25 ms at the 95th percentile. This is a regression threshold for a roughly 60 Hz display. Compare like hardware, display settings and power mode. Use `-BudgetMs` to specify a threshold for another display.

The benchmark drives chat switches, alternating search and composer focus, and incremental queries through the normal update loop. It discards 24 warm-up frames and measures 48 samples per action. The metric is the time from dispatch until the event loop processes the next frame. Physical keyboard, mouse and display latency are outside that measurement. Run `cargo run --release -- --bench-ui --large` for the larger case alone. The most recent run writes `target/ui-benchmark.csv`.

## Run locally

Use stable Rust with the 2024 edition. On Windows the MSVC toolchain needs the C++ build tools and Windows SDK.

```powershell
cargo run --locked --no-default-features
```

This builds the desktop app without the GroupMe adapter. The local account, conversations, history, sent messages, images and likes live in memory and reset on restart. Drag a PNG or JPEG into a conversation, or use the system file chooser. Drafts and messages are shared with pop-out windows.

`cargo run --locked -- --local` also disables sign-in at runtime in a full build. Append `--light` to the application arguments for light mode. The theme button switches immediately.

| Shortcut | Action |
| --- | --- |
| Ctrl+K | Focus chat search |
| Enter | Open the first search result or send a local message |
| Ctrl+Tab / Ctrl+Shift+Tab | Cycle through matching chats |
| Ctrl+O | Open or focus the selected conversation in its own window |
| Esc | Clear search or close the pop-out |

## Windows OAuth development

The standard build starts with local data. It connects to GroupMe only after you select **Sign in with GroupMe**. Verify the account shown before choosing **Load groups**. This loads groups and the newest 40 messages of the selected group. Refresh manually. GroupMe support is read-only. Attachment types are shown as text. Sign out to return to the local account.

1. Register an [OAuth application](https://dev.groupme.com/applications) with the exact callback `https://localhost:47831/oauth/callback`.
2. Put only the public client ID in `.local/client-id` at the repo root or set `GROUPME_CLIENT_ID`. The file lookup assumes the standard Cargo target directory. Never commit credentials or callback URLs containing tokens.
3. Check the current Windows account with `dotnet dev-certs https --check --trust`. If needed, `dotnet dev-certs https --trust` changes the user's trust store to trust a localhost development certificate. Only approve a certificate you intend to trust.
4. Run `cargo run --locked` or use the standalone check below. Use one sign-in flow at a time.

```powershell
cargo run --locked -p groupme-service --bin oauth-check
```

The check opens the default browser, receives the callback on IPv4 or IPv6 loopback and verifies the token with `GET /v3/users/me`. It never prints account details or tokens. The Windows listener uses Schannel and the current user's certificate store. No private key export is needed.

Returning users can receive an authorization code with matching state. The app sends a PKCE S256 challenge and exchanges the code and verifier at GroupMe's HTTPS token endpoint. Both the initial direct-token path and the returning-user code path have been observed in Windows testing. Provider enforcement of PKCE has not been established.

[GroupMe's documented flow](https://dev.groupme.com/tutorials/oauth) passes a bearer token in the HTTPS redirect query. Keep the address bar private. The listener checks a one-time browser cookie, validates state when returned, suppresses caching and replaces the browser history entry. API requests use the token header. This is a development callback, pending a production auth and [API terms](https://dev.groupme.com/terms) review. No login or message cache is written by the app. Local sign-out drops the session without revoking the authorization at GroupMe.

## Service boundary

| Package | Responsibility |
| --- | --- |
| [chat-service](crates/chat/src/lib.rs) | Async `ChatService` contract, data types and capabilities |
| [local-service](crates/local/src/lib.rs) | Stateful fake account, group and direct chats, fixtures and mutations |
| [groupme-service](crates/groupme/src/lib.rs) | Windows OAuth, HTTP requests, pagination and translation into shared models |
| [gm-rust](src/main.rs) | Service selection, Iced state and native windows |

Only the desktop entry point selects concrete services. To add one, implement `ChatService` in its own crate, return an `Arc<dyn ChatService>` and wire the factory in `src/main.rs`. Treat IDs as opaque strings and return history in chronological order. Advertise supported actions in `capabilities()`. Unsupported writes fail by default. Keep network payloads, credentials and fixture data out of the UI. Keep window state, drafts, search and presentation out of the services.

The [desktop tests](src/app/tests.rs) inject an additional read-only implementation. The [HTTP tests](crates/groupme/src/api/tests.rs) run the real GroupMe adapter against a local fixture with synthetic credentials. Neither requires a GroupMe account.

```powershell
cargo test --locked -p local-service
cargo test --locked -p groupme-service
cargo test --locked -p gm-rust --no-default-features
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all --check
```

The optional Windows certificate test binds both loopback addresses on port 47831. It never contacts GroupMe.

```powershell
cargo test --locked -p groupme-service local_tls_roundtrip -- --ignored
```

macOS and Linux builds have not been validated. Their OAuth listeners still need implementation. Real sends, direct messages, live updates, notifications and persistent sessions are future work.
