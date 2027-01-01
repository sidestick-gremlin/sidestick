//! "Set an axis to…" (DESIGN.md "Set an axis"): `set_axis`, an action's or the only step of a cycle's row.

use super::*;
use crate::button::Press;
use crate::input::InputRef;
use crate::profile::ActionKind;
use crate::set_axis::SetAxis;
use crate::stepped::stepped_input;

/// A knob made an axis, "sa5", and a button's `action`.
fn on_button(action: &str) -> String {
    header(&format!(
        "[[stepped_axis]]\nid = \"sa5\"\nname = \"Knob\"\nup = {{ device = \"{DEV}\", button = 11 }}\n\
         down = {{ device = \"{DEV}\", button = 12 }}\nclicks = 100\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n[[stack.action]]\n{action}\n"
    ))
}

fn err(action: &str) -> String {
    parse_profile(&on_button(action)).unwrap_err().to_string()
}

const ROWS: &str = "rows = [\n  { steps = [{ set_axis = { stepped_axis = \"sa5\", to = 21.5 } }] },\n  \
     { steps = [{ vjoy = 1, button = 21 }] },\n  { steps = [{ set_axis = { stepped_axis = \"sa5\", to = -15 } }] },\n]\n";

#[test]
fn it_reads_and_writes_back() {
    let one = "set_axis = { stepped_axis = \"sa5\", to = 0 }\npress = \"long\"\n";
    let p = parse_profile(&on_button(&format!("{ROWS}\n[[stack.action]]\n{one}"))).unwrap();
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let (cycle, long) = (&p.stacks[0].actions[0], &p.stacks[0].actions[1]);
    let axis = Some(stepped_input(0));
    assert_eq!(long.kind, ActionKind::SetAxis(SetAxis { axis, to: 0.0 }));
    assert_eq!(long.press, Press::Long(None));
    let set: Vec<f64> = cycle.kind.axes_set().map(|s| s.to).collect();
    assert_eq!(set, [21.5, -15.0]);
    assert_eq!(p.macro_vjoy_buttons().count(), 1, "the other row's");
    let written = write_profile(&p);
    assert!(written.contains(ROWS), "{written}");
    assert!(written.contains(one), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
}

/// EDGE_CASES T21: an axis that isn't in this profile is none, never a refusal, and is written so.
#[test]
fn an_axis_gone_is_none() {
    let text = on_button(&format!(
        "{ROWS}\n[[stack.action]]\nset_axis = {{ stepped_axis = \"sa5\", to = 3 }}\n"
    ));
    let p =
        parse_profile(&text.replace("stepped_axis = \"sa5\"", "stepped_axis = \"sa9\"")).unwrap();
    let axes = |p: &Profile| -> Vec<Option<InputRef>> {
        (p.stacks[0].actions.iter())
            .flat_map(|a| a.kind.axes_set().map(|s| s.axis))
            .collect()
    };
    assert_eq!(axes(&p), [None; 3]);
    let written = write_profile(&p);
    assert!(written.contains("set_axis = { to = 3 }"), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
    // The same once deleted here.
    let mut p = parse_profile(&text).unwrap();
    assert_eq!(axes(&p), [Some(stepped_input(0)); 3]);
    p.delete_stepped(0).unwrap();
    assert_eq!(axes(&p), [None; 3]);
    assert!(p.validate().is_empty(), "{:?}", p.validate());
}

#[test]
fn it_is_checked() {
    let set = "set_axis = { stepped_axis = \"sa5\", to = 21 }";
    for to in ["101", "-100.5", "nan"] {
        let e = err(&set.replace("21", to));
        assert!(e.contains("-100 to 100"), "{to}: {e}");
    }
    for beside in [
        "to = { vjoy = 1, button = 1 }",
        "toggle = true",
        "invert = true",
        "brightness = \"up\"",
        ROWS,
    ] {
        let e = err(&format!("{set}\n{beside}"));
        assert!(e.contains("nothing else"), "{beside}: {e}");
    }
    // Never an axis a hand holds.
    let stick = format!("set_axis = {{ device = \"{DEV}\", axis = \"x\", to = 21 }}");
    assert!(parse_profile(&on_button(&stick)).is_err());
}

/// A row that sets an axis does only that; a macro never does.
#[test]
fn a_rows_only_step_and_never_a_macros() {
    let set = "{ set_axis = { stepped_axis = \"sa5\", to = 21 } }";
    let rows = |row: &str| format!("rows = [{{ steps = [{row}] }}, {{ steps = [{set}] }}]");
    assert!(parse_profile(&on_button(&rows(set))).is_ok());
    for row in [
        format!("{set}, {{ wait_ms = 200 }}"),
        format!("{{ key = \"A\" }}, {set}"),
        "{ set_axis = { stepped_axis = \"sa5\", to = 21 }, hold_ms = 50 }".into(),
    ] {
        let e = err(&rows(&row));
        assert!(e.contains("row 1") && e.contains("nothing else"), "{e}");
    }
    let e = err(&rows(&set.replace("21", "300")));
    assert!(e.contains("row 1") && e.contains("-100 to 100"), "{e}");
    for steps in [
        set.to_string(),
        format!("{{ down = {set} }}"),
        format!("{{ key = \"A\" }}, {set}"),
    ] {
        let e = err(&format!("steps = [{steps}]"));
        assert!(e.contains("never a macro's"), "{steps}: {e}");
    }
}

/// On a real button only: a zone on the same axis could set it back and forth without end.
#[test]
fn it_is_a_real_buttons() {
    let set = "set_axis = { stepped_axis = \"sa5\", to = 21 }";
    let p = on_button(set);
    let from = format!("from = {{ device = \"{DEV}\", button = 1 }}");
    let axis = p.replace(&from, "from = { stepped_axis = \"sa5\" }");
    assert!(parse_profile(&axis).is_err(), "an axis");
    let zone = p.replace(&from, "from = { zone = \"z8\" }")
        + "\n[[stack]]\nfrom = { stepped_axis = \"sa5\" }\n[[stack.action]]\n\
           zone = { id = \"z8\", name = \"Top\", in = [80, 100] }\n";
    let e = parse_profile(&zone).unwrap_err().to_string();
    assert!(e.contains("action kind doesn't match"), "{e}");
}
