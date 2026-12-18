# Former groups

Open **Former groups** in the sidebar and search by name. In local mode, Book exchange can be rejoined and Alumni network declines the request. Removed members need someone in the group to add them back. Pending requests do not open chats. Use **GroupMe help** for [official rejoin instructions](https://support.microsoft.com/en-us/groupme/how-do-i-join-or-rejoin-an-existing-group-in-groupme).

## Implementation and limits

[Former groups](https://dev.groupme.com/docs/v3#groups) belong to an account, independently of the former-member roster. A [rejoin](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/#rejoin) rechecks the list, issues one write and verifies active membership in a fresh group response before restoring the conversation. Approval and restriction fields are synthetic fixture assumptions. Live eligibility and approval behavior remain unverified.

[Back to the guide](../guide.md)
