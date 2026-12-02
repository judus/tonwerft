//! Attach a MIDI assignment action to an authored instrument control.

use eframe::egui::{Id, Response, Ui, UiBuilder, UiStackInfo};

use crate::{application::midi::ControlTarget, instrument::controls::Parameter};

use super::components::button;

const INSTRUMENT: &str = "tonwerft.midi.instrument";
const MODULE: &str = "tonwerft.midi.module";

#[derive(Clone)]
struct ModuleControl {
    device: usize,
    name: String,
}

pub(super) fn instrument(ui: &mut Ui, device: Option<usize>, show: impl FnOnce(&mut Ui)) {
    if let Some(device) = device.filter(|_| cfg!(target_os = "linux")) {
        ui.scope_builder(
            UiBuilder::new()
                .ui_stack_info(UiStackInfo::default().with_tag_value(INSTRUMENT, device)),
            show,
        );
    } else {
        show(ui);
    }
}

pub(super) fn module_scope(ui: &Ui, index: usize, name: &str) -> UiBuilder {
    let scope = UiBuilder::new().id_salt(("module-panel", index));
    let device = ui
        .stack()
        .iter()
        .find_map(|layer| layer.tags().get_downcast::<usize>(INSTRUMENT));
    if let Some(&device) = device {
        scope.ui_stack_info(UiStackInfo::default().with_tag_value(
            MODULE,
            ModuleControl {
                device,
                name: name.to_owned(),
            },
        ))
    } else {
        scope
    }
}

pub(super) fn attach(ui: &Ui, response: &Response, parameter: Parameter) {
    let Some(module) = ui
        .stack()
        .iter()
        .find_map(|layer| layer.tags().get_downcast::<ModuleControl>(MODULE))
    else {
        return;
    };
    if response.secondary_clicked() {
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx()
            .data_mut(|data| data.insert_temp(claimed_id(), pass));
    }
    response.context_menu(|menu| {
        if menu.add(button("MIDI Learn…")).clicked() {
            let target = ControlTarget {
                device: module.device,
                module: module.name.clone(),
                parameter,
            };
            menu.ctx()
                .data_mut(|data| data.insert_temp(request_id(), Some(target)));
            menu.close();
        }
    });
}

pub(super) fn claimed(ui: &Ui) -> bool {
    ui.ctx().data(|data| data.get_temp::<u64>(claimed_id())) == Some(ui.ctx().cumulative_pass_nr())
}

#[cfg(target_os = "linux")]
pub(super) fn take_request(context: &eframe::egui::Context) -> Option<ControlTarget> {
    context.data_mut(|data| {
        data.remove_temp::<Option<ControlTarget>>(request_id())
            .flatten()
    })
}

fn claimed_id() -> Id {
    Id::unique("tonwerft.midi.claimed")
}

fn request_id() -> Id {
    Id::unique("tonwerft.midi.request")
}
