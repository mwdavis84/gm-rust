# Editing and recovering messages

Open the menu on your own recent group message or DM with a right-click or Shift+F10. Choose **Edit message**. Edit the text or caption, then use **Save** or Enter. Escape cancels. The original attachments and reply stay in place. The ordinary draft stays separate. **Edited** appears beside the sent time in the chat and its pop-out.

[GroupMe's editing guide](https://groupme.com/blog/groupme-just-made-messaging-smarter-with-the-ability-to-edit-messages-after-sending-learn-how-to-edit-text-and-captions-in-just-a-few-taps) describes a 15-minute window, extended to 30 days for announcement admins. The client checks authorship, type, posting access and time. GroupMe makes the final decision. A rejected edit leaves the proposed change open. DM edits use the normal 15-minute window. Unsupported attachments and topics have no edit command.

The [community group route](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/messages/#edit-message) takes a v4 PUT with text and attachments. A fresh read verifies the original. A concurrent change detected before the PUT stops the edit. This read and write are separate operations.

For groups and DMs, CrabMe follows the GroupMe web editor and sends only mentions and PowerUps encoded against the revised text. A plain caption sends an empty attachment list. GroupMe keeps the original media and reply. Resubmitting the image metadata from the read can cause HTTP 400.

The [DM route](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/messaging.md) reads the original with the v3 single-message endpoint and uses the peer ID for the v4 PUT, consistent with [the bridge’s edit fixture](https://github.com/beeper/groupme/blob/main/pkg/connector/edits_test.go). If single-message reads are unavailable, the client checks the exact ID in history. It verifies the author and peer before writing and checks the response against the same conversation. A denial leaves the proposed text available. The client never tries a second write route.

A [structured update](https://github.com/beeper/groupme/blob/main/pkg/connector/edits_test.go) carries the original message ID in `event.data.message_id` and revised content in `event.data.message`. The timeline tracks the newest timestamp per conversation and original ID. The GroupMe adapter uses numeric revision order to break same-second ties. A full history page can retain a hidden leading cursor for paging. Repeated notices never add a visible row. Deletion takes precedence. Received group and direct edits use the same content decoder.

## Sending and retrying

The composer counts the 1,000-character limit with each PowerUp encoded as one placeholder. Use the arrows under attachment previews to change their order. A possible duplicate warning is advisory. It compares text with the last visible message and checks for repeated attachments within the draft.

Sending scrolls the conversation to the newest message. The [timeline](../../src/motion.rs) accounts for the space freed by clearing the composer when it adds the pending row. Pending and delivered messages use the same spacing, including in compact mode. A [layout test](../../src/app/tests/composer.rs) checks the position of existing messages through submission and confirmation.

A failed upload or rejected send stays above the composer in its original chat. **Edit** revises its text, **Retry** submits it again and **Discard** asks for confirmation. You can write a new draft while resolving the previous send. Recovery state is held in memory for this session.

If GroupMe might have accepted the post, use **Check delivery**. A matching author and client ID in that chat's live updates or history clears the pending copy. The client never retries automatically. If the newest page has no match, **Retry anyway** reuses the original ID. A missing match does not prove failure. Check the conversation first because [GroupMe documents only a one-minute deduplication interval](https://dev.groupme.com/docs/v3#messages).

## Verification

[Desktop tests](../../src/app/tests/delivery.rs) exercise out-of-order updates, deleted targets, cached and older pages, pop-outs, retry, cancellation and late echoes. [HTTP fixtures](../../crates/groupme/src/api/tests/edits.rs) check the outgoing attachment list, the returned photo, file and reply, and rejection paths. The automated tests use synthetic data. Run `cargo run --locked -- --local --preview --delivery-test --narrow` for a delivery warning alongside a newer draft.

Live group edits confirmed that history retained the original ID and send time and included a structured update with the new text. A photo caption edit kept the photo in place. History can briefly show the old caption after a successful edit. DM writes have fixture coverage only.

[Compact dark view](../screenshots/delivery-narrow-dark.png) · [Wide light view](../screenshots/delivery-wide-light.png)
