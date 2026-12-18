# Group likes and notices

Open **Group settings → Group like and notices** to see the current icon and the policies GroupMe reports. Owners and admins can choose a PowerUp or reset to the heart. Compare the preview with the current icon, then select **Apply to group**. The quick like and **Group default** in the reaction picker follow the confirmed setting. If verification fails, reopen settings before deciding whether to try again.

Select a group of related notices to read every update. Open group info for topic changes, check members after a role change, jump to a referenced pinned message, or open an individual poll. Quiet removals may produce no notice. The policy list is read-only.

## Implementation and limits

## Group reaction defaults and notices

The [community group update](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/) sends only `like_icon`. The service checks identity, active membership, owner/admin access and the previous icon on a fresh group read. It verifies the new value before updating the reaction cache. Explicit null means the default heart. Missing or unknown values disable editing. Reset sends the Unicode heart using the existing reaction format. Group-level acceptance of this reset is unverified outside fixtures. Writes are never retried automatically.

[System notifications](https://groupme.com/blog/group-chat-take-control-of-system-notifications) and quiet removal behavior are server controlled. The panel only reports returned notification flags, membership/event/album categories and Copilot permission. No voice restriction or policy write is assumed. [Group events](https://groupme-js.github.io/GroupMeCommunityDocs/api/common/events/) are grouped by day and category while keeping each message and poll key. Pin event names and numeric target fields are fixture assumptions. Missing targets have no jump action. Test captures use `--local --preview --group-like --like-preview` or `--local --preview --notices`.

[Back to the guide](../guide.md)
