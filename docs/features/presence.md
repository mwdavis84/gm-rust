# Typing and read receipts

Open the **Settings** cog beside your name. Under **Privacy**, **Share when I’m typing** applies to eligible groups and approved DMs where you can post. **Show read receipts** displays incoming receipts in approved DM headers. Both switches start off and reset on sign-out. CrabMe never sends a read receipt.

## Service behavior

[Conversation activity](../../crates/groupme/src/api/push/presence.rs) follows the union of open chats across windows. It uses [community Bayeux channels](https://groupme-js.github.io/GroupMeCommunityDocs/api/ws/) and [five-second typing signals](https://groupme-js.github.io/GroupMeCommunityDocs/api/ws/messageTypes/). A DM needs explicit inbox approval status and no request flag. A request blocks activity for the session.

The [community inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md) lists v4 read_receipts and conversations/mark_all_read. Their disclosure behavior and client access are unverified, so cross-device writes stay disabled. Inbox markers can inform unread counts. They never identify readers. Incoming DM display accepts a matching peer, chat and sent message in a synthetic read_receipt event. Event spelling, delivery, channel control and v2 access are fixture-tested only.

[Back to the guide](../guide.md)
