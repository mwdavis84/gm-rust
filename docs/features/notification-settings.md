# Desktop notifications

Open **Settings → Notifications** beside your account for all chats. For one chat, right-click it and choose **Notifications**. Mute and snooze always take precedence. **Notify me → Mentions and replies** includes replies when the original post is loaded and belongs to you. A quiet-hours exception lets mentions and replies through, or allows a selected chat during quiet hours.

Enter a local time to snooze until its next occurrence. Leave both quiet-hours fields blank to turn the schedule off. Select **Preview** to see a sample. **Sender only** hides message content. **Hide details** also hides names. Both omit avatars. Choose **Apply** to activate the settings on this device. They persist on normal exit.

## Implementation and limits

[Notification rules](../../src/app/alerts.rs) run before fetching avatars and again before queuing delivery. Changing the rules invalidates pending previews. The same worker processes sign-out cleanup after any queued deliveries. The platform adapters remove generated thumbnails and dismiss accessible alerts.

[Back to the guide](../guide.md)
