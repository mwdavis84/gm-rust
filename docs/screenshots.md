# One chat, three layouts

These Windows captures use the built-in Blue Ridge Crew fixture. Widths are in logical pixels, so the PNG dimensions depend on display scaling. Select an image to inspect it at full size.

## One column · below 600 px

The chat list and the conversation take turns filling the window. Use the back arrow or Escape to return to the list.

| Light · Chat list | Dark · Conversation |
| --- | --- |
| ![Chat list with unread counts](screenshots/narrow-light.png) | ![Conversation with a shared landscape and reactions](screenshots/narrow-dark.png) |

## Two columns · 600 to 1,199 px

The list stays visible as you switch chats. The dark example has a custom emoji in the draft.

![Light two-column chat with Blue Ridge Crew selected](screenshots/standard-light.png)

![Dark two-column chat with an emoji in the composer](screenshots/standard-dark.png)

## Three columns · 1,200 px and up

Group details stay beside the timeline. The light example opens the member list over the conversation.

![Dark three-column layout with group portrait and navigation](screenshots/wide-dark.png)

![Light three-column layout with the member list open](screenshots/wide-light.png)

## Reproduce the captures

Use a graphical desktop and the default debug target directory. Run each command from the repository root. The [preview scenarios](../src/app/preview.rs) opens the app, captures the main window and exits. Copy each result before generating another image in the same theme. The commands overwrite `target/light.png` or `target/dark.png`.

```powershell
cargo run --locked -- --local --preview --narrow --light --empty
cargo run --locked -- --local --preview --narrow
cargo run --locked -- --local --preview --light
cargo run --locked -- --local --preview --emoji
cargo run --locked -- --local --preview --wide
cargo run --locked -- --local --preview --wide --light --members
```

The commands follow the image order above. Review the output before copying it into [screenshots/](screenshots/). Times and dates follow the local clock. Keep captures limited to fixtures.
