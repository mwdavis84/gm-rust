# Finding a group

Open **Inbox tools → Discover groups**. Browse Popular or Trending, search by topic, or choose Nearby and enter decimal coordinates manually. Search sends them to GroupMe. Switching tabs or closing the dialog clears them. If discovery is unavailable, check your permissions in GroupMe.

Select a group to see its description and any membership question. **Open GroupMe** takes you to the web app. Find the group by name in Discover to request access. Come back to check your membership, or choose **Check membership** later if approval is pending. Groups you already belong to open directly after verification.

## Implementation and limits

## Group discovery

[Discovery](../../src/app/discovery.rs) uses a transient dialog with account and request checks. The [service adapter](../../crates/groupme/src/api/discovery.rs) follows the [community directory reference](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/directories/) for v1 offset paging, popular and trending lists and v3 previews. Nearby alone includes manual coordinates using the documented `lattitude` spelling. This spelling, access permissions and pending status fields are fixture assumptions. Search location and results are never written to preferences. The app does not request device verification or submit join requests. A fresh list and active roster entry are required to open a discovered membership.

[Back to the guide](../guide.md)
