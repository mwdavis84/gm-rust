# Create a group

Choose **Inbox tools → New group**, or choose **New group** in [Invitations](invite-links.md). Enter a name up to 140 characters and choose **Create group** or press Enter. Only your account joins. Link sharing is off. In the new chat, use **Members → Add** to invite people separately, or [Group settings](groups.md) to change the picture, topic and admission rules.

Closing the form after submission leaves the request running. Check the chat list before trying again if the result is uncertain. CrabMe never automatically retries creation.

## Implementation and verification

The [GroupMe adapter](../../crates/groupme/src/api/management.rs) posts only `name` and `share: false` to `/v3/groups`, invalidates the group list cache and reads the returned group ID back. The app checks that the creator owns the group, the roster contains only that account and there is no invitation link. The [desktop](../../src/app/creation.rs) reuses an existing chat if live updates delivered it first.

The [community creation reference](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/#create) warns about device verification. One authorized OAuth test returned HTTP 201 without extra verification. A separate group read returned HTTP 200 with a single member, the expected owner and no share URL. Other accounts may still receive a rejection.

To try this without sending anything to GroupMe, run `cargo run --locked --no-default-features`. Local groups start with empty history and reset on restart. Automated tests use local fixtures only.
