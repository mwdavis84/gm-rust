# Portable video export

Install a recent FFmpeg with GIF, JPEG, H.264 (libx264) and AAC support. Put it on the app’s PATH or set `CRABME_FFMPEG` to its absolute path before launching CrabMe. Windows keeps the native trim editor without FFmpeg. macOS and Linux use a time selection without an in-app player and attach in-limit MP4s unchanged when the encoder is unavailable.

Choose an MP4 and drag the timeline handles to select a range. Choose an output, then click a setting to cycle its values. The Windows player shows the source. Edits apply to the exported copy.

- **GIF** makes a silent loop. Choose a maximum edge of 320, 480 or 640 pixels and 5, 10, 15 or 20 fps. Keep the selection between 2 and 500 frames. The size estimate assumes 0.6 compressed bytes per pixel per frame. Actual size depends on motion and color. The attachment limit is 25 MiB.
- **MP4** offers a centered square crop, clockwise rotation, speed, audio and quality controls. The player’s mute button affects playback only. Choose **Muted** in the export settings to remove audio.
- **JPEG** exports a poster as a separate image. Scrub to choose a point within the selection. Near the end the encoder seeks slightly earlier to find a decodable frame.

**Cancel export** keeps the selection for another attempt. Attaching the result adds it to the draft. Check the animation before sending.

## Implementation and limits

The [portable exporter](../../src/export.rs) shares the trim selection and staged MP4. FFmpeg is an optional user-installed executable, launched directly with local file inputs on a blocking worker. No codec binary is bundled. macOS and Linux inspect the local clip with FFmpeg and fall back to attaching the unchanged MP4 if inspection is unavailable. Windows keeps native playback, compression and trimming. Export jobs use temporary outputs, a shared cancellation flag and the existing account epoch and chat routing. Cancellation discards even a completed result before it enters the draft. The client decodes exported GIF frames and checks the frame count against the selection before attachment. The 500-frame limit matches the playback pool.

[Back to the guide](../guide.md)
