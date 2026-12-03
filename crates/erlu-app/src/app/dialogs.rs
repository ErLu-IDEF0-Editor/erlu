use super::*;

fn diagnostic_message(d: &validation::Diagnostic) -> &str {
    match d.code.as_str() {
        "context_block_count" => "The context diagram should contain one block",
        "model_name" => "Provide the full model name",
        "model_abbreviation" => "Provide the model name abbreviation",
        "model_purpose" => "Provide the model purpose statement",
        "model_viewpoint" => "Provide the model viewpoint statement",
        "node_numbering" => {
            "Use A0 for the context box and consecutive child node numbers formed by appending 1–9 to the parent node"
        }
        "decomposition_block_count" => "A decomposition should contain 2–9 blocks",
        "incomplete_interface" => "Decomposition has unconnected interface circles",
        "block_name" => "Provide a meaningful function name",
        "missing_control" => "At least one control is required",
        "missing_output" => "At least one output is required",
        "identical_input_output" => "Input and output share the same label",
        "black_box" => "All connected endpoints are tunneled",
        "unrelated_block" => "No direct relation to other decomposition blocks",
        "cost_mismatch" => "Subprocess cost exceeds parent cost",
        "duplicate_arrow" => "The same labelled arrow enters a block more than once",
        _ => &d.message,
    }
}

impl ErluApp {
    fn validation_window(&mut self, ctx: &egui::Context, s: &Engine) {
        let Some((revision, mut items)) = self.dialogs.validation.take() else {
            return;
        };
        if revision != s.revision {
            items = validation::validate(&s.document);
        }
        let mut open = true;
        let mut target = None;
        egui::Window::new(self.ui_text("Validation"))
            .open(&mut open)
            .default_width(530.)
            .vscroll(true)
            .show(ctx, |ui| {
                for (severity, heading) in [("error", "Errors:"), ("warning", "Warnings:")] {
                    ui.strong(self.ui_text(heading));
                    let mut rows = items.iter().filter(|d| d.severity == severity).peekable();
                    if rows.peek().is_none() {
                        let none = ui.label(self.ui_text("None."));
                        ui_target(&format!("validation.empty.{severity}"), &none, None);
                    }
                    for d in rows {
                        let mut location = s.document.node(d.diagram);
                        if let Some(id) = d.object {
                            location.push_str(&format!(" · #{id}"));
                            let sheet = &s.document.diagrams[&d.diagram];
                            if let Some(block) = sheet.blocks.get(&id) {
                                location.push_str(&format!(" {} {}", block.number, block.title));
                            } else if let Some(arrow) = sheet.arrows.get(&id) {
                                location.push_str(&format!(" {}", arrow.label));
                            }
                        }
                        let link =
                            ui.link(format!("{} — {location}", self.tr(diagnostic_message(d))));
                        let object = d
                            .object
                            .map(|id| id.to_string())
                            .unwrap_or_else(|| "sheet".into());
                        ui_target(
                            &format!("validation.{}.{}.{object}", d.code, d.diagram),
                            &link,
                            None,
                        );
                        if link.clicked() {
                            target = Some((d.diagram, d.object));
                        }
                        ui.small(format!(
                            "{} · {}{}",
                            d.code,
                            d.source,
                            d.reference
                                .as_ref()
                                .map(|r| format!(" · {r}"))
                                .unwrap_or_default()
                        ));
                    }
                }
            });
        if let Some((diagram, object)) = target {
            self.execute(Command::Navigate { diagram });
            self.execute(Command::ViewFit {});
            self.select(object.into_iter().collect());
        } else if open {
            self.dialogs.validation = Some((s.revision, items));
        }
    }
    pub(super) fn dialogs(&mut self, ctx: &egui::Context, s: &Engine) {
        self.validation_window(ctx, s);
        self.transfer_dialog(ctx, s);
        if let Some(mut form) = self.dialogs.plugin.take() {
            let mut keep = true;
            egui::Window::new(self.ui_text(&form.spec.description))
                .collapsible(false)
                .show(ctx, |ui| {
                    schema_form(
                        ui,
                        &form.spec.input_schema,
                        &mut form.arguments,
                        &self.language,
                    );
                    ui.horizontal(|ui| {
                        let run = ui.button(self.ui_text("Run"));
                        ui_target("plugin.form.run", &run, None);
                        if run.clicked() {
                            self.invoke_registered(&form.spec.name, form.arguments.clone(), s);
                            keep = false;
                        }
                        if ui.button(self.ui_text("Cancel")).clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                self.dialogs.plugin = Some(form);
            }
        }

        if self.dialogs.startup {
            egui::Window::new(self.ui_text("Welcome"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(self.ui_text("Start a new diagram or open an existing one?"));
                    ui.horizontal(|ui| {
                        if ui.button(self.ui_text("Open…")).clicked() {
                            self.open_file();
                        }
                        let new = ui.button(self.ui_text("New"));
                        ui_target("startup.new", &new, None);
                        if new.clicked() {
                            self.perform(Pending::New);
                            self.dialogs.startup = false;
                        }
                        if ui.button(self.ui_text("Cancel")).clicked() {
                            self.dialogs.startup = false;
                            #[cfg(not(target_arch = "wasm32"))]
                            if !self.has_document {
                                self.allow_close = true;
                            }
                        }
                    });
                });
        }
        if let Some(mut meta) = self.dialogs.metadata.take() {
            let mut keep = true;
            egui::Window::new(self.ui_text(if self.dialogs.new_metadata {
                "Welcome"
            } else {
                "Properties…"
            }))
            .default_width(480.)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, name) in ["General", "ABC Units", "Page Setup", "Edit header/footer"]
                        .iter()
                        .enumerate()
                    {
                        let tab = ui.selectable_label(self.dialogs.tab == i, self.ui_text(name));
                        ui_target(&format!("metadata.tab.{i}"), &tab, None);
                        if tab.clicked() {
                            self.dialogs.tab = i;
                        }
                    }
                });
                ui.separator();
                egui::Grid::new("metadata")
                    .num_columns(2)
                    .spacing([12., 8.])
                    .show(ui, |ui| match self.dialogs.tab {
                        0 => {
                            field(ui, &self.ui_text("Title:"), &mut meta.title);
                            field(
                                ui,
                                &self.ui_text("Model abbreviation:"),
                                &mut meta.model_abbreviation,
                            );
                            field(ui, &self.ui_text("Model purpose:"), &mut meta.purpose);
                            field(ui, &self.ui_text("Model viewpoint:"), &mut meta.viewpoint);
                            field(ui, &self.ui_text("Organization:"), &mut meta.organization);
                            let old = meta.author.clone();
                            let old_initials = old
                                .split_whitespace()
                                .filter_map(|s| s.chars().next())
                                .flat_map(char::to_uppercase)
                                .collect::<String>();
                            field(ui, &self.ui_text("Author:"), &mut meta.author);
                            if meta.author != old
                                && (meta.initials.is_empty() || meta.initials == old_initials)
                            {
                                meta.initials = meta
                                    .author
                                    .split_whitespace()
                                    .filter_map(|s| s.chars().next())
                                    .flat_map(char::to_uppercase)
                                    .collect();
                            }
                            field(ui, &self.ui_text("Author's initials:"), &mut meta.initials);
                        }
                        1 => {
                            ui.label(self.ui_text("Currency:"));
                            ui.horizontal(|ui| {
                                let input = ui.text_edit_singleline(&mut meta.currency);
                                ui_target("metadata.currency.input", &input, Some(&meta.currency));
                                let menu = ui.menu_button("▾", |ui| {
                                    for (index, choice) in currency::PRESETS.iter().enumerate() {
                                        if index == 10 {
                                            ui.separator();
                                        }
                                        let option = ui.button(localization::display_text(
                                            &choice.caption(&self.language),
                                        ));
                                        let key = if choice.code.is_empty() {
                                            choice.symbol
                                        } else {
                                            choice.code
                                        };
                                        ui_target(
                                            &format!("metadata.currency.{key}"),
                                            &option,
                                            Some(&choice.caption(&self.language)),
                                        );
                                        if option.clicked() {
                                            meta.currency = choice.symbol.into();
                                            if choice.symbol == "person-hours" {
                                                meta.currency_placement = "1 ?".into();
                                            }
                                            ui.close();
                                        }
                                    }
                                });
                                ui_target("metadata.currency.open", &menu.response, None);
                            });
                            ui.end_row();
                            ui.label(self.ui_text("Symbol placement:"));
                            egui::ComboBox::from_id_salt("placement")
                                .selected_text(&meta.currency_placement)
                                .show_ui(ui, |ui| {
                                    for v in ["1?", "?1", "1 ?", "? 1"] {
                                        ui.selectable_value(
                                            &mut meta.currency_placement,
                                            v.into(),
                                            v,
                                        );
                                    }
                                });
                            ui.end_row();
                            ui.label(self.ui_text("Time Unit:"));
                            egui::ComboBox::from_id_salt("unit")
                                .selected_text(self.ui_text(&meta.time_unit))
                                .show_ui(ui, |ui| {
                                    for v in [
                                        "seconds", "minutes", "hours", "days", "weeks", "months",
                                        "years",
                                    ] {
                                        ui.selectable_value(
                                            &mut meta.time_unit,
                                            v.into(),
                                            self.ui_text(v),
                                        );
                                    }
                                });
                            ui.end_row();
                        }
                        2 => {
                            ui.label(self.ui_text("Size:"));
                            egui::ComboBox::from_id_salt("size")
                                .selected_text(&meta.page_size)
                                .show_ui(ui, |ui| {
                                    for v in ["A4", "A3", "A2", "A1"] {
                                        ui.selectable_value(&mut meta.page_size, v.into(), v);
                                    }
                                });
                            ui.end_row();
                            ui.label(self.ui_text("Type:"));
                            egui::ComboBox::from_id_salt("orientation")
                                .selected_text(self.ui_text(if meta.portrait {
                                    "Portrait"
                                } else {
                                    "Landscape"
                                }))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut meta.portrait,
                                        false,
                                        self.ui_text("Landscape"),
                                    );
                                    ui.selectable_value(
                                        &mut meta.portrait,
                                        true,
                                        self.ui_text("Portrait"),
                                    );
                                });
                            ui.end_row();
                            ui.checkbox(&mut meta.with_header, self.ui_text("With header"));
                            ui.end_row();
                            ui.checkbox(&mut meta.with_footer, self.ui_text("With footer"));
                            ui.end_row();
                        }
                        _ => {
                            for (label, value) in [
                                ("Used at:", &mut meta.used_at),
                                ("Author:", &mut meta.author),
                                ("Project:", &mut meta.project),
                                ("Notes:", &mut meta.notes),
                                ("Date:", &mut meta.date),
                                ("Rev:", &mut meta.revision),
                                ("Reader:", &mut meta.reader),
                                ("Reader date:", &mut meta.reader_date),
                                ("Context:", &mut meta.context),
                                ("Title:", &mut meta.title),
                                ("Number:", &mut meta.number),
                                ("Node override:", &mut meta.footer_node_override),
                                ("Title override:", &mut meta.footer_title_override),
                                ("Number override:", &mut meta.footer_number_override),
                            ] {
                                field(ui, &self.ui_text(label), value);
                            }
                            for (label, state) in [
                                ("Working", DiagramState::Working),
                                ("Draft", DiagramState::Draft),
                                ("Recommended", DiagramState::Recommended),
                                ("Publication", DiagramState::Publication),
                            ] {
                                let caption = self.ui_text(label);
                                ui.radio_value(&mut self.dialogs.state, state, caption);
                                ui.end_row();
                            }
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    let confirm = ui.button(self.ui_text("OK"));
                    ui_target("metadata.confirm", &confirm, None);
                    if confirm.clicked() {
                        #[cfg(not(target_arch = "wasm32"))]
                        if self.dialogs.new_metadata && self.has_document {
                            match std::env::var_os("ERLU_EXECUTABLE")
                                .map(std::path::PathBuf::from)
                                .map(Ok)
                                .unwrap_or_else(std::env::current_exe)
                                .and_then(|exe| {
                                    std::process::Command::new(exe)
                                        .arg("--new-meta")
                                        .arg(serde_json::to_string(&meta).unwrap())
                                        .spawn()
                                }) {
                                Ok(_) => keep = false,
                                Err(e) => self.status = e.to_string(),
                            }
                        }
                        if keep {
                            let command = if self.dialogs.new_metadata {
                                Command::DocumentNew {
                                    meta: Box::new(meta.clone()),
                                    discard: true,
                                }
                            } else {
                                Command::Transaction {
                                    commands: vec![
                                        Command::DocumentMetadata { patch: json!(meta) },
                                        Command::DiagramState {
                                            diagram: Some(s.view.diagram),
                                            state: self.dialogs.state,
                                        },
                                    ],
                                }
                            };
                            if self.execute(command).is_some() {
                                keep = false;
                                if self.dialogs.new_metadata {
                                    self.file_name.clear();
                                    self.has_document = true;
                                }
                            }
                        }
                    }
                    if ui.button(self.ui_text("Cancel")).clicked() {
                        keep = false;
                    }
                });
            });
            if keep {
                self.dialogs.metadata = Some(meta);
            }
        }
        if let Some(mut block) = self.dialogs.block.take() {
            let mut keep = true;
            let mut has_price = block.price.is_some();
            let mut price = block.price.unwrap_or(0.);
            egui::Window::new(self.ui_text("Edit block"))
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(self.ui_text("Title:"));
                    ui.add(egui::TextEdit::multiline(&mut block.title).desired_rows(3));
                    ui.checkbox(&mut has_price, self.ui_text("Set price"));
                    ui.add_enabled(
                        has_price,
                        egui::DragValue::new(&mut price)
                            .range(0.0..=1e9)
                            .fixed_decimals(2)
                            .suffix(format!(" {}", s.document.meta.currency)),
                    );
                    block.price = has_price.then_some(price);
                    ui.horizontal(|ui| {
                        if ui.button(self.ui_text("OK")).clicked() {
                            self.execute(Command::BlockUpdate {
                                id: block.id,
                                title: Some(block.title.clone()),
                                price: block.price,
                                clear_price: block.price.is_none(),
                            });
                            keep = false;
                        }
                        if ui.button(self.ui_text("Cancel")).clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                self.dialogs.block = Some(block);
            }
        }
        if let Some(mut arrow) = self.dialogs.arrow.take() {
            let mut keep = true;
            egui::Window::new(self.ui_text("Arrow label"))
                .collapsible(false)
                .show(ctx, |ui| {
                    if arrow.interface.is_none() {
                        field(ui, &self.ui_text("Label:"), &mut arrow.label);
                    } else {
                        ui.label(&arrow.label);
                    }
                    ui.checkbox(&mut arrow.label_hidden, self.ui_text("Hide label"));
                    let tunnel =
                        ui.checkbox(&mut arrow.from.tunneled, self.ui_text("Tunnel source"));
                    ui_target("arrow.tunnel.from", &tunnel, None);
                    ui.checkbox(&mut arrow.to.tunneled, self.ui_text("Tunnel target"));
                    ui.horizontal(|ui| {
                        let ok = ui.button(self.ui_text("OK"));
                        ui_target("arrow.apply", &ok, None);
                        if ok.clicked() {
                            self.execute(Command::ArrowUpdate {
                                id: arrow.id,
                                from: Some(arrow.from.clone()),
                                to: Some(arrow.to.clone()),
                                label: arrow.interface.is_none().then_some(arrow.label.clone()),
                                label_offset: None,
                                label_hidden: Some(arrow.label_hidden),
                                bends: None,
                            });
                            keep = false;
                        }
                        if ui.button(self.ui_text("Cancel")).clicked() {
                            keep = false;
                        }
                    });
                });
            if keep {
                self.dialogs.arrow = Some(arrow);
            }
        }
        if self.dialogs.tree {
            let mut open = true;
            egui::Window::new(self.ui_text("Node tree…"))
                .open(&mut open)
                .default_width(400.)
                .show(ctx, |ui| {
                    self.tree_ui(ui, s, s.document.root);
                });
            self.dialogs.tree = open;
        }
        if let Some(mut form) = self.dialogs.supplement.take()
            && s.document.diagrams.contains_key(&form.diagram)
        {
            let mut open = true;
            let mut apply = false;
            egui::Window::new(self.ui_text("Diagram properties…"))
                .open(&mut open)
                .default_width(360.)
                .show(ctx, |ui| {
                    ui.label(self.ui_text("Title:"));
                    let title = ui.add(
                        egui::TextEdit::singleline(&mut form.supplement.title)
                            .char_limit(MAX_SUPPLEMENT_TITLE)
                            .desired_width(f32::INFINITY),
                    );
                    ui_target("diagrams.title", &title, Some(&form.supplement.title));
                    if form.supplement.kind == SupplementKind::Feo {
                        ui.label(self.ui_text("Explanatory notes"));
                        let notes = ui.add(
                            egui::TextEdit::multiline(&mut form.supplement.notes)
                                .char_limit(MAX_FEO_NOTES)
                                .desired_width(f32::INFINITY)
                                .desired_rows(5),
                        );
                        ui_target("diagrams.notes", &notes, Some(&form.supplement.notes));
                    }
                    let button = ui.add_enabled(
                        !form.supplement.title.trim().is_empty(),
                        egui::Button::new(self.ui_text("Apply")),
                    );
                    ui_target("diagrams.apply", &button, None);
                    apply = button.clicked();
                });
            if apply {
                self.execute(Command::SupplementUpdate {
                    diagram: form.diagram,
                    title: Some(form.supplement.title),
                    notes: Some(form.supplement.notes),
                });
            } else if open {
                self.dialogs.supplement = Some(form);
            }
        }
        if let Some(diagram) = self.dialogs.delete_supplement
            && s.document.diagrams.contains_key(&diagram)
        {
            egui::Window::new(self.ui_text("Delete diagram…"))
                .collapsible(false)
                .show(ctx, |ui| {
                    ui.label(localization::display_text(&s.document.title(diagram)));
                    ui.horizontal(|ui| {
                        if ui.button(self.ui_text("Delete")).clicked() {
                            self.execute(Command::SupplementDelete { diagram });
                            self.dialogs.delete_supplement = None;
                        }
                        if ui.button(self.ui_text("Cancel")).clicked() {
                            self.dialogs.delete_supplement = None;
                        }
                    });
                });
        } else {
            self.dialogs.delete_supplement = None;
        }
        if let Some(report) = self.dialogs.report.take() {
            let mut open = true;
            let mut apply = None;
            egui::Window::new(self.ui_text("Report"))
                .open(&mut open)
                .default_size([650., 450.])
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if self.dialogs.report_confirm.is_some()
                            && ui.button(self.ui_text("Apply previewed changes")).clicked()
                        {
                            apply = self.dialogs.report_confirm.take();
                        }
                        if ui.button(self.ui_text("Copy report")).clicked() {
                            ui.ctx().copy_text(report.clone());
                        }
                        if let Some((name, mime)) = self.dialogs.report_export.clone()
                            && ui.button(self.ui_text("Save report…")).clicked()
                        {
                            self.save_report(name, mime, &report);
                        }
                    });
                    egui::ScrollArea::both().show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut localization::display_text(&report))
                                .desired_width(f32::INFINITY)
                                .interactive(false),
                        );
                    });
                });
            if open {
                self.dialogs.report = Some(report);
            } else {
                self.dialogs.report_export = None;
                self.dialogs.report_confirm = None;
            }
            if let Some(action) = apply {
                self.invoke_registered_at(
                    &action.name,
                    action.arguments,
                    s,
                    action.expected_revision,
                );
            }
        }
        if self.dialogs.export {
            let mut open = true;
            egui::Window::new(self.ui_text("Export to PDF…"))
                .open(&mut open)
                .show(ctx, |ui| {
                    {
                        let label = self.ui_text("All diagrams");
                        ui.checkbox(&mut self.dialogs.all, label);
                    }
                    {
                        let label = self.ui_text("Page numbers");
                        ui.checkbox(&mut self.dialogs.numbers, label);
                    }
                    {
                        let label = self.ui_text("Force light theme");
                        ui.checkbox(&mut self.dialogs.light, label);
                    }
                    let export = ui.button(self.ui_text("Export"));
                    ui_target("export.pdf.save", &export, None);
                    if export.clicked() {
                        self.export("pdf");
                        self.dialogs.export = false;
                    }
                });
            self.dialogs.export &= open;
        }
        if self.dialogs.colors {
            let mut open = true;
            egui::Window::new(self.ui_text("Select item color"))
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.color_edit_button_srgb(&mut self.dialogs.color);
                    if ui.button(self.ui_text("OK")).clicked() {
                        let [r, g, b] = self.dialogs.color;
                        self.plugin_color(s, Some(format!("#{r:02x}{g:02x}{b:02x}")));
                        self.dialogs.colors = false;
                    }
                });
            self.dialogs.colors &= open;
        }
        if self.dialogs.call {
            let mut open = true;
            egui::Window::new(self.ui_text("Call Mechanism"))
                .open(&mut open)
                .show(ctx, |ui| {
                    if s.view.selection.len() != 1
                        || s.document
                            .block(*s.view.selection.first().unwrap_or(&0))
                            .is_none()
                    {
                        ui.label(self.ui_text("Select exactly one block to add a call mechanism."));
                        return;
                    }
                    let block = *s.view.selection.first().unwrap();
                    ui.label(self.ui_text("Choose target block:"));
                    for b in s.document.diagrams[&s.view.diagram]
                        .blocks
                        .values()
                        .filter(|b| b.id != block && b.number != "A0")
                    {
                        ui.selectable_value(
                            &mut self.dialogs.call_ref,
                            Some(b.id),
                            format!("{} — {}", b.number, b.title),
                        );
                    }
                    if ui.button(self.ui_text("OK")).clicked()
                        && let Some(reference) = self.dialogs.call_ref
                    {
                        self.pending_call = Some((block, reference));
                        self.status = self
                            .tr("Click bottom frame to place call mechanism arrow. Esc to cancel.");
                        self.dialogs.call = false;
                    }
                });
            self.dialogs.call &= open;
        }
        if self.dialogs.swap {
            let mut open = true;
            egui::Window::new(self.ui_text("Swap numbers…"))
                .open(&mut open)
                .show(ctx, |ui| {
                    for i in 0..2 {
                        egui::ComboBox::from_id_salt(("swap", i))
                            .selected_text(
                                self.dialogs.swap_pair[i]
                                    .and_then(|id| s.document.block(id))
                                    .map(|b| b.number.as_str())
                                    .unwrap_or("—"),
                            )
                            .show_ui(ui, |ui| {
                                for b in s.document.diagrams[&s.view.diagram].blocks.values() {
                                    ui.selectable_value(
                                        &mut self.dialogs.swap_pair[i],
                                        Some(b.id),
                                        format!("{} {}", b.number, b.title),
                                    );
                                }
                            });
                    }
                    if ui.button(self.ui_text("OK")).clicked()
                        && let [Some(first), Some(second)] = self.dialogs.swap_pair
                    {
                        self.execute(Command::NumbersSwap { first, second });
                        self.dialogs.swap = false;
                    }
                });
            self.dialogs.swap &= open;
        }
        if self.pending.is_some() {
            egui::Window::new(self.ui_text("Unsaved changes"))
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(self.ui_text("Save changes before continuing?"));
                    ui.horizontal(|ui| {
                        if ui.button(self.ui_text("Save")).clicked() {
                            self.save(false);
                        }
                        if ui.button(self.ui_text("Discard")).clicked() {
                            let p = self.pending.take().unwrap();
                            self.perform(p);
                        }
                        if ui.button(self.ui_text("Cancel")).clicked() {
                            self.pending = None;
                        }
                    });
                });
        }
    }
    pub(super) fn tree_ui(&mut self, ui: &mut egui::Ui, s: &Engine, d: Id) {
        let label = format!("{} {}", s.document.node(d), s.document.title(d));
        egui::CollapsingHeader::new(label)
            .id_salt(d)
            .default_open(true)
            .show(ui, |ui| {
                if ui.button(self.ui_text("Open diagram")).clicked() {
                    self.execute(Command::Navigate { diagram: d });
                }
                for b in s.document.diagrams[&d].blocks.values() {
                    if let Some(c) = b.child {
                        self.tree_ui(ui, s, c);
                    } else if ui
                        .selectable_label(
                            s.view.selection.contains(&b.id),
                            format!("{} {}", b.number, b.title),
                        )
                        .clicked()
                    {
                        self.execute(Command::Navigate { diagram: d });
                        self.select(vec![b.id]);
                    }
                }
            });
    }
}
