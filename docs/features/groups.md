# Group management

Admins can open **Visibility and admission** in group settings to review who can find and join a group. Searchable groups appear in Discover. Hidden groups may still admit people with an invitation. [Approval and the optional join question](https://support.microsoft.com/en-us/groupme/what-is-who-can-join-in-groupme-and-how-can-i-use-it) are separate from discovery. Review the audience before saving. CrabMe sends only changed [group settings](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/) and checks the returned policy. Missing settings remain unavailable.

**Join requests** reads pending applicants on demand. Refresh after changes on another device. Answers and mutual group counts appear when supplied. The [community inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md) lists individual and batch approval routes, but does not establish the decision values, response shape or client authorization. Only local samples support decisions in CrabMe. Use GroupMe for live decisions. The inventory also lists location search and group location routes without a verified publishing contract. Existing locations, category, membership limit and campus restrictions are read-only when available.

Open chat details and choose **Settings → Group settings**. The timeline and composer share an 800-pixel maximum width. Your own successful sends return to the bottom. Consecutive join, leave or removal notices on the same day can be expanded. Deletion events replace known originals in place. If history omits the original entirely, the app suppresses the deletion notice without guessing its position.

Click your name or avatar at the bottom of the chat list to preview your account name and picture. **Save account** updates your GroupMe identity. Group-specific names and pictures stay in place. In local mode the changes last until you restart.

In local mode, **Blue Ridge Crew** gives you the owner role. In **Group settings**, select **Edit** beside the group name to change its name, topic and picture. Select **My profile in this group** to change your nickname and picture for this group alone. In **Members**, search the list or use the menu beside a person. **Add** supports selecting multiple contacts across searches. **Former** lists past members and **Banned** shows blocked memberships. All changes require confirmation. Local edits reset when you restart the app.

The [shared permission rules](../../crates/chat/src/groups.rs) reflect [Microsoft's permission options](https://support.microsoft.com/en-us/groupme/what-are-group-permissions-in-groupme) and the [GroupMe web client](https://web.groupme.com/). The [GroupMe adapter](../../crates/groupme/src/api/management.rs) reads the current group before each write. The server makes the final decision.

| Operation | Who can do it |
| --- | --- |
| Edit your group profile | Active members |
| Change group details, add people, remove regular members | Owners, admins and members in groups that allow everyone to manage the roster |
| See inactive memberships and ban a member who left | Owners and admins |
| Promote or demote admins, remove an admin, transfer ownership, delete the group | Owner |
| Leave | Members other than the owner |

GroupMe uses [membership IDs for removal](https://dev.groupme.com/docs/v3) and [user IDs for ownership transfer](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/). The app pages through [GroupMe contacts](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/contacts/) on demand. **Live invitations may require the official app.** The [community member API notes](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/members/) describe additional verification on member additions. The client uses the current OAuth session and checks asynchronous results for each selected user. It reports rejected, pending or partial results without retrying the write.

[Back to the guide](../guide.md)
