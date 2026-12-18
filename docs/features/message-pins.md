# Pinned messages

Right-click a message to pin or unpin it. Click the banner for the full list or dismiss it for this chat. Reopen **Pinned messages** from chat details to refresh, remove a pin or jump to its original message. Older messages load as needed. Pin changes depend on server permissions.

## Implementation and limits

Message pins are a separate per-chat snapshot. Selection and opening the panel refresh it. A single request at a time reconciles writes against the service list, including concurrent removals. Account epochs and request IDs discard stale responses. Deletion events also redact pinned text.

[Back to the guide](../guide.md)
