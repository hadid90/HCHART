//! Replays a script of mouse and keyboard input inside the app, for UI tests.
//! Run with `cargo run --features uitest` and HCHART_SCRIPT set to a file. One command per line:
//! wait MS | move X Y | down | up | click X Y | tap X Y | press X Y | dbl X Y | rclick X Y | drag X1 Y1 X2 Y2 | wheel DY
//! hold shift|ctrl|none | key NAME [alt|ctrl|shift...] | text WORDS | shot FILE | quit
use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2};
use std::collections::VecDeque;

enum Act {
    Wait(f64),
    Move(Pos2),
    Button(PointerButton, bool),
    Tap(Pos2),
    /// A finger that comes down, or leaves.
    Finger(Pos2, bool),
    Wheel(f32),
    Key(Key, Modifiers),
    Text(String),
    Shot(String),
    Hold(Modifiers),
    Quit,
}

#[derive(Default)]
pub struct Script {
    acts: VecDeque<Act>,
    at: Pos2,
    until: f64,
    on: bool,
    held: Modifiers,
}

impl Script {
    pub fn from_env() -> Self {
        let Some(path) = std::env::var_os("HCHART_SCRIPT") else { return Self::default() };
        let text = std::fs::read_to_string(path).expect("script file");
        let mut s = Self { on: true, ..Default::default() };
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
            let n: Vec<f32> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
            let q = &mut s.acts;
            let left = PointerButton::Primary;
            match cmd {
                "wait" => q.push_back(Act::Wait(n[0] as f64 / 1000.0)),
                "move" => q.push_back(Act::Move(pos2(n[0], n[1]))),
                "down" | "up" => q.push_back(Act::Button(left, cmd == "down")),
                "click" | "dbl" | "rclick" => {
                    let b = if cmd == "rclick" { PointerButton::Secondary } else { left };
                    q.push_back(Act::Move(pos2(n[0], n[1])));
                    q.push_back(Act::Wait(0.05));
                    for _ in 0..if cmd == "dbl" { 2 } else { 1 } {
                        q.push_back(Act::Button(b, true));
                        q.push_back(Act::Button(b, false));
                    }
                    q.push_back(Act::Wait(0.15));
                }
                "tap" => {
                    q.push_back(Act::Tap(pos2(n[0], n[1])));
                    q.push_back(Act::Wait(0.15));
                }
                "press" => {
                    let p = pos2(n[0], n[1]);
                    q.push_back(Act::Finger(p, true));
                    q.push_back(Act::Wait(0.7));
                    q.push_back(Act::Finger(p, false));
                    q.push_back(Act::Wait(0.15));
                }
                "drag" => {
                    let (a, b) = (pos2(n[0], n[1]), pos2(n[2], n[3]));
                    q.push_back(Act::Move(a));
                    q.push_back(Act::Wait(0.05));
                    q.push_back(Act::Button(left, true));
                    for k in 1..=8 {
                        q.push_back(Act::Move(a.lerp(b, k as f32 / 8.0)));
                    }
                    q.push_back(Act::Button(left, false));
                    q.push_back(Act::Wait(0.1));
                }
                "wheel" => q.push_back(Act::Wheel(n[0])),
                "key" => {
                    let mut w = rest.split(' ');
                    let k = Key::from_name(w.next().unwrap()).expect("key name");
                    let m = w.fold(Modifiers::NONE, |m, x| {
                        m | match x {
                            "alt" => Modifiers::ALT,
                            "ctrl" => Modifiers::CTRL | Modifiers::COMMAND,
                            _ => Modifiers::SHIFT,
                        }
                    });
                    q.push_back(Act::Key(k, m));
                }
                "hold" => q.push_back(Act::Hold(match rest {
                    "shift" => Modifiers::SHIFT,
                    "ctrl" => Modifiers::CTRL | Modifiers::COMMAND,
                    _ => Modifiers::NONE,
                })),
                "text" => q.push_back(Act::Text(rest.into())),
                "shot" => q.push_back(Act::Shot(rest.into())),
                "quit" => q.push_back(Act::Quit),
                _ => panic!("unknown script command: {line}"),
            }
        }
        s
    }

    pub fn step(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if !self.on {
            return;
        }
        // The real mouse must not disturb the script.
        raw.events.retain(|e| matches!(e, Event::Screenshot { .. }));
        raw.focused = true;
        raw.modifiers = self.held;
        ctx.request_repaint();
        let now = raw.time.unwrap_or(0.0);
        if now < self.until {
            return;
        }
        let Some(a) = self.acts.pop_front() else { return };
        let modifiers = self.held;
        match a {
            Act::Wait(s) => self.until = now + s,
            Act::Move(p) => {
                self.at = p;
                raw.events.push(Event::PointerMoved(p));
            }
            Act::Button(button, pressed) => raw.events.push(Event::PointerButton { pos: self.at, button, pressed, modifiers }),
            // A finger that comes and goes within one frame.
            Act::Tap(pos) => {
                let button = PointerButton::Primary;
                raw.events.push(Event::PointerMoved(pos));
                for pressed in [true, false] {
                    raw.events.push(Event::PointerButton { pos, button, pressed, modifiers });
                }
                raw.events.push(Event::PointerGone);
            }
            Act::Finger(pos, pressed) => {
                let phase = if pressed { egui::TouchPhase::Start } else { egui::TouchPhase::End };
                raw.events.push(Event::Touch { device_id: egui::TouchDeviceId(1), id: egui::TouchId(1), phase, pos, force: None });
                raw.events.push(Event::PointerMoved(pos));
                raw.events.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers });
                if !pressed {
                    raw.events.push(Event::PointerGone);
                }
            }
            Act::Wheel(y) => raw.events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, y), modifiers }),
            Act::Key(key, modifiers) => {
                raw.modifiers = modifiers;
                for pressed in [true, false] {
                    raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
                }
            }
            Act::Text(t) => raw.events.push(Event::Text(t)),
            Act::Shot(f) => {
                let path = std::path::PathBuf::from(f);
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(path)));
                self.until = now + 0.3;
            }
            Act::Hold(m) => self.held = m,
            Act::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }
}
