# CrabMe Privacy Policy

Effective December 16, 2026

CrabMe is an independent desktop client powered by GroupMe®. GroupMe and Microsoft did not build or endorse it. This policy covers the project's own build. A fork or third-party build may behave differently.

## Who receives your data

CrabMe connects directly to GroupMe. The project operates no chat relay, advertising service or analytics backend. The maintainers do not receive your conversations through the app.

Sign-in opens your browser. Enter credentials only on the provider's sign-in pages. GroupMe redirects your browser to the project's sign-in relay page, which passes the token or authorization code to CrabMe through a `crabme://` link on your device. The relay page stores nothing and sends the result nowhere else. The relay host receives the redirect request, including the token, and its request logging is kept off. CrabMe keeps the access token in memory and in your operating system's credential store (Windows Credential Manager, macOS Keychain or the Linux Secret Service), so it can reopen your account at launch. Signing out removes the stored token. CrabMe also removes it and signs out if GroupMe rejects it five times in a row within ten minutes. Browser history and diagnostics may contain sensitive callback URLs. Never share them.

CrabMe requests your profile, contacts, memberships, conversations, messages, reactions, media, polls and events to display and update chats. GroupMe receives network information such as your IP address, read activity and actions you take. Messages, files and other contributions can be seen and copied by people with access to the conversation. Files may contain embedded metadata.

CrabMe sends links from visible messages to GroupMe for previews. GroupMe-hosted images can load automatically. Choosing Load image for an external preview contacts that host and reveals your IP address. Opening links or files hands them to your browser or another app. Those services have their own privacy practices.

## What remains on your device

CrabMe stores the theme and main window size, position and maximized state in a local preferences file. These settings apply across accounts and remain after sign-out.

The cache includes plaintext account and chat details, recent messages, reactions and media. Hashed filenames do not encrypt the contents. CrabMe limits the cache to about 192 MiB per account. Message pages and chat previews expire after 24 hours and other cached assets after up to three days. Cleanup runs when opening accounts or writing data, so expired files can remain while the app is closed. Local read markers persist until removed.

Desktop alerts may show names, avatars and message previews on your lock screen. Choose sender-only or generic previews in CrabMe or use system notification settings to limit exposure. Local notification preferences are saved per account and survive sign-out. CrabMe prunes avatar thumbnails older than a week when writing new ones. Temporary media files can remain after playback, conversion or a crash. Camera captures, saved files and copies in other apps may remain until you delete them.

## Your controls

Sign out to end the local session. CrabMe asks the OS to dismiss its alerts and removes generated notification thumbnails. Some systems can only dismiss alerts from the current session. Signing out does not revoke GroupMe authorization, sign out of your browser, remove the message cache or delete anything from GroupMe. Close CrabMe before removing its cache. On Windows delete %LOCALAPPDATA%\CrabMe\cache-v1 and %LOCALAPPDATA%\CrabMe\notifications to clear cached accounts and alert images. Older installations may also have a gm-rust cache. Clear system notification history and remove unwanted downloads separately.

For questions about this client, open an issue in the CrabMe source repository without including private information. For account access, deletion or privacy requests about GroupMe data, contact Microsoft. Microsoft explains its practices here:

https://privacy.microsoft.com/privacystatement

Changes to this policy will appear in the repository and in updated builds with a revised effective date.
