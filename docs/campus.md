# Campus access

Choose **Campus** in the sidebar to browse school groups, filter visible students or check your own school profile. Names filter the current page. Choose **Apply** to search by class year or numeric major code. The local fixture includes class 2028 and major 3702. To choose a student for a group, use **Members → Add → Campus**. Review the selection in Add members before confirming. In **My profile**, review the audience before saving. Change major codes separately from year and visibility. School verification and event publishing stay in GroupMe.

CrabMe checks the current account’s directory membership on each request. It accepts a single school directory from the membership endpoint. It does not infer eligibility from a verified email, a school name on a profile, group membership or a recommendation. An empty response, ambiguous membership, explicit denial or a school change stops the lookup. Verify or switch schools in GroupMe.

All examples below are synthetic. No live OAuth session was used. “Fixture” means the adapter and interface were tested with a simulated response. Actual access depends on GroupMe. Read access never establishes permission to write.

## Reads

| Surface | Evidence and behavior |
| --- | --- |
| Membership | Fixture for `GET /v3/directories`. Accepts the [OpenGM directory](https://groupme-js.github.io/GroupMeCommunityDocs/api/groups/campus/) and [enveloped membership list](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/models.md). |
| School groups | Fixture for `GET /v1/search/directories`. Only groups matching the current school ID appear. Name filtering applies to the current page. |
| Students | Fixture for `GET /v1/search/directory/users`. The service controls visibility. Graduation year and numeric major code are optional server filters. Name filtering stays on this page because a server name parameter is unconfirmed. Results omit the current user, blocked or hidden entries, and explicitly foreign school IDs. Only names, IDs and academic filters are retained in the open panel. No roster export, persistent directory cache or profile enrichment. |
| My profile | Fixture for [users/me](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/). Shows only the current account’s returned year, major codes and visibility. Incomplete profiles are unavailable for editing. |
| School events | [Campus event discovery](https://groupme.com/blog/the-fastest-way-to-fill-the-room-post-your-event-to-groupme-campus) is documented for the official app. No verified school event feed response for this client. Group calendars cannot stand in for Campus events. |
| Categories | The [community inventory](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/endpoints.md) lists category group lookup. A category is insufficient evidence of school membership or Campus visibility. No Campus category feed enabled. |
| Nearby recommendations | The inventory lists nearby directory search and recommendations. Neither is verified as school-scoped. Both remain disabled. No coordinates are collected. |
| Shared interests | [GroupMe v16](https://groupme.com/blog/v16) describes school suggestions and mutual connections. No verified OAuth contract for a shared-interest feed. CrabMe does not infer it from profile interests. |

## Writes

| Operation | Support |
| --- | --- |
| Roster picks | A visible student can be staged through Add members. This uses the existing group permission check, confirmation, and member-add result handling. Selecting a student never sends an invitation by itself. Membership can still be denied. |
| Majors | Fixture for [PUT /v3/directories/user/majors](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/) with `{"codes":["5506"]}`. Only a matching list confirms the update. Enter distinct codes separately from other edits. Clearing all majors is unavailable. |
| Graduation year and visibility | Fixture for [PUT /v3/directories/user/membership](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/#set-graduation-year-and-domain-visibility) with `{"graduation_year":null,"campus_profile_visibility":"hidden"}`. Requires an explicit audience review and a matching account, school, year and audience in the response. Both update paths recheck membership and reject stale profiles before writing. Only synthetic success and refusal responses were used. |
| Event publishing | The official flow creates an Event Group and publishes it to a school audience. The separate publish permission and endpoint are unverified. Disabled. |
| Verification and leaving | Use GroupMe. No school email or verification code is requested by CrabMe. |

## Anonymized examples

A school membership can look like `{"response":[{"id":7,"type":"school_directory","name":"Example"}]}`. An empty membership list stops before any directory search. A student response such as `{"users":[{"id":"51","name":"Sam","graduation_year":"2028","majors":["3702"]},{"id":"52","hidden":true}]}` permits only Sam to appear. A verified school with `{"users":[]}` has no visible results on this page. It does not indicate failed verification. The account’s own `{"campus_profile_visibility":"hidden"}` may still be shown to its owner.
