use super::*;

pub(super) struct TransferDialog {
    pub block: Id,
    pub destination: Option<Id>,
    pub report: Option<(u64, Result<Value>)>,
}

fn endpoint(value: &Value) -> String {
    let anchor = &value["anchor"];
    let id = anchor["id"]
        .as_u64()
        .map(|id| format!("#{id}"))
        .unwrap_or_else(|| "▏".into());
    let port = anchor["port"].as_str().unwrap_or("");
    if value["tunneled"] == true {
        format!("({id} {port})")
    } else {
        format!("{id} {port}")
    }
}
fn description(value: &Value) -> String {
    if value.is_null() {
        return "—".into();
    }
    let link = value["interface"]["parent_arrow"]
        .as_u64()
        .map(|id| format!(" · {} ↔ #{id}", value["icom"].as_str().unwrap_or("ICOM")))
        .unwrap_or_default();
    let tunnel = value["tunnel_parent"]
        .as_u64()
        .map(|id| format!(" · (↔ #{id})"))
        .unwrap_or_default();
    format!(
        "{}   {} → {}{link}{tunnel}",
        value["node"].as_str().unwrap_or(""),
        endpoint(&value["from"]),
        endpoint(&value["to"])
    )
}
impl ErluApp {
    pub(super) fn transfer_dialog(&mut self, ctx: &egui::Context, s: &Engine) {
        let Some(mut dialog) = self.dialogs.transfer.take() else {
            return;
        };
        let Some(block) = s.document.block(dialog.block) else {
            return;
        };
        let Some(source) = s.document.diagram_of(block.id) else {
            return;
        };
        let mut open = true;
        let mut close = false;
        egui::Window::new(self.ui_text("Move function…"))
            .open(&mut open)
            .default_width(550.)
            .show(ctx, |ui| {
                ui.label(format!("{} · {}", block.number, block.title));
                let name = |id| format!("{} · {}", s.document.node(id), s.document.title(id));
                let chooser = egui::ComboBox::from_id_salt("transfer_destination")
                    .selected_text(
                        dialog
                            .destination
                            .filter(|d| s.document.diagrams.contains_key(d))
                            .map(name)
                            .unwrap_or_else(|| self.ui_text("Destination diagram")),
                    )
                    .show_ui(ui, |ui| {
                        for id in s.order() {
                            if id == s.document.root
                                || id == source
                                || s.document.diagrams[&id].supplement.is_some()
                            {
                                continue;
                            }
                            let choice =
                                ui.selectable_label(dialog.destination == Some(id), name(id));
                            ui_target(&format!("transfer.destination.{id}"), &choice, None);
                            if choice.clicked() {
                                dialog.destination = Some(id);
                                dialog.report = None;
                            }
                        }
                    });
                ui_target("transfer.destination", &chooser.response, None);
                if let Some(destination) = dialog.destination {
                    let refreshed = dialog
                        .report
                        .as_ref()
                        .is_some_and(|(r, _)| *r != s.revision);
                    if refreshed || dialog.report.is_none() {
                        let report = s.preview_transfer(block.id, destination);
                        dialog.report = Some((s.revision, report));
                    }
                    let (revision, report) = dialog.report.as_ref().unwrap();
                    match report {
                        Ok(r) => {
                            let changes = r["changes"].as_array().unwrap();
                            let heading = ui.strong(format!(
                                "{} · {} → {} · {}",
                                self.ui_text("Affected interfaces"),
                                r["old_number"].as_str().unwrap(),
                                r["new_number"].as_str().unwrap(),
                                changes.len()
                            ));
                            ui_target(
                                "transfer.report",
                                &heading,
                                Some(&changes.len().to_string()),
                            );
                            egui::ScrollArea::vertical()
                                .max_height(310.)
                                .show(ui, |ui| {
                                    for row in changes {
                                        let old = &row["before"];
                                        let new = &row["after"];
                                        let label = new["label"]
                                            .as_str()
                                            .or_else(|| old["label"].as_str())
                                            .unwrap_or("");
                                        ui.label(format!("#{}  {label}", row["arrow"]));
                                        ui.label(format!(
                                            "{}  →  {}",
                                            description(old),
                                            description(new)
                                        ));
                                        ui.separator();
                                    }
                                    for d in r["diagnostics"].as_array().unwrap() {
                                        ui.label(format!(
                                            "{} · {}",
                                            d["code"].as_str().unwrap_or(""),
                                            d["message"].as_str().unwrap_or("")
                                        ));
                                    }
                                });
                            let apply = ui
                                .add_enabled(!refreshed, egui::Button::new(self.ui_text("Apply")));
                            ui_target("transfer.apply", &apply, None);
                            if apply.clicked()
                                && self
                                    .execute_at(
                                        Command::BlockTransfer {
                                            block: block.id,
                                            destination,
                                        },
                                        *revision,
                                    )
                                    .is_some()
                            {
                                self.execute(Command::Navigate {
                                    diagram: destination,
                                });
                                self.select(vec![block.id]);
                                close = true;
                            }
                        }
                        Err(e) => {
                            ui.label(&e.message);
                        }
                    }
                }
                let cancel = ui.button(self.ui_text("Cancel"));
                ui_target("transfer.cancel", &cancel, None);
                close |= cancel.clicked();
            });
        if open && !close {
            self.dialogs.transfer = Some(dialog);
        }
    }
}
