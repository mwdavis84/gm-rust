# Profiles

In Blue Ridge Crew, try Maya Chen for a full profile or Sam for a minimal one. **Show photos** loads the gallery. Select a photo to enlarge it. **Open song on Spotify** opens a track only when clicked. The demo track ID is synthetic.

## Implementation and limits

Opening a profile requests viewer-specific details from [the account endpoint](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/) or [the shared-groups endpoint](https://groupme-js.github.io/GroupMeCommunityDocs/api/account/contacts/). Synthetic fixtures exercise nested and flat responses. Visibility and field names remain unverified against live accounts. Missing fields stay absent, numeric interest and major codes have no local name mapping, and profile details expire on dialog close. Photos use the media pool only after a click. Song URLs become canonical Spotify track links without tracking parameters. There is no provider lookup, artwork fetch or playback.

[Back to the guide](../guide.md)
