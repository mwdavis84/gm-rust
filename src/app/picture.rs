use super::*;
use crate::photo::{Edit, Mark, Output, Tool};
use std::time::Instant;

#[derive(Clone, Copy)]
pub enum Target {
    Draft(usize, usize),
    Account,
    Group,
    Creation,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Aspect,
    Resize,
}
pub struct Editor {
    pub menu: Option<Menu>,
    pub window: Id,
    pub target: Target,
    pub source: Bytes,
    pub source_key: String,
    pub edits: Vec<Edit>,
    pub output: Option<Output>,
    pub original: bool,
    pub keep: bool,
    pub error: String,
    pub tool: Tool,
    pub mark: Option<Mark>,
    pub label: String,
    pub sticker: crate::photo::Sticker,
    pub aspect: Option<f32>,
    pub size: u8,
    pub color: u32,
    pub angle: i8,
    pub busy: bool,
    pointer: Option<(f32, f32)>,
    request: Instant,
}
#[derive(Clone)]
pub enum Op {
    Open(Id, Target),
    Cancel,
    Apply,
    Undo,
    Compare,
    Keep,
    Tool(Tool),
    Menu(Menu),
    Aspect(Option<f32>),
    Size(u8),
    Color(u32),
    Label(String),
    Stamp(crate::photo::Sticker),
    Angle(i8),
    Move(f32, f32),
    Begin,
    End,
    Exit,
    Change(Edit),
    Rendered(u64, Instant, Result<Output, String>),
}
pub fn msg(op: Op) -> Msg {
    Msg::Picture(Box::new(op))
}
impl Target {
    fn slot(self, app: &mut App) -> Option<&mut Media> {
        match self {
            Self::Draft(i, j) => app
                .chats
                .get_mut(i)
                .filter(|c| !c.archived)?
                .attachments
                .get_mut(j),
            Self::Account => app.desktop.account.photo.as_mut(),
            Self::Group => app.desktop.manage.photo.as_mut(),
            Self::Creation => match &mut app.desktop.panel {
                Some((_, desktop::Panel::CreateGroup(form), _)) => form.photo.as_mut(),
                _ => None,
            },
        }
    }
}
impl Editor {
    fn render(&mut self, epoch: u64) -> Task<Msg> {
        self.busy = true;
        self.error.clear();
        self.original = false;
        self.mark = None;
        self.pointer = None;
        let t = Instant::now();
        self.request = t;
        let edits = self.edits.clone();
        let source = self.source.clone();
        let keep = self.keep;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || crate::photo::render(&source, &edits, keep))
                    .await
                    .unwrap_or_else(|_| Err("Could not edit this photo.".into()))
            },
            move |result| msg(Op::Rendered(epoch, t, result)),
        )
    }
    fn mark(&self, point: (f32, f32)) -> Mark {
        Mark {
            tool: self.tool,
            points: vec![point],
            label: self.label.clone(),
            sticker: self.sticker,
            color: self.color,
            size: self.size,
            aspect: self.aspect,
        }
    }
}
impl App {
    pub(super) fn picture_action(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        if let Open(window, target) = op {
            if self.desktop.picture.is_some() {
                return Task::none();
            }
            let Some(Media::Encoded(key, source)) = target.slot(self) else {
                return Task::none();
            };
            let mut editor = Editor {
                menu: None,
                window,
                target,
                source: source.clone(),
                source_key: key.clone(),
                edits: vec![],
                output: None,
                original: false,
                keep: true,
                error: String::new(),
                tool: crate::photo::Tool::Crop,
                mark: None,
                label: String::new(),
                sticker: crate::photo::Sticker::Crab,
                aspect: None,
                size: 5,
                color: 0xff653c,
                angle: 0,
                busy: false,
                pointer: None,
                request: Instant::now(),
            };
            let task = editor.render(self.epoch);
            self.desktop.picture = Some(editor);
            return task;
        }
        let Some(editor) = &mut self.desktop.picture else {
            return Task::none();
        };
        if matches!(
            op,
            Tool(_) | Change(_) | Aspect(_) | Keep | Undo | Compare | Begin
        ) {
            editor.menu = None;
        }
        match op {
            Cancel => self.desktop.picture = None,
            Rendered(epoch, t, result) if epoch == self.epoch && editor.request == t => {
                editor.busy = false;
                match result {
                    Ok(out) => editor.output = Some(out),
                    Err(e) => editor.error = e,
                }
            }
            _ if editor.busy => {}
            Apply if editor.error.is_empty() && !editor.original && editor.output.is_some() => {
                let editor = self.desktop.picture.take().unwrap();
                if let Some(slot) = editor.target.slot(self)
                    && matches!(slot,Media::Encoded(_,b) if *b==editor.source)
                {
                    *slot = editor.output.unwrap().media;
                } else {
                    self.status = "The draft changed. Photo edits were discarded.".into();
                }
            }
            Compare => {
                editor.original = !editor.original;
                editor.mark = None;
            }
            _ if editor.original => {}
            Menu(menu) => editor.menu = (editor.menu != Some(menu)).then_some(menu),
            Tool(t) => {
                editor.tool = t;
                editor.mark = None;
            }
            Label(s) => editor.label = s.chars().take(80).collect(),
            Stamp(s) => editor.sticker = s,
            Size(n) => editor.size = n,
            Angle(a) => editor.angle = a,
            Aspect(r) => editor.aspect = r,
            Color(c) => editor.color = c,
            Move(x, y) => {
                let p = (x.clamp(0., 1.), y.clamp(0., 1.));
                editor.pointer = Some(p);
                if let Some(m) = &mut editor.mark {
                    if !matches!(
                        m.tool,
                        crate::photo::Tool::Pen | crate::photo::Tool::Highlight
                    ) {
                        m.points.truncate(1);
                    }
                    if m.points.len() < 4096 {
                        m.points.push(p);
                    }
                }
            }
            Begin => {
                if let Some(p) = editor.pointer {
                    if editor.tool == crate::photo::Tool::Text && editor.label.trim().is_empty() {
                        return Task::none();
                    }
                    editor.mark = Some(editor.mark(p));
                }
            }
            Exit | End => {
                if matches!(op, Exit) {
                    // MouseArea reports only interior positions. Include the edge
                    // when a redaction drag continues beyond the image.
                    if let Some(m) = &mut editor.mark
                        && m.tool == crate::photo::Tool::Redact
                        && m.points.len() > 1
                    {
                        let (x, y) = m.points.last_mut().unwrap();
                        if x.min(1. - *x) < y.min(1. - *y) {
                            *x = x.round()
                        } else {
                            *y = y.round()
                        }
                    }
                    editor.pointer = None;
                }
                if let Some(mark) = editor.mark.take() {
                    if !matches!(
                        mark.tool,
                        crate::photo::Tool::Text | crate::photo::Tool::Sticker
                    ) && mark.points.first() == mark.points.last()
                    {
                        return Task::none();
                    }
                    editor.edits.push(Edit::Mark(mark));
                    return editor.render(self.epoch);
                }
            }
            Change(change) => {
                editor.edits.push(change);
                editor.angle = 0;
                return editor.render(self.epoch);
            }
            Keep if editor.edits.is_empty() => {
                editor.keep = !editor.keep;
                return editor.render(self.epoch);
            }
            Undo => {
                editor.edits.pop();
                return editor.render(self.epoch);
            }
            _ => {}
        }
        Task::none()
    }
    pub(super) fn preview_editor(&mut self) -> Task<Msg> {
        use resvg::{tiny_skia, usvg};
        let tree = usvg::Tree::from_data(
            include_bytes!("../../crates/local/assets/ridge.svg"),
            &Default::default(),
        )
        .unwrap();
        let mut layer = tiny_skia::Pixmap::new(640, 400).unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(
                640. / tree.size().width(),
                400. / tree.size().height(),
            ),
            &mut layer.as_mut(),
        );
        let j = self.chats[0].attachments.len();
        self.chats[0]
            .attachments
            .push(compose::encoded(layer.encode_png().unwrap()).unwrap());
        let first = self.picture_action(Op::Open(self.main, Target::Draft(0, j)));
        if !std::env::args().any(|a| a == "--annotated") {
            return first;
        }
        let e = self.desktop.picture.as_mut().unwrap();
        e.tool = Tool::Arrow;
        let mut arrow = e.mark((0.22, 0.22));
        arrow.points.push((0.42, 0.43));
        e.edits.push(Edit::Mark(arrow));
        e.tool = Tool::Sticker;
        let sticker = e.mark((0.82, 0.75));
        e.edits.push(Edit::Mark(sticker));
        e.tool = Tool::Arrow;
        e.render(self.epoch)
    }
}
