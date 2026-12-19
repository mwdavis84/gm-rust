# Using CrabMe

## Try the local fixtures

Run `cargo run --locked --no-default-features` from the repository root. The local account, conversations, history, sent messages, images and likes live in memory and reset on restart. There are 72 conversations. Blue Ridge Crew has 2,005 messages for paging tests. Drag a PNG, JPEG, WebP or animated GIF into a conversation, or use the system file chooser. The local emoji picker has a two-image test pack. Send `https://example.com/` in local mode to exercise the sample link card without making a network request. Drafts and messages are shared with pop-out windows.

Choose All, Unread, DMs, Groups or a folder below search. Counts reflect the search text. Ctrl+Tab and Ctrl+Shift+Tab cycle through matches. Right-click a chat to pin it, move it up or down among visible pins, or choose a folder. Choose the checked folder again to remove it. Archive hides a chat locally until a new message arrives. To bring it back sooner, open Archive, right-click the chat and choose Restore. Pins, folders and archives survive a normal restart. Drafts do not.

[Resize the window](screenshots.md) to change layouts. In one column the back arrow or Escape returns to chats. Use the theme button to switch between light and dark.

Opening an unread conversation takes you to its first unread post. Choose **First unread** to revisit the divider or **Latest** to go to the bottom. Use **Mark unread** in a message menu for a reminder during this session. Follow a quote or a gallery photo’s **Jump to message** to see the original in context. Escape cancels the search for older pages. **Return** goes back to your previous position.

## Shortcuts

| Shortcut | Action |
| --- | --- |
| Tab / Shift+Tab | Move focus within the active window or dialog. Space or Enter activates a focused button |
| Menu key / Shift+F10 | Open the context menu for the focused chat or the actions menu (reply, react, add reaction, mark unread, copy, delete) for the message that has focus. Tab reaches each message in the loaded part of the timeline, and Enter or Space on a message also opens its menu. Tab moves through the menu and Escape closes it, returning focus to the message |
| Ctrl+K | Search chats and messages |
| Enter | Open the first search result or send a message |
| Shift+Enter | Insert a line break. The composer wraps, grows to four lines, then scrolls vertically |
| Ctrl+C / Cmd+C | Copy the selected message text. Right-click a message to copy the whole message |
| Ctrl+Tab / Ctrl+Shift+Tab | Cycle through matching chats |
| Ctrl+V / Cmd+V | Paste a bitmap or text into the composer |
| Up / Down, Enter | Select and insert a suggested mention |
| Ctrl+O | Open or focus the selected conversation in its own window |
| Esc | Close the image, gallery, picker, or mention suggestions, then clear search or close a pop-out |

## Feature guides

- [Account and sign-in](features/account.md)
- [Connected chats, mentions, reactions and history](features/chats.md)
- [Typing and read receipts](features/presence.md)
- [Desktop notifications](features/notifications.md)
- [Group management and join requests](features/groups.md)
- [Campus](campus.md)
- [Calendar and polls](features/calendar.md)
- [Attachments and media](media.md)

Browse the [feature directory](features/) for additional guides.
