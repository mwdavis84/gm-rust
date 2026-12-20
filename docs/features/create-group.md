# Create a group

Choose **New chat → New group** above chat search. You can also start from **Inbox tools** or [Invitations](invite-links.md). Enter a name up to 140 characters. Choose a photo to preview, edit or remove it before posting. A topic of up to 255 characters is optional.

Leave **Customize access** unchecked for GroupMe’s defaults. Turn it on to select the following rules.

- **Group type** starts at **Closed**. Only admins can manage settings and membership. Choose **Open** to allow all members to manage them.
- **Show in Discover** lets anyone find the group. Leave this unchecked to keep the group hidden.
- **Require approval to join** lets admins review requests. Enter a join question if you want applicants to answer it.

Choose **Create group** or press Enter. Link sharing stays off. On **Add people**, search your contacts, select one or more people and confirm the list. Choose **Skip** or close the picker to leave the group as it is. You can add people later from **Members → Add**.

Closing the form after submission leaves the request running. Check the chat list before trying again if the result is uncertain. CrabMe never automatically retries creation.

## Implementation and verification

The [GroupMe adapter](../../crates/groupme/src/api/management.rs) uploads the optional picture and posts `name`, `share: false` and any supplied `description` and `image_url` to `/v3/groups`, invalidates the group list cache and reads the returned group ID back. The app checks that the creator owns the group, the roster contains only that account and there is no invitation link. The [desktop](../../src/app/creation.rs) reuses an existing chat if live updates delivered it first.

For custom access, the adapter [updates the group](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/#update) while hidden and checks the returned rules before enabling Discover. It reads back any visibility change. If it cannot confirm setup, the [Group settings](groups.md) screen shows a warning. The group already exists. No contacts are added during setup.

The [community creation reference](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/#create) warns about device verification. One authorized OAuth test returned HTTP 201 without extra verification. A separate group read returned HTTP 200 with a single member, the expected owner and no share URL. Other accounts may still receive a rejection.

To try this without sending anything to GroupMe, run `cargo run --locked --no-default-features`. Local groups start with empty history and reset on restart. Automated tests use local fixtures only.
