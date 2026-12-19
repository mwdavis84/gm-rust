# Incoming voice notes

Choose **Play** on a voice note to download it. On Windows the player shows
the waveform when present and supports pause, seek, playback speed and replay.
Press Escape to dismiss an open speed selector or close the player. Other
platforms hand the temporary M4A to the default media player.

For playable notes, CrabMe hides GroupMe’s standalone update warning.
Captions and warnings on notes without a supported audio source stay visible.

| Conversation | Evidence | Playback |
| --- | --- | --- |
| Group | An authorized read-only check of a sent note using the remembered CrabMe sign-in | The authenticated M4A download succeeded and Windows MediaPlayer reached the end. |
| Direct message | Synthetic history and audio only | The same controls apply to recognized attachments. Live DM access is unverified. |

The [public API](https://dev.groupme.com/docs/v3) does not document a general
voice download contract. The adapter recognizes the observed three-segment
M4A path on `https://m.groupme.com`. A missing or unfamiliar source leaves
Play disabled. Only an explicit playback request uses the authenticated media
client. A known CDN redirect gets a fresh request without credentials.
The client limits voice audio to 25 MiB and checks the ISO media signature.
It bypasses the image cache. Windows releases the temporary file when the
player closes. Other platforms keep the latest file for the external player
until another voice note replaces it or the session ends.

Duration is in seconds. Normalized peaks can be an array or JSON string.
The history cache can include raw attachment metadata. CrabMe suppresses
duplicate audio and transcript links in other media and link previews.
A transcript link can be present, but the client does not request it.
Check [GroupMe](https://groupme.com/blog/voice-messages-now-silent%E2%80%91mode-friendly)
for transcripts.

## Local checks

Use `--local --preview --voice-notes` for a group or add `--voice-dm` for a
direct message. On Windows, add `--voice-player` to exercise the player.
The fixture is a generated three-second 392 Hz tone with fades. To run the
native playback test, use
`cargo test --locked --bin CrabMe voice_player_pause_seek_speed_and_replay -- --ignored`.

[Back to the guide](../guide.md)
