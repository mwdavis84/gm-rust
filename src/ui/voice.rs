use super::attachments::PLAY;
use super::*;
use iced::widget::column;

fn wave(peaks: &[u8], progress: Option<f32>, p: Colors) -> View<'static> {
    let mut wave = row![].spacing(3).height(30).align_y(Center);
    for (i, peak) in peaks.iter().enumerate() {
        let played = progress.is_none_or(|n| (i as f32) < n * peaks.len() as f32);
        wave = wave.push(
            container(space())
                .width(Fill)
                .height(3. + 0.26 * f32::from(*peak))
                .style(panel(
                    if played {
                        p.blue
                    } else {
                        p.muted.scale_alpha(0.56)
                    },
                    3.,
                )),
        );
    }
    wave.width(Fill).into()
}
fn clock(s: u64) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

pub(super) fn card(note: &chat_service::VoiceNote, listen: Action, p: Colors) -> View<'static> {
    let mut heading = row![
        text("Voice note").size(15).font(font(true)).color(p.ink),
        space().width(Fill)
    ]
    .align_y(Center);
    if let Some(s) = note.seconds {
        heading = heading.push(text(clock(s.into())).size(14).color(p.muted));
    }
    let mut content = column![heading].spacing(7).width(Fill);
    if !note.peaks.is_empty() {
        content = content.push(wave(&note.peaks, None, p));
    }
    let mut body = column![].spacing(8);
    if note.audio.is_some() {
        body = body.push(
            row![tool(PLAY, "Play voice note", Msg::View(listen), p), content]
                .align_y(Center)
                .spacing(6),
        );
    } else {
        body = body.push(content).push(
            text(if note.transcript_link {
                "Audio unavailable."
            } else {
                "Audio unavailable. No transcript was provided."
            })
            .size(14)
            .color(p.muted),
        );
    }
    if note.transcript_link {
        body = body.push(
            text("Check GroupMe for the transcript")
                .size(13)
                .color(p.muted),
        );
    }
    container(body)
        .width(Fill)
        .max_width(295)
        .padding(13)
        .style(panel(p.field, 12.))
        .into()
}

#[cfg(windows)]
pub(super) fn player(
    v: &crate::player::Player,
    voice: &crate::player::Voice,
    p: Colors,
) -> View<'static> {
    use crate::player::Control;
    let state = v.state.lock().unwrap().clone();
    let heading = row![
        text("Voice note").size(18).font(font(true)).color(p.ink),
        space().width(Fill),
        tool(CLOSE, "Close", Msg::View(Action::Close(v.window)), p)
    ]
    .align_y(Center);
    let mut body = column![].spacing(12);
    if let Some(reason) = state.error {
        body = body.push(text(reason).size(14).color(p.ink));
    } else if !state.opened {
        body = body.push(text("Opening voice note…").size(14).color(p.muted));
    } else {
        let pos = v.dragging.unwrap_or(state.elapsed);
        let length = state.length;
        if !voice.peaks.is_empty() {
            body = body.push(wave(
                &voice.peaks,
                Some(pos as f32 / length.max(1) as f32),
                p,
            ));
        }
        let (path, tip) = if state.playing {
            ("M8 5v14m8-14v14", "Pause")
        } else if state.ended {
            ("M3 9a9 9 0 1 1 2 9M3 3v6h6", "Replay")
        } else {
            (PLAY, "Play")
        };
        let mut bar = row![
            tool(path, tip, Msg::View(Action::Control(Control::Toggle)), p),
            text(clock(pos / 1000)).size(13).color(p.ink)
        ]
        .align_y(Center)
        .spacing(8);
        if length > 0 {
            bar = bar
                .push(
                    iced::widget::slider(0.0..=length as f64, pos.min(length) as f64, |at| {
                        Msg::View(Action::Drag(at as u64))
                    })
                    .on_release(Msg::View(Action::Release)),
                )
                .push(text(clock(length.div_ceil(1000))).size(13).color(p.muted));
        }
        body = body.push(bar).push(choices::selector(
            "Playback speed",
            voice.speed,
            [
                (50, "0.5×"),
                (75, "0.75×"),
                (100, "Normal"),
                (125, "1.25×"),
                (150, "1.5×"),
                (200, "2×"),
            ],
            voice.menu,
            Msg::View(Action::VoiceSpeed(None)),
            |n| Msg::View(Action::VoiceSpeed(Some(n))),
            p,
        ));
    }
    let dialog = container(
        column![
            heading,
            scrollable(
                container(body)
                    .width(Fill)
                    .padding(iced::Padding::ZERO.right(10))
            )
            .direction(rail_direction())
            .style(rail_style)
        ]
        .spacing(12),
    )
    .width(Fill)
    .max_width(400)
    .padding(18)
    .style(panel(p.side, 14.));
    opaque(
        container(dialog)
            .padding(12)
            .center(Fill)
            .style(panel(Color::BLACK.scale_alpha(0.55), 0.)),
    )
}
