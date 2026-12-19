# Message search

Type once in **Search chats and messages** (Ctrl+K). The first two matching chats appear above results from loaded messages across chats. Choose **Show all** to expand the chat list. Select a message to jump to it.

![Chat and message results for one query](../screenshots/rail-search.png)

Choose **Filters** to refine the same query or press Ctrl+F to open message search. Enter text, a sender or a local date, or select any combination of Mentions, Attachments and Links. **Search loaded** shows the message count and oldest date checked. All chats includes loaded previews and history, so coverage varies by chat. With one chat selected, **Search older** checks up to ten earlier pages at a time, stopping at the first page with matches. Choose Stop to cancel. Select a match to open the surrounding messages.

In the Blue Ridge Crew fixture, search for “stone bridge” with Attachments selected and choose Search older to find the earlier photo caption.

## Implementation and limits

[Message search](../../src/app/search.rs) scans loaded messages after a 180 ms pause in typing or when you submit an advanced search. It keeps older-search cursors and snippets separate from timeline paging. An account epoch and per-request serial reject late pages after stopping or changing the query. Selecting a result delegates to the normal jump path so the timeline can load surrounding context.

[Back to the guide](../guide.md)
