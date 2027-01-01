//! File → model: macro steps.

use std::time::Duration;

use super::FileStep;
use crate::game::value::{Act, Amount, HoldAt, StepAct};
use crate::input::{Control, DeviceId, InputRef};
use crate::keys::{KeyCombo, MouseButton};
use crate::limits;
use crate::macros::{Flat, Macro, Target, Wait};
use crate::output::{VJoyButton, VJoyId};

/// A macro's steps (`steps = [ … ]`): each read, then the downs and ups nested into groups (DESIGN.md "The stack
/// editor", point 9: a list that doesn't nest is refused).
/// Every problem found, each its own line.
pub(super) fn macro_steps(list: &[FileStep]) -> Result<Macro, Vec<String>> {
    if list.is_empty() {
        return Err(vec!["no steps".into()]);
    }
    let mut flat = Vec::new();
    let mut problems = Vec::new();
    for (j, s) in list.iter().enumerate() {
        match convert_step(s) {
            Ok(f) => flat.push(f),
            Err(p) => problems.push(format!("step {}: {p}", j + 1)),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Macro::from_flat(flat).map_err(|e| vec![e.to_string()])
}

/// One macro step: a tap, down, up or a wait.
pub(super) fn convert_step(step: &FileStep) -> Result<Flat, String> {
    let inner = [&step.down, &step.up].into_iter().flatten();
    if step.set_axis.is_some() || inner.into_iter().any(|s| s.set_axis.is_some()) {
        return Err(
            "`set_axis` is a button's action or the only step of a cycle's row, never a macro's"
                .into(),
        );
    }
    let is_target = is_target(step);
    let kinds = [
        is_target,
        step.wait_ms.is_some(),
        step.wait.is_some(),
        step.down.is_some(),
        step.up.is_some(),
    ];
    if kinds.iter().filter(|&&k| k).count() != 1 {
        return Err(
            "a step is one of: a target to tap (key, mouse, vjoy + button, device + button, game + command or name), \
             `down`, `up`, `wait_ms` or `wait` (linked to the game)"
                .into(),
        );
    }
    if let Some(wait) = &step.wait {
        if step.hold_ms.is_some() || step.recorded.is_some() {
            return Err("a wait linked to the game has no `hold_ms` or `recorded`".into());
        }
        let (length, until) = wait.convert(&limits::MACRO_WAIT_MS)?;
        return Ok(Flat::Wait(Wait::until(length, until)));
    }
    if let Some(time) = step.wait_ms {
        if step.hold_ms.is_some() {
            return Err("a wait has no `hold_ms`".into());
        }
        return Ok(Flat::Wait(Wait {
            length: time.own("wait_ms", &limits::MACRO_WAIT_MS)?,
            recorded: step.recorded.unwrap_or(false),
            until: None,
        }));
    }
    if step.recorded.is_some() {
        return Err("only a wait is `recorded`".into());
    }
    if let Some(inner) = step.down.as_deref().or(step.up.as_deref()) {
        if step.hold_ms.is_some() || inner.hold_ms.is_some() {
            return Err(
                "`down` and `up` have no `hold_ms`: the next `up` (or the end) lets go".into(),
            );
        }
        let target = step_target(inner)?;
        return Ok(if step.down.is_some() {
            Flat::Down(target)
        } else {
            Flat::Up(target)
        });
    }
    let hold = match step.hold_ms {
        None => None,
        Some(ms) => Some(Duration::from_millis(limits::check(
            "hold_ms",
            ms,
            &limits::TAP_HOLD_MS,
        )?)),
    };
    Ok(Flat::Tap {
        target: step_target(step)?,
        hold,
    })
}

fn is_target(step: &FileStep) -> bool {
    step.key.is_some()
        || step.mouse.is_some()
        || step.vjoy.is_some()
        || step.device.is_some()
        || step.button.is_some()
        || step.game.is_some()
        || step.command.is_some()
        || step.name.is_some()
        || has_number(step)
}

/// The axis a cycle's row sets, as its only step; None: a row of a macro's steps.
pub(super) fn row_axis(steps: &[FileStep]) -> Option<Result<&super::FileSetAxis, String>> {
    let set = steps.iter().find_map(|s| s.set_axis.as_ref())?;
    let alone = |s: &FileStep| {
        !is_target(s)
            && s.hold_ms.is_none()
            && s.wait_ms.is_none()
            && s.wait.is_none()
            && s.recorded.is_none()
            && s.down.is_none()
            && s.up.is_none()
    };
    Some(match steps {
        [one] if alone(one) => Ok(set),
        _ => Err("a row that sets an axis (`set_axis`) does nothing else".into()),
    })
}

fn has_number(step: &FileStep) -> bool {
    step.set.is_some() || step.hold.is_some() || step.step.is_some() || step.wrap.is_some()
}

/// What a step does with its command: sent, "Set to" or "Step".
fn step_act(step: &FileStep) -> Result<StepAct, String> {
    match value_act(step.set, (step.hold, None), step.step, step.wrap)? {
        None => Ok(StepAct::Send),
        Some(Act::Hold(_)) => {
            Err("`hold` is a button's own action only: a step is `set` or `step`".into())
        }
        Some(act) => Ok(act.into()),
    }
}

/// A value's `set`, `hold` (with `then`, where it lets go) or `step` (with `wrap`), the same words in an action, a step and
/// a row. None: none of them.
pub(super) fn value_act(
    set: Option<f64>,
    (hold, then): (Option<f64>, Option<f64>),
    step: Option<f64>,
    wrap: Option<bool>,
) -> Result<Option<Act>, String> {
    let number =
        |v: f64| Amount::new(v).ok_or_else(|| format!("{v} isn't a number a game command takes"));
    if wrap.is_some() && step.is_none() {
        return Err("`wrap` goes with a `step`".into());
    }
    if then.is_some() && hold.is_none() {
        return Err("`then` goes with a `hold`".into());
    }
    Ok(Some(match (set, hold, step) {
        (None, None, None) => return Ok(None),
        (Some(v), None, None) => Act::Set {
            to: number(v)?,
            on_release: false,
        },
        (None, Some(v), None) => Act::Hold(HoldAt {
            at: number(v)?,
            then: then.map(number).transpose()?,
        }),
        (None, None, Some(v)) => {
            let by = number(v)?;
            if by.is_zero() {
                return Err("a `step` of 0 does nothing".into());
            }
            Act::Step {
                by,
                wrap: wrap.unwrap_or(false),
            }
        }
        _ => return Err("a game command does one of `set`, `hold` or `step`".into()),
    }))
}

/// What a step presses: `key`, `mouse`, `vjoy` + `button` or `device` + `button`.
pub(super) fn step_target(step: &FileStep) -> Result<Target, String> {
    if step.wait_ms.is_some()
        || step.wait.is_some()
        || step.down.is_some()
        || step.up.is_some()
        || step.recorded.is_some()
    {
        return Err(
            "inside `down` / `up`: only what to press (a key, a mouse button, a button)".into(),
        );
    }
    if step.game.is_some() || step.command.is_some() || step.name.is_some() || has_number(step) {
        let act = step_act(step)?;
        let others = step.key.is_some()
            || step.mouse.is_some()
            || step.vjoy.is_some()
            || step.device.is_some()
            || step.button.is_some();
        return match (&step.game, &step.command, &step.name) {
            (Some(game), Some(command), None) if !others => {
                crate::game::command::GameCommand::new(game, command).map(|c| Target::Game(c, act))
            }
            (Some(game), None, Some(name)) if !others => {
                crate::game::command::GameCommand::typed(game, name).map(|c| Target::Game(c, act))
            }
            _ => Err("a command to a game: `game` with `command` (or `name`), nothing else".into()),
        };
    }
    match (&step.key, &step.mouse, step.vjoy, step.device, step.button) {
        (Some(keys), None, None, None, None) => Ok(Target::Key(KeyCombo::parse(keys)?)),
        (None, Some(name), None, None, None) => MouseButton::parse(name)
            .map(Target::Mouse)
            .ok_or_else(|| format!("\"{name}\" isn't a mouse button")),
        (None, None, Some(vjoy), None, Some(button)) => {
            if !VJoyId(vjoy).is_valid() || !(1..=crate::output::VJOY_MAX_BUTTONS).contains(&button) {
                return Err(format!("vJoy {vjoy} button {button} doesn't exist"));
            }
            Ok(Target::VJoy(VJoyButton {
                device: VJoyId(vjoy),
                button,
            }))
        }
        (None, None, None, Some(device), Some(button)) if button > 0 => Ok(Target::Device(InputRef {
            device: DeviceId(device),
            control: Control::Button(button),
        })),
        _ => Err(
            "one of: `key`, `mouse`, `vjoy` with `button`, or `device` with `button` (numbered from 1)".into(),
        ),
    }
}
