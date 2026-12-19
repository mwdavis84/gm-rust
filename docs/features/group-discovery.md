# Finding a group

Open **Inbox tools → Discover groups**. Browse Popular or Trending, search by topic, or choose Nearby and enter decimal coordinates manually. Search sends them to GroupMe. Switching tabs or closing the dialog clears them. If discovery is unavailable, check your permissions in GroupMe.

Select a group to see its description and any membership question. For groups requiring approval, enter the answer if prompted and choose **Request to join**. Use **My requests** to [review or cancel a pending request](join-requests.md). Choose **Check membership** to check for approval. Groups you already belong to open directly after verification.

## Implementation and limits

## Group discovery

[Discovery](../../src/app/discovery.rs) uses a transient dialog with account and request checks. The [service adapter](../../crates/groupme/src/api/discovery.rs) follows the [community directory reference](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/directories/) for v1 offset paging, popular and trending lists and v3 previews. Nearby alone includes manual coordinates using the documented `lattitude` spelling. This spelling, access permissions and pending status fields are fixture assumptions. Search location and results are never written to preferences. For open groups or additional verification, complete the join in GroupMe. A fresh list and active roster entry are required to open a discovered membership.

[Back to the guide](../guide.md)
