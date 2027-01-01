//! The two settings of "Set an axis to…" (DESIGN.md "Set an axis"; sketch `docs/gui/set-an-axis.html`): the axis and its place,
//! the same in the action's editor and in a cycle's row. Their rules: [`crate::set_axis_form`].

use eframe::egui::{self, RichText};
use sidestick_core::set_axis::{PLACES, SetAxis};

use crate::i18n::Words;
use crate::input_field::{self, Asked};
use crate::model::DeviceView;
use crate::set_axis_form::{self as form, Refused, SetAxisState};
use crate::theme::DARK;

pub fn settings(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    set: &mut SetAxis,
    st: &mut SetAxisState,
) {
    let faint = |ui: &mut egui::Ui, key: &str| {
        ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
    };
    faint(ui, "set_axis.axis");
    let axis = (set.axis).map(|a| crate::saturation_editor::by_words(w, view, a));
    let empty = w.get("input_field.empty", &[]);
    let width = ui.available_width();
    match input_field::show(ui, w, width, axis.as_deref(), &empty, st.recording) {
        Some(Asked::Record) => st.record(),
        Some(Asked::Clear) => {
            set.axis = None;
            st.refused = None;
        }
        None => {}
    }
    ui.add_space(4.0);
    let refused = st.refused.filter(|_| st.recording).map(|r| match r {
        Refused::Held => w.get("set_axis.held", &[]),
        Refused::NotAnAxis => {
            let make = w.get("stepped.add", &[]);
            w.get("saturation.not_an_axis", &[("make", &make)])
        }
    });
    let says = match st.recording {
        true => "set_axis.record",
        false => "set_axis.which",
    };
    input_field::says(ui, &w.get(says, &[]), refused);
    ui.add_space(10.0);
    faint(ui, "set_axis.to");
    ui.horizontal(|ui| {
        let mut to = set.to;
        // One typed goes in once the field is left, as a game value's.
        let field = egui::DragValue::new(&mut to)
            .range(PLACES)
            .clamp_existing_to_range(false)
            .speed(0.5)
            .max_decimals(1)
            .update_while_editing(false)
            // "21", never "21.0", and never "-0".
            .custom_formatter(|x, _| (form::place(x) + 0.0).to_string())
            .custom_parser(crate::value_form::typed)
            .suffix(" %");
        if ui.add(field).changed() {
            set.to = form::place(to);
        }
        faint(ui, "set_axis.where");
    });
}
