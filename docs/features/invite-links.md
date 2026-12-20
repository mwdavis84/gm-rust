# Invite links

Choose **Inbox tools → Invitations**. In **Group invitations**, paste a GroupMe invitation or select one QR image (PNG, JPEG or WebP, up to 10 MiB and 4096 pixels per side). Review the group number before opening GroupMe. For an existing group, **Open chat** verifies membership. Otherwise choose **Preview group** to see the group and [request access](join-requests.md) if it requires approval. Continue in GroupMe for open groups or additional verification. Return to refresh the chat list. If approval is pending, use **Refresh chats** later. Ask a member for a new link if yours expired. Choose **New group** to [create a group in CrabMe](create-group.md). Cloning opens the GroupMe web app.

In **Members**, choose the link icon (**Share invitation**) to copy the existing link, show its QR code or use Windows sharing. Keep invitation links, QR codes and clipboard contents private. The local fixture provides a synthetic invitation for Blue Ridge Crew. Try `crabme://join_group/900001/FixtureOnly` in the invitation field. Avoid sending the fixture to a real recipient.

## Implementation and limits

## Group invitations

The [invitation dialog](../../src/app/invites.rs) accepts the [v3 group sharing format](https://dev.groupme.com/docs/v3#groups) and equivalent `crabme://join_group/{id}/{token}` startup links through the existing protocol registration. It waits for an account before showing the review. The OS may expose launch arguments. CrabMe does not log the token, request automatic link previews for invitation paths or open an external invitation without a click. A fresh group read must return an active membership and matching existing share URL. No request creates an invitation. A returned browser session needs a fresh group list and active roster entry before a departed chat can be restored. Previewing an invitation sends its token to GroupMe. Submitting an answer requires a separate action. GroupMe handles invitation expiry.

Portable Rust libraries [qrcode](https://crates.io/crates/qrcode) (MIT or Apache-2.0, default features off) and [rqrr](https://crates.io/crates/rqrr) (MIT or Apache-2.0, plus ISC) encode and scan locally on worker threads. Image loading uses the existing image crate with allocation and dimension limits. Windows adds a [native share sheet](../../src/share.rs) with a weak reference to the dialog’s link. Other platforms use copy and QR.

[Back to the guide](../guide.md)
