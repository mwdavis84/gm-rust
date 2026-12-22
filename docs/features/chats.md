# Connected chats

After sign-in, groups and [direct messages](https://groupme-js.github.io/GroupMeCommunityDocs/api/dms/) appear together in chronological order. Groups have square avatars. DMs have circles. Select a conversation to load the newest 40 messages and scroll up for older pages. Open **Inbox tools** (⋯) for **Mark all read**, My Calendar, activity, saved messages and group discovery. Click your name or avatar to edit your profile. The cog opens appearance, notifications and privacy settings. Pull down at the top of the list to refresh. The app also refreshes when returning to the foreground and checks the live connection on chat open. **Sending, editing, reacting and confirming a deletion on the connected account affect real conversations.** Sign out to return to the welcome screen. GroupMe may reject a direct message or deletion. See [Editing and recovering messages](message-delivery.md) for caption changes and failed sends.

Right-click a chat or press Shift+F10 on its row to pin it, change notifications, assign a folder or archive it. Escape or a click outside the menu closes it.

Open chat details for Gallery, Calendar, Pinned messages when available, and Settings. In groups, **Polls** and **Members** appear directly above **Settings**. Open **Settings** for appearance, profile or group tools, blocking and reporting.

Click a sender’s avatar for a profile, direct chat and shared groups. Click the member count for a scrollable roster. Hover or right-click a message to reply, or focus it with Tab and press the Menu key or Shift+F10. A quoted reply links back to its parent, paging older history as needed. Press Escape to cancel a long search. Right-click your own message to request deletion and review the confirmation.

## Mentions and reactions

Opening a group fetches its roster asynchronously. Type `@` to search the roster. Select a name by click or keyboard. Sent and received [mention attachments](https://groupme-js.github.io/GroupMeCommunityDocs/api/common/attachments/) use IDs and text ranges. Mentions appear in bold in history. Edits inside a name unlink it.

Hover a reaction count for an anchored list of participant names and avatars. Hover a message to use the group’s default reaction or open the smiley picker. Click a reaction count to join it, click your reaction again to remove it, or choose another to replace it. Each person can have [one reaction per message](https://groupme-js.github.io/GroupMeCommunityDocs/api/conversations/reactions/). The composer smiley adds Unicode emoji and [GroupMe PowerUps](https://groupme-js.github.io/GroupMeCommunityDocs/api/common/emoji/). Search across the catalog or jump between packs using the bottom strip. Pack icons use the contrasting half of each two-theme image. The composer picker stays open for multiple selections. Messages containing only PowerUps display as larger stickers. Backspace removes one at a time. The editor keeps the wire conversion separate from the on-screen graphemes.

See [Attachments and media](../media.md) for files, videos, links and the gallery.

## Local inbox and history

The chat list shows GroupMe PowerUps inline with the latest message or draft. For unopened groups, the app decodes the emoji attachments in the [group preview](https://dev.groupme.com/docs/v3) without fetching chat history. Run `cargo run --locked -- --local --preview --powerups` to see a single PowerUp and a pair mixed with text.

The [inbox layout](../../src/app/organization.rs) keeps local archive markers, folder membership and pin order separate from service membership. Search and keyboard navigation share the filtered list. An incoming message or refreshed summary with a different message ID at the same or a later time clears the local archive marker. Leaving a group still blocks posting. The desktop reads inbox settings at startup and saves them atomically on normal exit.

The desktop keeps a bottom-relative scroll offset for each window and chat during the session. Quoted replies, gallery posts and the first unread marker share a cancellable paging loop. Return restores the saved offset, adjusted for new arrivals. Explicit unread reminders stay local until Latest or Mark all read. The [community v4 lookup](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/messages/#show-a-specific-message) resolves group quote previews. The adapter checks the returned ID and falls back to verified history for missing or unsupported lookups. DMs use history directly. Only synthetic HTTP fixtures have verified the v4 response shape here.

Gallery pages share a cursor across Media and Files. Each window filters its own view. File details are requested in batches from the originating chat. Synthetic group and DM responses containing the same document decoded identically with and without `acceptFiles=1`, including ordinary history and quote fallback. The fixtures cannot establish whether GroupMe omits attachments on unflagged requests. History and quote URLs remain unchanged pending service evidence.

[Back to the guide](../guide.md)
