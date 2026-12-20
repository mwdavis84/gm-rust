# Join requests

## Request access

In [Discover groups](group-discovery.md), select a group that requires approval. For a private [invitation](invite-links.md), choose **Preview group**. Enter an answer if prompted, then choose **Request to join**. An unanswered question disables submission. If the question changes, reopen the preview before answering again.

Choose **Discover groups → My requests** to see pending groups for your account. Select one to check membership or cancel. **Keep request** leaves it pending. A private group may appear by number if its preview is unavailable. Pending groups do not open as active chats.

## Review applicants

In [Group settings](groups.md), owners and admins can choose **Visibility and admission → Who can join → Approval required**. Enable **Ask a join question** to customize the prompt. Review the audience before saving. Removing the question or opening admission clears the prompt.

The badge on **Inbox tools** counts applicants waiting for your decision across groups. Choose **Inbox tools → Join requests** and select a group to review it. The **Members** button and the request row in the member list show that group's count. Your own outgoing requests are separate.

Open **Group settings → Join requests** to see pending applicants. The current question may differ from the one an applicant answered. Select one or more people, choose **Approve** or **Decline** and confirm the names. Refresh after a partial result or a decision on another device.

## Implementation and limits

- The [applicant adapter](../../crates/groupme/src/api/discovery.rs) checks `memberships/states` for pending status. It uses the v3 join and revoke routes in the [community endpoint inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md). The join body can include a share token, directory ID and nested answer. The adapter rechecks the question before submission and reads membership state after a write.
- The [request queue](../../src/app/requests.rs) refreshes counts on account load, inbox refresh and opening Inbox tools. It uses one read of `groups/pending_memberships`. The summary response shapes are fixture assumptions. If unavailable, counts can be incomplete. Open Members as an admin to check an individual group. A newer group read takes priority over an older summary.
- The [admin adapter](../../crates/groupme/src/api/management.rs) rechecks roles and pending memberships before deciding. The [GroupMe web client](https://web.groupme.com/) uses a Boolean for a single decision and an action string plus membership IDs for a batch. CrabMe polls the batch status, then checks for remaining requests. It never retries the write automatically.
- HTTP tests use synthetic responses. OAuth access to these endpoints is unverified. The web client can require extra verification. Use **Open GroupMe** if the service declines a join. Check membership or refresh requests before resubmitting an uncertain change.

## Local walkthrough

Run `cargo run --locked --no-default-features`. Answer the question for Summit hiking club, then cancel it under **My requests**. Neighborhood garden already has a pending request. Try `crabme://join_group/900002/FixtureOnly` for the invitation flow. Open Blue Ridge Crew to review two sample applicants and edit admission settings. Changes reset on restart.
