# Designing choices in CrabMe

Start with what the person came to see or do. Someone opening Members wants
to find a person. Someone editing a photo wants to see the photo. Give that
content the most space and put tools beside the thing they affect.

## Choose a control by what happens next

| Intent | Pattern | Example |
| --- | --- | --- |
| Move between related views | A single tab strip with a baseline, one underline and a stronger active label. Keep the title and tools stable. | Current, Former and Banned share one member search and list. |
| Choose exactly one value | A labelled selector showing the current value and a disclosure arrow. Use radio rows when people must compare the consequences before choosing. | Notify me about → Mentions and replies. Export as → Animated GIF. |
| Change an independent preference immediately | One labelled switch. Its label describes the enabled state. Explain scope once for the section. | Show when I’m typing. |
| Stage a yes or no choice in a form | A labelled checkbox. Put dependent fields immediately below it and show them only when relevant. | Ask a join question reveals the question field when approval is required. |
| Select several items | Keep items in their list. Mark each selected row and show a count on the action. Preserve selection while filtering. | Add selected (3). Removable chips are useful for the selected people. |
| Navigate to another screen | A plain row with a recognizable leading icon, title and trailing chevron. Use a short value or consequence if it helps the decision. | Members → opens the roster. |
| Perform an action | A verb and object. One emphasized next step per decision. Separate destructive actions and name the affected person or group at confirmation. | Review changes, Remove Maya from group. |

A choice that changes the page is navigation. A choice that changes the
saved value is a field. If three buttons all set the same field, replace
them with one selector. Keep independent settings separate. Avoid a row of
equally weighted text buttons, even when only one is blue.

## Layout and visual language

- Use the existing theme palette, system type and outline icons. Start with
  18 px semibold for a dialog title, 14–15 px for controls, and 12–13 px for
  supporting text. Keep essential instructions at normal contrast.
- Align names and values to consistent edges. Allow 4–6 px between related
  lines, 8–12 px within a group and 16–20 px between sections. A heading,
  whitespace or a thin rule can separate groups. Reserve filled surfaces
  for inputs, selected content and previews. Keep lists visually continuous.
- Give a leading icon one job. Use an avatar for a person, a thumbnail for
  media and a familiar symbol for a tool. Keep visible text for unfamiliar,
  consequential or ambiguous actions. Give icon-only commands a tooltip.
- Show state through text, position or a mark as well as color. Keep
  unavailable controls out of the way. Explain missing access when someone
  would reasonably expect to act. Never default an unknown privacy setting
  to a broader audience.
- Fit short dialogs to content. Let the list, preview or form scroll when
  space runs out. Keep the exit and committing action reachable. A short
  window must still show the relevant choice and how to finish it.
- Keep keyboard order predictable. Use the app's focusable buttons. Check
  Tab, activation, Escape, dismissal and return to the originating view.
  Retain unsaved values when changing a dependent field unless the choice
  explicitly discards them. Confirm destructive changes before sending.

## Worked examples

**Members and group access.** Put adding and sharing beside the title.
Use tabs to change the roster, then search and scan faces, names and roles.
Open a person's actions from their row. Separate role changes from removal.
In group settings, group profile and membership destinations apart from
ownership. Show visibility and admission as two distinct decisions. Keep a
plain-language audience preview next to the review action.

**Activity.** In chat details, group typing and receipt visibility under
privacy. Show the actual message beside an explicit one-time receipt action.
A display preference must never send a receipt. For an activity feed, use
tabs for feeds such as Mentions and Replies, a single period selector and a
list of messages. Keep time, sender and conversation readable. Open the
thread from the item and put less common actions in its menu.

**Notifications.** Put scope first. Use one delivery selector, a separate
schedule and a preview selector. Show the consequence of a private preview
with a synthetic example. Label exceptions by who can still notify you.
Keep Apply and Cancel together. Retain all edits on a validation error.

**Photo editing.** Center the image. Put Crop, Draw and Redact in one
compact illustrated toolbar. Selecting Crop reveals handles on the image
and one aspect ratio selector. Draw reveals stroke width and color swatches.
Redact previews the covered pixels. Keep undo near the canvas, with Cancel
and Done at its edge. A person cropping a photo should see no brush settings.

**Video export.** Keep the trim preview visible. Show a single format
selector with the current output. Animated GIF reveals animation settings,
MP4 reveals video settings and Still image shows the chosen frame. Name
the final action after the output, for example Save GIF.

### Examples from the local client

| Find a destination | Change a setting |
| --- | --- |
| ![Group settings grouped by identity, membership and ownership](screenshots/group-settings.png) | ![Access settings with the audience shown before review](screenshots/admission-policy.png) |

| Scan the calendar | Act on one event |
| --- | --- |
| ![Month agenda with response and chat filters collapsed](screenshots/calendar-month.png) | ![Week agenda with one event expanded for replies and reminders](screenshots/calendar-week.png) |

| A short window with the delivery list open | Incoming receipt and outgoing action kept separate |
| --- | --- |
| ![Notification selector with Apply still visible](screenshots/notification-selector.png) | ![DM privacy switches and a one-time receipt action beside the message](screenshots/dm-receipt.png) |

## Implement with the shared controls

Use [choices.rs](../src/ui/choices.rs) for tabs, selectors, staged checks
and immediate switches. Keep the selected value in the feature model.
Store the expanded field separately in the current form. Only one field
opens at a time. Escape collapses the list first, and keyboard focus returns
to its trigger. Selecting an option updates the draft without submitting it.

Use the [settings rows](../src/ui/manage/settings.rs) for navigation and
the [notification form](../src/ui/alerts.rs) for a scrollable form with a
fixed action area. These examples use the same tab stops as the rest of
the client. To inspect a crowded case, run
`cargo run --locked -- --local --preview --narrow --alerts --show-choices`.

## Review with fixtures

1. In a screenshot, identify the subject, current state and next action
   without reading every label. If the first thing you see is a grid of
   boxes, regroup by intent before adjusting spacing or color.
2. Try one ordinary task, one change of mind and one unavailable or empty
   state. Verify the actual message or setting affected. Check permission
   gates, destructive confirmation and cancellation.
3. Inspect narrow, standard and wide layouts in both themes. Include long
   labels and the most crowded state. Check scroll boundaries, keyboard
   focus, selected marks and wrapped text. Use synthetic content only.
4. Include representative screenshots in the PR. Explain any tradeoff or
   interaction that a still image cannot communicate.
