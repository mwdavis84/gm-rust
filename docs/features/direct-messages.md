# Direct messages

Choose **New chat** (the pencil above chat search), then **New DM**. Search recent chats, contacts and members of groups you’ve opened. **Browse groups** loads a selected roster on demand. Choose a person or press Enter on the first match to open a thread. Opening it sends nothing.

To correct your own recent DM or caption, open its message menu and choose **Edit message**. See [Editing and recovering messages](message-delivery.md) for time limits and delivery checks.

## Implementation and limits

The [recipient picker](../../src/app/recipient.rs) requests contacts once per opening and combines them with recent peers and loaded rosters by user ID. Browsing a group reuses its roster request. The existing direct conversation action creates a local thread when needed. Only Send posts a message.

[Back to the guide](../guide.md)
