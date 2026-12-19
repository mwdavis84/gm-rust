# Profile sharing

Click your name or avatar at the bottom of the chat list. Choose **Bio, song & photos** to change the fields GroupMe returns. Paste a Spotify track link, or empty the song or bio to request removal. Add photos and move them left to set their order. Keep at least three photos when changing the gallery. **Save details** is independent of your name, picture and group overrides. Manage interests in GroupMe.

Choose **Share profile** to see your account link and QR code. Anyone with either can reach your profile. Choose **Turn off** to invalidate existing links and printed QR codes. Enabling sharing again creates a new link. Both actions require confirmation. If sharing is unavailable, check GroupMe and reopen the page. Local mode uses a synthetic link.

## Implementation and limits

The separate [profile details adapter](../../crates/groupme/src/api/showcase.rs) reads users/me on demand and sends a [community v2 user patch](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/) containing only changed fields. It checks the echoed account ID and reads back values, including gallery order. Empty text requests removal. Missing fields stay unavailable. Interest IDs are read-only because the documented write spelling differs from the read field and the catalog is unverified. No synchronized profile background is assumed. The [QR view](https://support.microsoft.com/en-us/groupme/how-do-i-use-a-groupme-qr-code-to-share-my-profile-or-share-a-group-with-someone) encodes a validated account contact link locally. Missing links or explicit disable flags suppress sharing. A separate confirmed [sharing request](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/) posts enable or disable to users/features/share. It requires an explicit sharing state, a matching preflight and a fresh account read after the change. An omitted or malformed link never implies permission to generate one. These API behaviors have only synthetic fixture coverage.

[Back to the guide](../guide.md)
