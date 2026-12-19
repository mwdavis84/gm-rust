# Contact safety

On a profile or in the DM’s **Settings**, choose **Block or unblock**, review the effect and confirm. Open **Settings → Blocked contacts** beside your account to review your own list. Blocking stops incoming direct messages. Group members can still see each other in shared chats. Group bans are separate.

**Report contact**, **Report message** and **Report group** open [official reporting instructions](https://support.microsoft.com/en-us/groupme/how-do-i-report-abuse-in-groupme). Complete the report in GroupMe. CrabMe does not include account identifiers or conversation text in the link.

## Implementation and limits

The [blocks API](https://dev.groupme.com/docs/v3#blocks) distinguishes the signed-in account’s list from the between-accounts check. Only the list enables unblocking. The adapter verifies a successful write by reading the list again. Contact safety does not mutate group memberships. Reporting opens a fixed Microsoft Support URL.

[Back to the guide](../guide.md)
