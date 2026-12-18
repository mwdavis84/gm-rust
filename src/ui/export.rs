use super::*;
use crate::{
    app::uploads::Op,
    export::{Cut, Format, Options},
};
use iced::widget::column;

pub(super) fn controls(cut: &Cut, p: Colors) -> View<'static> {
    let o = cut.options;
    use crate::export::Field;
    let menu = |field| Msg::Review(Op::Menu(field));
    let set = |opts| Msg::Review(Op::Settings(opts));
    let mut body = column![choices::selector(
        "Export as",
        o.format,
        [
            (Format::Original, "Original"),
            (Format::Gif, "Animated GIF"),
            (Format::Mp4, "MP4 video"),
            (Format::Still, "JPEG image")
        ],
        cut.menu == Some(Field::Format),
        menu(Field::Format),
        |format| set(Options {
            format,
            edge: if format == Format::Gif {
                o.edge.min(640)
            } else {
                o.edge
            },
            ..o
        }),
        p
    )]
    .spacing(7);
    let range = format!(
        "{:.2} – {:.2} s",
        cut.start as f64 / 1000.,
        cut.end as f64 / 1000.
    );
    if o.format == Format::Original {
        return body.push(text(range).size(13).color(p.muted)).into();
    }
    let gif = o.format == Format::Gif;
    let still = o.format == Format::Still;
    body = body.push(choices::selector(
        "Longest edge",
        o.edge,
        [320, 480, 640, 1280]
            .into_iter()
            .filter(|n| !gif || *n <= 640)
            .map(|n| (n, format!("{n} px"))),
        cut.menu == Some(Field::Edge),
        menu(Field::Edge),
        |edge| set(Options { edge, ..o }),
        p,
    ));
    if gif {
        body = body.push(choices::selector(
            "Frame rate",
            o.fps,
            [5, 10, 15, 20].map(|n| (n, format!("{n} fps"))),
            cut.menu == Some(Field::Rate),
            menu(Field::Rate),
            |fps| set(Options { fps, ..o }),
            p,
        ));
    }
    if !still {
        body = body.push(choices::selector(
            "Speed",
            o.speed,
            [(50, "0.5×"), (100, "Normal"), (150, "1.5×"), (200, "2×")],
            cut.menu == Some(Field::Speed),
            menu(Field::Speed),
            |speed| set(Options { speed, ..o }),
            p,
        ));
    }
    body = body
        .push(choices::selector(
            "Rotation",
            o.turns,
            [(0, "None"), (1, "90°"), (2, "180°"), (3, "270°")],
            cut.menu == Some(Field::Rotation),
            menu(Field::Rotation),
            |turns| set(Options { turns, ..o }),
            p,
        ))
        .push(choices::check(
            "Square crop",
            o.square,
            set(Options {
                square: !o.square,
                ..o
            }),
            p,
        ));
    if o.format == Format::Mp4 {
        body = body
            .push(choices::check(
                "Mute audio",
                o.muted,
                set(Options {
                    muted: !o.muted,
                    ..o
                }),
                p,
            ))
            .push(choices::check(
                "High quality",
                o.high,
                set(Options { high: !o.high, ..o }),
                p,
            ));
    }
    let (w, h) = cut.dimensions();
    let details = if gif {
        let n = cut.frames();
        let mb = w as f64 * h as f64 * n as f64 * 0.6 / 1048576.;
        format!("{range}  ·  {w} × {h}  ·  {n} frames  ·  ~{mb:.1} MiB  ·  Silent loop")
    } else if still {
        format!(
            "Poster at {:.2} s  ·  {w} × {h}  ·  Scrub to select a frame",
            cut.poster_time() as f64 / 1000.
        )
    } else {
        format!("{range}  ·  {w} × {h}  ·  H.264")
    };
    body.push(line(p))
        .push(text(details).size(13).color(p.muted))
        .into()
}
