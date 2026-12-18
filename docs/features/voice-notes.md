# Incoming voice notes

[GroupMe voice notes](https://groupme.com/blog/groupme-voice-notes-no-typing-required) and [transcripts](https://groupme.com/blog/voice-messages-now-silent%E2%80%91mode-friendly) are available in GroupMe. The [public API](https://dev.groupme.com/docs/v3) does not establish CrabMe OAuth access to the audio or transcript. The client recognizes the audio attachment described in [community messaging notes](https://tangled.org/dunkirk.sh/group-me-not/blob/main/docs/messaging.md) and the [GroupMe library attachment model](https://pkg.go.dev/github.com/beeper/groupme-lib#Attachment). Duration is interpreted in seconds. Normalized peaks may arrive as an array or a JSON string.

| Conversation | Synthetic history | Playback and transcript retrieval |
| --- | --- | --- |
| Group | Audio card, duration, waveform and transcript link presence | Unsupported in CrabMe |
| Direct message | Audio card, including missing audio and transcript | Unsupported in CrabMe |

Only synthetic responses were tested. The cards use metadata and never request either URL. As with other attachments, the existing history cache can contain raw attachment metadata. Listening, seeking, playback speed and transcript display remain disabled until authorized media origins, access requirements and transcript formats can be verified. Use GroupMe to listen or check for a transcript.

[Back to the guide](../guide.md)
