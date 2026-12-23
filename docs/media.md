# Attachments and media

## From draft to message

Choose **+ → Photos and videos** or **+ → File**, drop files on a chat, or paste a bitmap. A draft can hold ten attachments. The client uses the web client’s 25 MiB photo and 350 MiB video limits. The [v1 file service](https://groupme-js.github.io/GroupMeCommunityDocs/api/uploads/files/) has a [50 MiB limit](https://support.microsoft.com/en-us/groupme/how-do-i-share-a-document-in-groupme). The picker rejects executable, script, installer, shortcut, add-in and disk image extensions ([`valid_document`](../crates/chat/src/lib.rs)). Scroll the card strip to see more. Click a card to inspect it or use its circled X to remove it. Pasted bitmaps become PNGs. The picker preserves JPEG, PNG, WebP and GIF bytes, including any embedded metadata. Only Send starts a [GroupMe image upload](https://dev.groupme.com/docs/image_service). The client uploads each file and submits one message with the returned URLs. An interrupted send can leave uploaded files on the image service.

Oversized photos and Windows videos offer compression before attaching. The original file is unchanged. The image editor limits input to 256 MiB and 100 megapixels. Re-encoding can remove metadata. Animated GIF and WebP inputs use animated GIF output when compressed. Document cards save to a location you choose. A received file with a blocked extension is suggested as `attachment.download`. On Windows, saved attachments and images, and the temporary MP4 handed to the default player, get a `Zone.Identifier` stream marking them as Internet content, like a browser download ([zone.rs](../src/zone.rs)). Volumes without alternate data streams, such as FAT and exFAT, keep files untagged.

**Send** immediately puts a pending row in the conversation. Each attachment shows byte progress up to 99% while the service processes it. A check marks each confirmed upload. The message spinner remains until the server confirms the post. A [failed send](features/message-delivery.md) stays separate from the next draft. The offline service simulates progress.

See [file preparation](../src/prepare.rs), [attachment editing](../src/app/uploads.rs) and the [Windows camera and trim controls](windows.md#camera-and-video).

## Gallery and image viewer

Open the gallery from the chat header. The [gallery service](https://groupme-js.github.io/GroupMeCommunityDocs/api/conversations/gallery/) pages independently from message history using the oldest gallery timestamp. The local Blue Ridge Crew fixture has more than 100 gallery entries to exercise scrolling.

Select **Files** to filter loaded documents by name. **Load older files** requests another shared gallery page, which might contain only photos or videos. Use the download icon to choose where to save a copy, or **Message** to open the original post. In Blue Ridge Crew and Jules Rivera, try filtering for “route”. The attachment with unavailable details simulates an expired file.

Click an image, GIF or photo avatar to open the same [viewer](../src/viewer.rs). Use the wheel, zoom buttons or two-finger pinch on supported touchscreens. Drag to pan and click the percentage to reset. The viewer requests the original image and bypasses chat thumbnail downsampling for stills. Tap once to toggle the caption. **Jump to message** appears when that message is in the open conversation's loaded history. The download button saves the original file. Escape returns to the gallery or conversation.

## Copying media

Right-click an attachment in a conversation or the open viewer and choose **Copy image** or **Copy video**. In a message with several attachments, the one you clicked is copied. **Copy message** still copies text. In the viewer, Escape dismisses the menu before closing the viewer.

Still images paste at their original resolution. GIFs, other animated images and MP4s paste as files to preserve the full animation or clip. Paste them into CrabMe or another app that accepts files while CrabMe is open. CrabMe keeps a temporary file for the last media copy until you copy other media, switch accounts or exit. The Windows player reuses the downloaded MP4. On macOS and Linux, copy videos from the conversation before opening the system player.

## Video playback

Click a video in a draft, conversation or gallery. On Windows, [MediaPlayer](https://learn.microsoft.com/en-us/windows/apps/develop/media-playback/play-audio-and-video-with-mediaplayer) decodes video on a worker thread. Direct3D frames are displayed inside the originating window at up to 1,280 pixels on the long side. The client hides duplicated GroupMe video URLs and their web previews in messages with a matching video attachment. Use the bottom controls to pause, seek and mute. Escape stops playback. If playback fails, a button offers the system player. Other platforms use the system player. The app downloads clips on demand into temporary MP4 files. It keeps up to four paths per session for replay and attempts cleanup when they are released. The video download limit is 350 MiB.

## Link privacy

Web links open in the default browser. The first link in a visible message gets a preview from GroupMe's `/v1/urls/preview` endpoint. Embedded HTML is discarded. GroupMe-hosted preview images load automatically. **Load image** contacts the indicated external host directly, which can reveal your IP address to that host.

## Image memory and caching

The [media pool](../src/media.rs) shares a job, frame clock and texture handles across windows per resolved URL. Only visible surfaces request redraws. [GroupMe thumbnails](https://dev.groupme.com/docs/image_service) use 60 or 200 physical pixels for avatars and proportional 960 px variants for large stills on the legacy service. GIFs use originals. Newer media URLs can hand off to a GroupMe CDN. The app limits image downloads to 25 MiB, decoded frames to 192 MiB across the pool, and GIFs to 500 frames. Longer loops are truncated. GIF resolution decreases as needed to fit a 32 MiB frame budget.

The decoded image budget is separate from the [account cache on disk](windows.md#what-stays-on-disk).
