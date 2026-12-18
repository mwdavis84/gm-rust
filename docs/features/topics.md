# Topics

Open a group’s information panel to find **Topics** and their unread counts. Select a topic to open its own conversation. Its header links back to the parent. Search chats by parent or topic name. A megaphone marks an announcement where only admins can post. The group description in Settings remains independent.

In the local fixture, compare **Weekend plans** under **Blue Ridge Crew** and **Pick-up Soccer**. The first accepts messages and the second is an announcement where your account is a regular member. **Trail notices** demonstrates an announcement where you are an admin.

## Implementation and limits

[Topic discovery](../../crates/groupme/src/api/topics.rs) loads the [documented subgroup list](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/subgroups/) for parents reporting a positive `children_count`. At most four directories load together with a five-second overall limit. Parents remain available on failure. A missing topic under a refreshed parent is hidden until listed again, retaining any draft. If the list omits the count, CrabMe cannot infer which parents have topics.

Child IDs route history, sends, read markers, alerts and pop-outs. Only the parent supplies membership and roles. The composer stays locked while permissions are missing or if the topic type is unknown. The subgroup list and child message routes are fixture-tested assumptions. No topic creation or editing is included.

[Back to the guide](../guide.md)
