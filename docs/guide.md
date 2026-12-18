# Using CrabMe

## Try the local fixtures

Run `cargo run --locked --no-default-features` from the repository root. The local account, conversations, history, sent messages, images and likes live in memory and reset on restart. There are 72 conversations. Blue Ridge Crew has 2,005 messages for paging tests. Drag a PNG, JPEG, WebP or animated GIF into a conversation, or use the system file chooser. The local emoji picker has a two-image test pack. Send `https://example.com/` in local mode to exercise the sample link card without making a network request. Drafts and messages are shared with pop-out windows.

Choose All, Unread, DMs, Groups or a folder below search. Counts reflect the search text. Ctrl+Tab and Ctrl+Shift+Tab cycle through matches. Use … beside a chat to pin it, move it up or down among visible pins, or choose a folder. Choose the highlighted folder again to remove it. Archive hides a chat locally until a new message arrives. To bring it back sooner, open Archive and choose … then Restore. Pins, folders and archives survive a normal restart. Drafts do not.

[Resize the window](screenshots.md) to change layouts. In one column the back arrow or Escape returns to chats. Use the theme button to switch between light and dark.

Opening an unread conversation takes you to its first unread post. Choose **First unread** to revisit the divider or **Latest** to go to the bottom. Use **Mark unread** in a message menu for a reminder during this session. Follow a quote or a gallery photo’s **Jump to message** to see the original in context. Escape cancels the search for older pages. **Return** goes back to your previous position.

## Shortcuts

| Shortcut | Action |
| --- | --- |
| Tab / Shift+Tab | Move focus within the active window or dialog. Space or Enter activates a focused button |
| Menu key / Shift+F10 | Open the actions menu (reply, react, add reaction, mark unread, copy, delete) for the message that has focus. Tab reaches each message in the loaded part of the timeline, and Enter or Space on a message also opens its menu. Tab moves through the menu and Escape closes it, returning focus to the message |
| Ctrl+K | Focus chat search |
| Enter | Open the first search result or send a message |
| Shift+Enter | Insert a line break. The composer wraps, grows to four lines, then scrolls vertically |
| Ctrl+C / Cmd+C | Copy the selected message text. Right-click a message to copy the whole message |
| Ctrl+Tab / Ctrl+Shift+Tab | Cycle through matching chats |
| Ctrl+V / Cmd+V | Paste a bitmap or text into the composer |
| Up / Down, Enter | Select and insert a suggested mention |
| Ctrl+O | Open or focus the selected conversation in its own window |
| Esc | Close the image, gallery, picker, or mention suggestions, then clear search or close a pop-out |

## Connected chats

After sign-in, groups and [direct messages](https://groupme-js.github.io/GroupMeCommunityDocs/api/dms/) appear together in chronological order. Groups have square avatars. DMs have circles. Select a conversation to load the newest 40 messages and scroll up for older pages. The double check marks all chats read locally. Pull down at the top of the list to refresh. The app also refreshes when returning to the foreground and checks the live connection on chat open. **Sending, reacting and confirming a deletion on the connected account affect real conversations.** Sign out to return to the welcome screen. GroupMe may reject a direct message or deletion. Failed sends restore the draft.

Click a sender’s avatar for a profile, direct chat and shared groups. Click the member count for a scrollable roster. Hover or right-click a message to reply, or focus it with Tab and press the Menu key or Shift+F10. A quoted reply links back to its parent, paging older history as needed. Press Escape to cancel a long search. Right-click your own message to request deletion and review the confirmation.

## Typing and seen receipts

Open conversation info to choose **Share when I’m typing** for that chat. Only a typing signal leaves your device. In an approved DM, **Show seen receipts** displays incoming acknowledgments in the chat header. Both settings start off and reset on sign-out. **Share seen receipt** tells the other person you read the latest incoming message shown above the button. Opening a conversation, scrolling and **Mark all read** never send a receipt. Pending and unverified requests have no sharing controls.

## Mentions and reactions

Opening a group fetches its roster asynchronously. Type `@` to search the roster. Select a name by click or keyboard. Sent and received [mention attachments](https://groupme-js.github.io/GroupMeCommunityDocs/api/common/attachments/) use IDs and text ranges. Mentions appear in bold in history. Edits inside a name unlink it.

Hover a reaction count for an anchored list of participant names and avatars. Hover a message to use the group’s default reaction or open the smiley picker. Click a reaction count to join it, click your reaction again to remove it, or choose another to replace it. Each person can have [one reaction per message](https://groupme-js.github.io/GroupMeCommunityDocs/api/conversations/reactions/). The composer smiley adds Unicode emoji and [GroupMe PowerUps](https://groupme-js.github.io/GroupMeCommunityDocs/api/common/emoji/). Search across the catalog or jump between packs using the bottom strip. Pack icons use the contrasting half of each two-theme image. The composer picker stays open for multiple selections. Messages containing only PowerUps display as larger stickers. Backspace removes one at a time. The editor keeps the wire conversion separate from the on-screen graphemes.

See [Attachments and media](media.md) for files, videos, links and the gallery.

## Group management

Admins can open **Visibility and admission** in group settings to review who can find and join a group. Searchable groups appear in Discover. Hidden groups may still admit people with an invitation. [Approval and the optional join question](https://support.microsoft.com/en-us/groupme/what-is-who-can-join-in-groupme-and-how-can-i-use-it) are separate from discovery. Review the audience before saving. CrabMe sends only changed [group settings](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/) and checks the returned policy. Missing settings remain unavailable.

**Join requests** reads pending applicants on demand. Refresh after changes on another device. Answers and mutual group counts appear when supplied. The [community inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md) lists individual and batch approval routes, but does not establish the decision values, response shape or client authorization. Only local samples support decisions in CrabMe. Use GroupMe for live decisions. The inventory also lists location search and group location routes without a verified publishing contract. Existing locations, category, membership limit and campus restrictions are read-only when available.

Open **Settings** in the chat header. The timeline and composer share an 800-pixel maximum width. Your own successful sends return to the bottom. Consecutive join, leave or removal notices on the same day can be expanded. Deletion events replace known originals in place. If history omits the original entirely, the app suppresses the deletion notice without guessing its position.

Use **Edit account profile** in the sidebar to preview your account name and picture. **Save account** updates your GroupMe identity. Group-specific names and pictures stay in place. In local mode the changes last until you restart.

In local mode, **Blue Ridge Crew** gives you the owner role. Try changing the group name, topic and picture, or select **My profile in this group** to change your nickname and picture for this group alone. In **Members**, search the list or use the menu beside a person. **Add** supports selecting multiple contacts across searches. **Former** lists past members and **Banned** shows blocked memberships. All changes require confirmation. Local edits reset when you restart the app.

The [shared permission rules](../crates/chat/src/groups.rs) reflect [Microsoft's permission options](https://support.microsoft.com/en-us/groupme/what-are-group-permissions-in-groupme) and the [GroupMe web client](https://web.groupme.com/). The [GroupMe adapter](../crates/groupme/src/api/management.rs) reads the current group before each write. The server makes the final decision.

| Operation | Who can do it |
| --- | --- |
| Edit your group profile | Active members |
| Change group details, add people, remove regular members | Owners, admins and members in groups that allow everyone to manage the roster |
| See inactive memberships and ban a member who left | Owners and admins |
| Promote or demote admins, remove an admin, transfer ownership, delete the group | Owner |
| Leave | Members other than the owner |

GroupMe uses [membership IDs for removal](https://dev.groupme.com/docs/v3) and [user IDs for ownership transfer](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/). The app pages through [GroupMe contacts](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/contacts/) on demand. **Live invitations may require the official app.** The [community member API notes](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/members/) describe additional verification on member additions. The client uses the current OAuth session and checks asynchronous results for each selected user. It reports rejected, pending or partial results without retrying the write.

## Campus

Choose **Campus** in the sidebar to browse school groups, filter visible students or check your own school profile. Names filter the current page. Choose **Apply** to search by class year or numeric major code. The local fixture includes class 2028 and major 3702. To choose a student for a group, use **Members → Add → Campus**. Review the selection in Add members before confirming. In **My profile**, review the audience before saving. Change major codes separately from year and visibility. School verification and event publishing stay in GroupMe. See [Campus access](campus.md).

## Calendar and polls

Open **My Calendar** from the inbox calendar icon for a month or week agenda. It only shows events already loaded for this account, including from message cards. Open a chat’s Calendar to load its events. Unanswered includes active events with no recorded reply and an open RSVP window. It cannot identify every personal invitation. Search uses loaded attendee IDs and available roster names. Overlap hints include other active, non-declined events even when filters hide them.

Choose a chat name to open it, or **Details** for attendees and series controls. **Series** compares loaded occurrences across dates with the earliest loaded one. Differences are hints, since the original schedule may be unavailable. Inline replies affect one date. **Duplicate** opens a new editable local-time draft without the photo, repeat rule, attendees or reminders. **Remind here** shows a one-time in-app alert ten minutes before the start while CrabMe runs on this account. It does not change GroupMe reminders.

Click a chat title to open the details pane. Click outside it or press Escape to dismiss it. At 1,200 logical pixels and above the pane stays beside the conversation. Open **Calendar** or **Polls** there, or use **+** in the composer to attach media and files or create an event or poll. In two columns, the group avatar also opens details. Select the larger avatar there to view it. The **Blue Ridge Crew** sample includes both types a few messages above the bottom.

- [Group polls](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/polls/) support public or anonymous ballots with single or multiple answers. A choice records your vote immediately. Select a checked multiple-choice option again to clear it. Results appear after voting or at the end. Anonymous ballots discard voter IDs. [Poll limits](https://support.microsoft.com/en-us/groupme/troubleshooting-polls-in-groupme) include 2–10 choices and a deadline within 14 days. The creator can end voting early after confirmation. [Published choices are fixed](https://support.microsoft.com/en-us/groupme/how-do-i-add-a-poll-to-a-groupme-chat).
- [Calendar events](https://groupme-js.github.io/GroupMeCommunityDocs/api/conversations/calendar/) follow the system locale and Windows regional preferences. Type a date or time or use the adjacent picker. An all-day event includes the end date shown in the form. The wire format uses an exclusive end. You can add a location, photo, description, links, two reminders, a scheduled call and a daily, weekly, monthly or yearly repeat. Nonrecurring group events can have capacity limits and waitlists. Choose Going, Maybe or Can’t go inline. Select your answer again to withdraw. Details show attendees and creator controls. For series, changes to RSVPs and confirmed cancellations default to a single occurrence.
- The calendar requests a year of history plus upcoming events, following up to ten pages of 100. Older cards load independently. The Cancelled tab can show only items returned by the service or retained in this session. GroupMe may omit removed items. The app uses the v4 RSVP endpoint and v3 event and poll endpoints. Local tests cover these requests with synthetic credentials. Availability on individual OAuth accounts is unverified.
- In a connected session, creating a poll or event immediately posts it in the chat. Votes, RSVPs and confirmed changes affect the real group.
