//! Recording a macro (DESIGN.md "The stack editor", point 9; sketch `docs/gui/macro-editor.html`, view 2): Record, then
//! keys and device buttons pressed become steps, after the ones already there; Stop (in Record's place) or Esc ends it.
//! Only while our window is in front, Windows' key state read each
//! frame, no hook; left and right modifiers told apart, a modifier alone recorded. The window feeds what's down each
//! frame; this works the steps out.
//!
//! - A key let go with nothing pressed meanwhile is a tap, held as long as it was (rounded to 10 ms).
//! - A key with others pressed while it's down is a group, "LShift, held while:" (it reads as said).
//! - A gap plays as recorded: its wait is the real gap minus what the macro leaves anyway (a tap's release gap, none
//!   after a group's down or up), none under 10 ms; marked recorded, so "Use default timings" takes it away.
//! - Holds must nest: a key let go while one pressed after it is still down lets go of that one too, there (a sloppy
//!   Shift released a hair before its letter); that one's own release is then ignored.
//! - A key held when Record is clicked counts once let go and pressed again (as the key editor's).

use std::time::Duration;

use sidestick_core::input::InputRef;
use sidestick_core::keys::{Key, KeyCombo, NamedKey};
use sidestick_core::macros::{Step, Target, Wait};
use sidestick_core::times::TimeOf;

/// Recorded times, rounded to this.
const ROUND_MS: u64 = 10;
/// The profile file's limits, from core: a hold from 30 ms to 10 s, a gap up to 1 min.
const MIN_HOLD_MS: u64 = *sidestick_core::limits::TAP_HOLD_MS.start();
const MAX_HOLD_MS: u64 = *sidestick_core::limits::TAP_HOLD_MS.end();
const MAX_WAIT_MS: u64 = *sidestick_core::limits::MACRO_WAIT_MS.end();

/// What can't be recorded: Esc stops, the Win key is Windows' (both chosen in the key editor after).
pub fn recordable(key: &Key) -> bool {
    !matches!(
        key,
        Key::Named(NamedKey::Escape | NamedKey::LWin | NamedKey::RWin)
    )
}

/// A press still down: its target, when it went down, the steps pressed meanwhile (a group once there's one).
#[derive(Debug, Clone)]
struct Open {
    target: Target,
    at: Duration,
    steps: Vec<Step>,
    /// How many steps the list it went into had before it (its wait before it included): dropped, it's cut back there.
    before: usize,
    /// The last press or release before it, for the wait to the next one once it's dropped.
    last: Option<(Duration, Duration)>,
}

#[derive(Debug, Clone)]
pub struct MacroRecorder {
    /// The steps there before Record: the recorded ones go after them.
    base: Vec<Step>,
    top: Vec<Step>,
    open: Vec<Open>,
    /// What was down last frame.
    down: Vec<Target>,
    /// Down when Record was clicked: counts once let go and pressed again.
    held_at_start: Vec<Target>,
    /// Let go early (a key let go while it was still down, holds nesting): its own release is ignored.
    let_go: Vec<Target>,
    /// The last press or release, and what the macro leaves after it anyway (a tap's release gap).
    last: Option<(Duration, Duration)>,
}

/// What's down now, as targets: the keys (the unrecordable left out) and the device buttons.
pub fn targets_down(keys: &[Key], buttons: &[InputRef]) -> Vec<Target> {
    let keys = keys
        .iter()
        .filter(|k| recordable(k))
        .filter_map(|k| KeyCombo::from_keys([*k]).map(Target::Key));
    keys.chain(buttons.iter().map(|b| Target::Device(*b)))
        .collect()
}

impl MacroRecorder {
    pub fn new(base: Vec<Step>, down: Vec<Target>) -> Self {
        Self {
            base,
            top: Vec::new(),
            open: Vec::new(),
            down: down.clone(),
            held_at_start: down,
            let_go: Vec::new(),
            last: None,
        }
    }

    /// Each frame, with what's down now.
    pub fn update(&mut self, down: Vec<Target>, now: Duration) {
        self.held_at_start.retain(|t| down.contains(t));
        // Releases first: a key let go and the next pressed in the same frame read as one after the other.
        let ups: Vec<Target> = (self.down.iter())
            .filter(|t| !down.contains(t))
            .cloned()
            .collect();
        for t in ups {
            self.up(&t, now);
        }
        let mut downs: Vec<Target> = (down.iter())
            .filter(|t| !self.down.contains(t) && !self.held_at_start.contains(t))
            .cloned()
            .collect();
        // Pressed in one frame (a fast Shift+A, within 16 ms): modifiers first, then keys, then device buttons, so it
        // nests as meant ("LShift, held while: A"), not in key-code order. Stable: the
        // rest keep their order.
        downs.sort_by_key(press_order);
        for t in downs {
            self.press(t, now);
        }
        self.down = down;
    }

    /// The steps so far: the ones before Record, then the recorded ones, what's still down let go `now`.
    pub fn steps(&self, now: Duration) -> Vec<Step> {
        let mut done = self.clone();
        done.let_go_all(now);
        let mut steps = done.base;
        steps.extend(done.top);
        steps
    }

    /// The presses still down dropped, not let go (focus lost: Alt+Tab out of the window): the Alt of Alt+Tab is no step,
    /// nor what was pressed inside it. The rest stays.
    pub fn drop_open(&mut self) {
        if let Some(outer) = self.open.first() {
            // Its wait before it goes with it.
            self.top.truncate(outer.before);
            self.last = outer.last;
        }
        self.open.clear();
        self.let_go.clear();
    }

    /// Whether anything was recorded yet.
    pub fn is_empty(&self) -> bool {
        self.top.is_empty() && self.open.is_empty()
    }

    fn press(&mut self, target: Target, now: Duration) {
        let before = self.here().len();
        let last = self.last;
        self.wait_until(now);
        self.open.push(Open {
            target,
            at: now,
            steps: Vec::new(),
            before,
            last,
        });
        self.last = Some((now, Duration::ZERO));
    }

    fn up(&mut self, target: &Target, now: Duration) {
        if let Some(i) = self.let_go.iter().position(|t| t == target) {
            self.let_go.remove(i);
            return;
        }
        let Some(i) = self.open.iter().position(|o| o.target == *target) else {
            return;
        };
        // Pressed after it and still down: let go here too (holds nest).
        while self.open.len() > i + 1 {
            let inner = self.close(now);
            self.let_go.push(inner);
        }
        self.close(now);
    }

    fn let_go_all(&mut self, now: Duration) {
        while !self.open.is_empty() {
            self.close(now);
        }
    }

    /// The innermost press let go `now`: a tap, or its group. Its target back.
    fn close(&mut self, now: Duration) -> Target {
        let o = self.open.pop().expect("a press open");
        let step = if o.steps.is_empty() {
            let held = round(now.saturating_sub(o.at)).clamp(MIN_HOLD_MS, MAX_HOLD_MS);
            // From where the tap ends as played: a hold capped at 10 s gives what's past the cap to the next wait,
            // so the next step still comes when it did.
            let ends = (o.at + Duration::from_millis(held)).min(now);
            self.last = Some((ends, crate::default_times::of(TimeOf::MacroTap)));
            Step::Tap {
                target: o.target.clone(),
                hold: Some(Duration::from_millis(held)),
            }
        } else {
            let mut steps = o.steps;
            push_wait(&mut steps, self.last, now);
            self.last = Some((now, Duration::ZERO));
            Step::Hold {
                target: o.target.clone(),
                steps,
            }
        };
        self.here().push(step);
        o.target
    }

    /// The gap since the last press or release, as a wait where the next step goes.
    fn wait_until(&mut self, now: Duration) {
        let last = self.last;
        push_wait(self.here(), last, now);
    }

    /// Where the next step goes: in the innermost press still down, else at the top.
    fn here(&mut self) -> &mut Vec<Step> {
        match self.open.last_mut() {
            Some(o) => &mut o.steps,
            None => &mut self.top,
        }
    }
}

/// The order of presses landing in one frame: modifiers, keys, device buttons.
fn press_order(target: &Target) -> u8 {
    match target {
        Target::Key(k) if k.keys().iter().all(|k| k.is_modifier()) => 0,
        Target::Key(_) => 1,
        _ => 2,
    }
}

fn push_wait(steps: &mut Vec<Step>, last: Option<(Duration, Duration)>, now: Duration) {
    let Some((at, left)) = last else {
        return;
    };
    let gap = now.saturating_sub(at).saturating_sub(left);
    if gap >= Duration::from_millis(ROUND_MS) {
        let ms = round(gap).min(MAX_WAIT_MS);
        steps.push(Step::Wait(Wait::recorded(Duration::from_millis(ms))));
    }
}

fn round(d: Duration) -> u64 {
    let ms = u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    ms.saturating_add(ROUND_MS / 2) / ROUND_MS * ROUND_MS
}

#[cfg(test)]
mod tests {
    use sidestick_core::input::{Control, DeviceId};

    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }
    fn key(name: &str) -> Target {
        Target::Key(KeyCombo::parse(name).unwrap())
    }
    fn tap(name: &str, held: u64) -> Step {
        Step::Tap {
            target: key(name),
            hold: Some(ms(held)),
        }
    }
    fn wait(n: u64) -> Step {
        Step::Wait(Wait::recorded(ms(n)))
    }
    /// Plays a list of (time, what's down) frames.
    fn play(frames: &[(u64, &[&str])]) -> MacroRecorder {
        let mut r = MacroRecorder::new(Vec::new(), Vec::new());
        for (t, down) in frames {
            r.update(down.iter().map(|k| key(k)).collect(), ms(*t));
        }
        r
    }

    #[test]
    fn taps_keep_their_holds_and_gaps_play_as_recorded() {
        let r = play(&[
            (0, &[]),
            (100, &["G"]),
            (183, &[]),
            (610, &["L"]),
            (700, &[]),
        ]);
        // G held 83 ms → 80; from its release to L: 427 ms, minus the tap's 90 ms gap → 337 → 340.
        assert_eq!(r.steps(ms(800)), [tap("G", 80), wait(340), tap("L", 90)]);
    }

    #[test]
    fn a_short_gap_leaves_no_wait() {
        let r = play(&[(0, &["G"]), (80, &[]), (175, &["H"]), (250, &[])]);
        assert_eq!(r.steps(ms(300)), [tap("G", 80), tap("H", 80)]);
    }

    #[test]
    fn a_key_held_across_others_is_a_group() {
        let r = play(&[
            (0, &["LShift"]),
            (50, &["LShift", "A"]),
            (160, &["LShift"]),
            (300, &["LShift", "B"]),
            (400, &["LShift"]),
            (420, &[]),
        ]);
        assert_eq!(
            r.steps(ms(500)),
            [Step::Hold {
                target: key("LShift"),
                // A 50 ms after the down (nothing left after a down); B 140 ms after A's release, minus its gap → 50.
                steps: vec![wait(50), tap("A", 110), wait(50), tap("B", 100)],
            }],
            "20 ms after B's release, minus its gap: no wait"
        );
    }

    #[test]
    fn holds_nest_a_sloppy_release_lets_go_of_the_inner_key_there() {
        let r = play(&[
            (0, &["LShift"]),
            (40, &["LShift", "A"]),
            (120, &["A"]),
            (150, &[]),
            (300, &["B"]),
            (380, &[]),
        ]);
        assert_eq!(
            r.steps(ms(400)),
            [
                Step::Hold {
                    target: key("LShift"),
                    steps: vec![wait(40), tap("A", 80)],
                },
                // From LShift's release (120), not A's (150): 180 ms, nothing left after a group's up.
                wait(180),
                tap("B", 80),
            ]
        );
    }

    #[test]
    fn what_is_down_shows_as_let_go_now() {
        let r = play(&[(0, &["G"])]);
        assert_eq!(r.steps(ms(240)), [tap("G", 240)]);
        assert!(!r.is_empty());
    }

    #[test]
    fn recorded_steps_go_after_the_ones_there_and_a_key_held_at_record_waits() {
        let there = vec![Step::tap(key("X"))];
        let mut r = MacroRecorder::new(there.clone(), vec![key("LCtrl")]);
        r.update(vec![key("LCtrl")], ms(100));
        r.update(vec![], ms(200));
        assert!(r.is_empty(), "Ctrl was down at Record");
        r.update(vec![key("LCtrl")], ms(300));
        r.update(vec![], ms(350));
        assert_eq!(r.steps(ms(400)), [there[0].clone(), tap("LCtrl", 50)]);
    }

    fn hold(name: &str, steps: Vec<Step>) -> Step {
        Step::Hold {
            target: key(name),
            steps,
        }
    }

    #[test]
    fn a_fast_chord_in_one_frame_nests_the_modifier_outside() {
        // Shift+A within 16 ms: never in key-code order, "A, held while: LShift".
        let r = play(&[(0, &["A", "LShift"]), (100, &[])]);
        assert_eq!(r.steps(ms(200)), [hold("LShift", vec![tap("A", 100)])]);
        let r = play(&[(0, &["LShift", "A"]), (100, &[])]);
        assert_eq!(r.steps(ms(200)), [hold("LShift", vec![tap("A", 100)])]);
    }

    #[test]
    fn a_key_device_button_and_modifier_in_one_frame_open_modifier_key_button() {
        let stick = Target::Device(InputRef {
            device: DeviceId(uuid::Uuid::nil()),
            control: Control::Button(5),
        });
        let mut r = MacroRecorder::new(Vec::new(), Vec::new());
        r.update(vec![stick.clone(), key("A"), key("LCtrl")], ms(0));
        r.update(vec![], ms(100));
        assert_eq!(
            r.steps(ms(200)),
            [hold(
                "LCtrl",
                vec![Step::Hold {
                    target: key("A"),
                    steps: vec![Step::Tap {
                        target: stick,
                        hold: Some(ms(100)),
                    }],
                }]
            )]
        );
    }

    #[test]
    fn a_and_b_down_then_a_and_b_up_spelled_out() {
        // A, then B while A is down; A let go first: B goes with it there (holds nest), B's own release ignored.
        let r = play(&[(0, &["A"]), (50, &["A", "B"]), (120, &["B"]), (160, &[])]);
        assert_eq!(r.steps(ms(200)), [hold("A", vec![wait(50), tap("B", 70)])]);
    }

    #[test]
    fn three_keys_interleaved() {
        // LShift down, A down, LCtrl down, A up, LShift up, LCtrl up: A's release lets go of LCtrl there (pressed
        // after it), LShift's closes the group, LCtrl's own release is ignored.
        let r = play(&[
            (0, &["LShift"]),
            (30, &["LShift", "A"]),
            (60, &["LShift", "A", "LCtrl"]),
            (100, &["LShift", "LCtrl"]),
            (140, &["LCtrl"]),
            (180, &[]),
        ]);
        assert_eq!(
            r.steps(ms(300)),
            [hold(
                "LShift",
                vec![
                    wait(30),
                    hold("A", vec![wait(30), tap("LCtrl", 40)]),
                    wait(40)
                ]
            )]
        );
    }

    #[test]
    fn stop_with_a_key_down_mid_group_lets_it_go_at_stop() {
        let r = play(&[(0, &["LShift"]), (40, &["LShift", "A"])]);
        assert_eq!(
            r.steps(ms(100)),
            [hold("LShift", vec![wait(40), tap("A", 60)])]
        );
    }

    #[test]
    fn focus_lost_drops_the_presses_still_down() {
        // Alt+Tab out: Alt went down in our window, Tab's frame is never read. Nothing of Alt is recorded; what was
        // recorded before stays.
        let mut r = play(&[(0, &["G"]), (80, &[]), (300, &["LAlt"])]);
        r.drop_open();
        assert_eq!(r.steps(ms(400)), [tap("G", 80)]);
    }

    #[test]
    fn a_recording_reads_back_the_same_through_a_file() {
        use sidestick_core::config::{parse_macro_preset, write_macro_preset};
        use sidestick_core::macro_preset::MacroPreset;
        let r = play(&[
            (0, &["LShift"]),
            (40, &["LShift", "A"]),
            (120, &["LShift"]),
            (130, &[]),
            (500, &["G"]),
            (583, &[]),
        ]);
        let steps = r.steps(ms(700));
        let preset = MacroPreset {
            id: uuid::Uuid::from_u128(1),
            name: "Rec".into(),
            steps: sidestick_core::macros::Macro::new(steps.clone()),
        };
        let text = write_macro_preset(&preset);
        let back = parse_macro_preset(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
        assert_eq!(back.steps.steps(), steps, "{text}");
    }

    #[test]
    fn device_buttons_are_recorded_and_esc_and_win_are_not() {
        let stick = InputRef {
            device: DeviceId(uuid::Uuid::nil()),
            control: Control::Button(5),
        };
        let down = targets_down(
            &[
                Key::Named(NamedKey::Escape),
                Key::Named(NamedKey::LWin),
                Key::Named(NamedKey::RAlt),
            ],
            &[stick],
        );
        assert_eq!(down, [key("RAlt"), Target::Device(stick)]);
    }
}
