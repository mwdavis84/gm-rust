# CrabMe [![CI](https://github.com/mwdavis84/gm-rust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/mwdavis84/gm-rust/actions/workflows/ci.yml)

CrabMe is an unofficial GroupMe desktop client built with Rust and Iced, inspired by GroupMe for Windows 10. Keep a group chat open beside your work, pop a DM into its own window, or widen the app to browse photos, polls and events alongside the conversation.

![Three columns in dark mode with the chat list, Blue Ridge Crew and group details](docs/screenshots/wide-dark.png)

| One column · Dark | Two columns · Light |
| --- | --- |
| ![Conversation only](docs/screenshots/narrow-dark.png) | ![Chat list and conversation](docs/screenshots/standard-light.png) |

All screenshots use local test data. [Compare all three layouts in light and dark mode](docs/screenshots.md).

## Try it locally

Install [stable Rust and your platform’s build tools](docs/toolchain.md), then run this from the repository root.

```sh
cargo run --locked --no-default-features
```

Open **Blue Ridge Crew** to try replies, reactions and polls. Resize the window to switch layouts or use the sun or moon button to change themes. Local changes reset on restart. [Explore the fixtures and keyboard shortcuts](docs/guide.md).

## Platform support and builds

| Platform | Status | Release build |
| --- | --- | --- |
| [Windows](docs/windows.md) | Tested with local chats, GroupMe sign-in through the relay and remembered sign-in | `cargo build --locked --release --bin CrabMe` |
| [macOS](docs/macos.md) | Unverified, local debug mode only. Sign-in links are not handled yet | `sh scripts/package-desktop.sh` |
| [Linux](docs/linux.md) | Unverified. Sign-in implemented, needs the packaged desktop entry | `sh scripts/package-desktop.sh` |

Release builds start signed out and omit the sample chats. After the first browser sign-in, they reopen the account at launch from the OS credential store. Windows and Linux receive the sign-in callback. macOS does not yet.

## Connect to GroupMe

GroupMe redirects only to HTTPS callbacks. CrabMe registers a small static [relay page](relay/README.md) as its callback. The page passes the result to the app through a `crabme://` link.

1. [Host the relay page](relay/README.md#host-the-relay) on any static HTTPS host that can set response headers, and note its URL. Firebase Hosting's free plan works, giving a URL such as `https://your-project.web.app/oauth/callback`.
2. Review the [API license](https://dev.groupme.com/terms) and [register an application](https://dev.groupme.com/applications) with that exact callback URL.
3. Save the public client ID in `.local/client-id` and the callback URL in `.local/callback-url` at the repository root, or set `GROUPME_CLIENT_ID` and `GROUPME_CALLBACK_URL`. The callback URL must use HTTPS.
4. On Linux, install the [desktop entry](docs/linux.md#sign-in) so `crabme://` links open CrabMe. Windows registers the link handler for the current user when sign-in starts.
5. Run `cargo run --locked`, choose **Sign in with GroupMe**, review the terms and finish in your browser. When the browser asks, allow it to open CrabMe.

CrabMe keeps the access token in the OS credential store (Windows Credential Manager, macOS Keychain or the Linux Secret Service). The next launch reopens your account without the browser. **Sign out** removes the stored token. If GroupMe rejects the token five times in a row within ten minutes, for example because you revoked CrabMe's access, CrabMe forgets the token and signs out.

**Connected actions affect real chats.** Keep callback URLs and private screenshots out of issues. Signing out leaves cached messages and images on disk. See [sign-in and local data on Windows](docs/windows.md) for verification and cleanup.

## More documentation

- [Architecture](docs/architecture.md) covers the service boundary, message flow and rendering.
- [Attachments and media](docs/media.md) covers uploads, previews, playback and download limits.
- [Testing and benchmarks](docs/testing.md) covers offline checks and UI performance.

CrabMe is powered by GroupMe®. GroupMe and Microsoft did not build or endorse it.

The MIT license covers original project work. Dependencies and third-party assets retain their own terms. The license grants no rights to GroupMe API access, credentials, content or trademarks.

[Privacy Policy](PRIVACY.md) · [Terms and Conditions](TERMS.md) · [MIT License](LICENSE) · [GroupMe Terms](https://groupme.com/terms)
