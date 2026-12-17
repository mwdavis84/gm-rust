//! --bench-ui drives the same Iced messages as the local UI. Each sample covers
//! one update and the time until the event loop processes the next frame.
use crate::app::Msg;
use chat_service::Conversation;
use std::time::Instant;

#[derive(Default)]
pub struct Benchmark {
    pub large: bool,
    step: usize,
    start: Option<Instant>,
    samples: [Vec<f64>; 5],
}

const STEPS: usize = 20;
const WARMUP: usize = STEPS * 2;
const END: usize = WARMUP + STEPS * 12;
const NAMES: [&str; 5] = ["select", "focus", "search", "sidebar", "timeline"];

impl Benchmark {
    pub fn configure(chats: &mut Vec<Conversation>) -> Option<Self> {
        if !cfg!(debug_assertions) || !std::env::args().any(|s| s == "--bench-ui") {
            return None;
        }
        // Exercise a large sidebar without creating any extra service traffic.
        // Only the original fixture conversations are opened by the benchmark.
        let large = std::env::args().any(|s| s == "--large");
        if large {
            let n = chats.len();
            for i in n..500 {
                let mut preview = chats[i % n].clone();
                preview.id = format!("preview-{i}");
                preview.name = format!("{} {i}", preview.name);
                chats.push(preview);
            }
        }
        Some(Self {
            large,
            ..Self::default()
        })
    }

    pub fn next(&mut self, main: iced::window::Id) -> Option<Msg> {
        let now = Instant::now();
        if let Some(start) = self.start
            && self.step > WARMUP
        {
            let phase = (self.step - 1) % STEPS / 4;
            self.samples[phase].push((now - start).as_secs_f64() * 1000.);
        }
        if self.step == END {
            let mut report = String::from("action,count,median_ms,p95_ms,max_ms\n");
            for (name, samples) in NAMES.iter().zip(self.samples.iter_mut()) {
                samples.sort_by(f64::total_cmp);
                let n = samples.len();
                report.push_str(&format!(
                    "{name},{n},{:.3},{:.3},{:.3}\n",
                    samples[n / 2],
                    samples[(95 * n).div_ceil(100) - 1],
                    samples[n - 1]
                ));
            }
            std::fs::write("target/ui-benchmark.csv", report).expect("write UI benchmark report");
            return None;
        }
        let msg = match self.step % STEPS {
            0 => Msg::Select(1),
            1 => Msg::Select(0),
            2 => Msg::Select(3),
            3 => Msg::Select(0),
            4 | 6 => Msg::Find(main),
            5 | 7 => Msg::FocusComposer,
            8 => Msg::Search("m".into()),
            9 => Msg::Search("ma".into()),
            10 => Msg::Search("may".into()),
            11 => Msg::Search(String::new()),
            12 => Msg::BenchScroll("chats", 80.),
            13 => Msg::BenchScroll("chats", 420.),
            14 => Msg::BenchScroll("chats", if self.large { 27000. } else { 3150. }),
            15 => Msg::BenchScroll("chats", 0.),
            16 => Msg::BenchScroll("thread", 110.),
            17 => Msg::BenchScroll("thread", 470.),
            18 => Msg::BenchScroll("thread", if self.large { 100000. } else { 1630. }),
            _ => Msg::BenchScroll("thread", 0.),
        };
        self.step += 1;
        self.start = Some(Instant::now());
        Some(msg)
    }
}
