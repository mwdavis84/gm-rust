# Typing and seen receipts

Open conversation info to choose **Share when I’m typing** for that chat. Only a typing signal leaves your device. In an approved DM, **Show seen receipts** displays incoming acknowledgments in the chat header. Both settings start off and reset on sign-out. **Send seen receipt once** tells the other person you read the latest incoming message shown above the button. Opening a conversation, scrolling and **Mark all read** never send a receipt. Pending and unverified requests have no sharing controls.

## Service behavior

[Conversation activity](../../crates/groupme/src/api/push/presence.rs) follows the union of open chats across windows. It uses [community Bayeux channels](https://groupme-js.github.io/GroupMeCommunityDocs/api/ws/) and [five-second typing signals](https://groupme-js.github.io/GroupMeCommunityDocs/api/ws/messageTypes/). The explicit [DM receipt](https://groupme-js.github.io/GroupMeCommunityDocs/api/dms/) posts a single message ID and chat key to v2. The server may update the time on a newer read position. A different returned ID is unconfirmed. A DM needs explicit inbox approval status and no request flag. A request blocks activity for the session.

The [community inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md) lists v4 read_receipts and conversations/mark_all_read. Their disclosure behavior and client access are unverified, so cross-device writes stay disabled. Inbox markers can inform unread counts. They never identify readers. Incoming DM display accepts a matching peer, chat and sent message in a synthetic read_receipt event. Event spelling, delivery, channel control and v2 access are fixture-tested only.

[Back to the guide](../guide.md)
