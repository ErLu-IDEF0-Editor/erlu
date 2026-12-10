use super::*;

impl ErluApp {
    pub(super) fn menu(&mut self, ui: &mut egui::Ui, snapshot: &Engine) {
        egui::MenuBar::new().ui(ui, |ui| {
            let file_menu=ui.menu_button(self.ui_text("File"), |ui| {
                for (label,action) in [("New",0),("Open…",1),("Save",2),("Save As…",3),("Export to PDF…",4),("Export to Markdown…",5),("Export to SVG…",6)] {
                    let button=ui.button(self.ui_text(label));
                    if action==4 { ui_target("menu.export.pdf",&button,None); }
                    if button.clicked() {
                        ui.close();
                        match action {
                            0=>self.request(Pending::New), 1=>self.request(Pending::Open),
                            2=>self.save(false), 3=>self.save(true), 4=>self.dialogs.export=true,
                            5=>self.export("md"), _=>self.export("svg"),
                        }
                    }
                }
            });
            ui_target("menu.file",&file_menu.response,None);
            let edit_menu=ui.menu_button(self.ui_text("Edit"), |ui| {
                for (label,command) in [("Undo",Command::Undo{}),("Redo",Command::Redo{}),("Delete",Command::ObjectsDelete{ids:snapshot.view.selection.iter().copied().collect()})] {
                    if ui.button(self.ui_text(label)).clicked() {self.execute(command);ui.close();}
                }
                let block=snapshot.view.selection.first().copied().filter(|id|snapshot.view.selection.len()==1 && snapshot.document.block(*id).is_some() && snapshot.view.diagram!=snapshot.document.root && snapshot.document.diagrams[&snapshot.view.diagram].supplement.is_none());
                let move_button=ui.add_enabled(block.is_some(),egui::Button::new(self.ui_text("Move function…")));
                ui_target("menu.transfer",&move_button,None);
                if move_button.clicked() && let Some(block)=block {
                    self.dialogs.transfer=Some(transfer::TransferDialog{block,destination:None,report:None});ui.close();
                }
                if ui.button(self.ui_text("Swap numbers…")).clicked() {self.dialogs.swap=true;ui.close();}
                if ui.button(self.ui_text("Call Mechanism add")).clicked() {self.dialogs.call=true;ui.close();}
                let versions = ui.button(self.ui_text("Versions…"));
                ui_target("menu.versions", &versions, None);
                if versions.clicked() {
                    self.dialogs.versions = Some(versions::VersionDialog::new(snapshot));
                    ui.close();
                }
                #[cfg(not(target_arch = "wasm32"))]
                if ui.button(self.ui_text("Compare Git commits…")).clicked() {
                    self.dialogs.versions = Some(versions::VersionDialog::git(
                        snapshot, &self.file_name, ui.ctx(),
                    ));
                    ui.close();
                }
                let properties=ui.button(self.ui_text("Properties…"));
                ui_target("menu.properties",&properties,None);
                if properties.clicked() {
                    self.dialogs.metadata=Some(snapshot.document.meta.clone());
                    self.dialogs.state=snapshot.document.diagrams[&snapshot.view.diagram].state;
                    self.dialogs.new_metadata=false;self.dialogs.tab=0;ui.close();
                }
            });
            ui_target("menu.edit",&edit_menu.response,None);
            let tools_menu=ui.menu_button(self.ui_text("Tools"), |ui| {
                let button=ui.button(self.ui_text("Validation"));
                ui_target("menu.validate",&button,None);
                if button.clicked() {
                    self.dialogs.validation=Some((snapshot.revision,validation::validate(&snapshot.document)));
                    ui.close();
                }
                if ui.button(self.ui_text("Calculate Prices")).clicked() {
                    if let Some(r)=self.execute(Command::CalculatePrices{}) {self.dialogs.report_export=None;self.dialogs.report_confirm=None;self.dialogs.report=Some(format!("{}: {}",self.ui_text("Updated blocks"),r.result["updated_blocks"]));}
                    ui.close();
                }
                if ui.button(self.ui_text("Node tree…")).clicked() {self.dialogs.tree=true;ui.close();}
            });
            ui_target("menu.tools",&tools_menu.response,None);
            let view_menu=ui.menu_button(self.ui_text("View"), |ui| {
                for (label,zoom) in [("Fit",1.),("Scale +",snapshot.view.zoom*1.1),("Scale -",snapshot.view.zoom/1.1)] {
                    if ui.button(self.ui_text(label)).clicked() {
                        self.execute(if label=="Fit" {Command::ViewFit{}} else {Command::ViewSet{zoom:Some(zoom.clamp(0.05,40.)),center:None,theme:None}});
                        ui.close();
                    }
                }
                for (id,label,theme) in [("system","Follow system theme",Theme::System),("dark","Dark mode",Theme::Dark),("light","Light mode",Theme::Light)] {
                    let option = ui.selectable_label(snapshot.view.theme==theme,self.ui_text(label));
                    ui_target(&format!("view.theme.{id}"), &option, None);
                    if option.clicked() {
                        self.execute(Command::ViewSet{zoom:None,center:None,theme:Some(theme)});ui.close();
                    }
                }
                ui.separator();
                let mut enabled=snapshot.view.grid.enabled;
                let grid=ui.checkbox(&mut enabled,self.ui_text("Grid mode"));
                ui_target("view.grid",&grid,Some(if enabled {"true"}else{"false"}));
                if grid.changed(){self.execute(Command::GridSet{enabled,spacing:None});}
                let mut spacing=snapshot.view.grid.spacing;
                ui.horizontal(|ui|{
                    ui.label(self.ui_text("Grid spacing (mm)"));
                    if ui.add(egui::DragValue::new(&mut spacing).range(1.0..=50.0).speed(1.0)).changed(){
                        self.execute(Command::GridSet{enabled,spacing:Some(spacing)});
                    }
                });
            });
            ui_target("menu.view",&view_menu.response,None);
            let plugins=self.plugin_menus();
            let menu=ui.menu_button(self.ui_text("Plugins"), |ui| {
                if ui.button(self.ui_text("Set item color...")).clicked() {self.dialogs.colors=true;ui.close();}
                if ui.button(self.ui_text("Clear item colors")).clicked() {self.plugin_color(snapshot,None);ui.close();}
                for plugin in plugins {
                    if plugin.id == "colors" {continue;}
                    let actions:Vec<_>=plugin.actions.iter().filter(|spec|spec.input_schema["x-erlu-confirm-only"] != true).collect();
                    if actions.len()>3 {
                        let submenu=ui.menu_button(self.ui_text(&plugin.title), |ui| {
                            for spec in &actions {self.plugin_menu_action(ui,spec,Some(&plugin.title));}
                        });
                        ui_target(&format!("plugin.menu.{}",plugin.id),&submenu.response,Some(&plugin.title));
                    } else {
                        for spec in actions {self.plugin_menu_action(ui,spec,None);}
                    }
                }
                ui.separator();
                let load=ui.button(self.ui_text("Connect external plugin…"));
                ui_target("plugin.load",&load,None);
                if load.clicked() {
                    #[cfg(not(target_arch="wasm32"))]
                    if let Some(path)=rfd::FileDialog::new().add_filter(self.tr("Plugin manifest"),&["json"]).pick_file()
                        && let Err(e)=self.plugins.lock().unwrap().load(&path) {self.status=e.to_string();}
                    #[cfg(target_arch="wasm32")]
                    crate::web::load_plugin();
                    ui.close();
                }
            });
            ui_target("menu.plugins",&menu.response,None);
            egui::containers::menu::MenuButton::new("AI")
                .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
                .ui(ui, |ui| {
                    #[cfg(target_arch="wasm32")]
                    {
                        let caption=self.ui_text("Allow agent for this tab");ui.checkbox(&mut self.ai_enabled,caption);
                        ui.label(self.ui_text("Allowed origin"));ui.text_edit_singleline(&mut self.ai_origin);
                        if !self.ai_enabled {self.web_events.revoke();}
                        ui.label(self.ui_text("Connect using the erlu browser SDK"));
                    }
                    #[cfg(not(target_arch="wasm32"))]
                    {
                        if self.ai_token.is_empty() {ui.label(self.ui_text("Start with --mcp to enable MCP"));}
                        else {
                            ui.label("MCP: http://127.0.0.1:38479/mcp");ui.label(self.ui_text("Token"));
                            let mut token=self.ai_token.clone();ui.add(egui::TextEdit::singleline(&mut token).password(true).interactive(false));
                            if ui.button(self.ui_text("Copy connection")).clicked() {
                                ui.ctx().copy_text(json!({"url":"http://127.0.0.1:38479/mcp","headers":{"Authorization":format!("Bearer {}",self.ai_token)}}).to_string());
                            }
                        }
                    }
                });
            let language_menu = egui::containers::menu::MenuButton::new(self.ui_text("Language"))
                .config(egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside))
                .ui(ui, |ui| {
                for (language,label) in localization::LANGUAGES {
                    #[cfg(target_arch = "wasm32")]
                    {
                        let state = crate::web::language_state(language);
                        let selected = self.language == language;
                        let label = localization::display_text(label);
                        let activated = ui.horizontal(|ui| {
                            let option = ui.add_enabled(
                                state < 0,
                                egui::Button::selectable(selected, label),
                            );
                            let status = match state {
                                -1 | -4 if !selected && language != "en" => Some(("Downloaded", "downloaded")),
                                -3 => Some(("Retry download", "retry")),
                                0..=100 => {
                                    let bar = ui.add(egui::ProgressBar::new(state as f32 / 100.)
                                        .desired_width(86.)
                                        .show_percentage());
                                    ui_target(&format!("language.progress.{language}"), &bar, Some(&state.to_string()));
                                    None
                                }
                                _ => None,
                            };
                            ui_target(&format!("language.{language}"), &option, Some(status.map_or(language, |(_, code)| code)));
                            let retry = status.is_some_and(|(label, code)| {
                                if code == "retry" {
                                    ui.small_button(self.ui_text(label)).clicked()
                                } else {
                                    ui.label(self.ui_text(label));
                                    false
                                }
                            });
                            option.clicked() || retry
                        }).inner;
                        if activated {
                            let activate = matches!(state, -1 | -4);
                            crate::web::download_language(language, activate);
                            if activate { ui.close(); }
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                    let option=ui.selectable_label(self.language==language,localization::display_text(label));
                    ui_target(&format!("language.{}",language),&option,Some(language));
                    if option.clicked() {
                        self.language=language.into();self.execute(Command::LanguageSet{language:language.into()});ui.close();
                    }
                    }
                }
            });
            ui_target("menu.language", &language_menu.0, None);
            let diagrams = ui.menu_button(self.ui_text("Diagrams"), |ui| {
                let active = &snapshot.document.diagrams[&snapshot.view.diagram];
                let source = active.supplement.as_ref().map_or(active.id, |s| s.source);
                let mut new_diagram = None;
                for (key, label, kind, source) in [
                    ("tree.model", "New model tree", SupplementKind::NodeTree, snapshot.document.root),
                    ("tree.branch", "New branch tree", SupplementKind::NodeTree, source),
                    ("feo", "New FEO diagram", SupplementKind::Feo, source),
                ] {
                    if key == "tree.branch" && source == snapshot.document.root {
                        continue;
                    }
                    let button = ui.button(self.ui_text(label));
                    ui_target(&format!("diagrams.create.{key}"), &button, None);
                    if button.clicked() {
                        let title = match kind {
                            SupplementKind::NodeTree => self.tr("Node tree"),
                            SupplementKind::Feo => "FEO".to_owned(),
                        };
                        new_diagram = Some(Command::SupplementCreate { source, kind, title });
                        ui.close();
                    }
                }
                if let Some(command) = new_diagram
                    && let Some(result) = self.execute(command)
                    && let Some(diagram) = result.result["diagram"].as_u64()
                {
                    self.execute(Command::Navigate { diagram });
                }
                if let Some(supplement) = &active.supplement {
                    ui.separator();
                    let properties = ui.button(self.ui_text("Diagram properties…"));
                    ui_target("diagrams.properties", &properties, None);
                    if properties.clicked() {
                        self.dialogs.supplement = Some(SupplementForm { diagram: active.id, supplement: supplement.clone() });
                        ui.close();
                    }
                    if ui.button(self.ui_text("Delete diagram…")).clicked() {
                        self.dialogs.delete_supplement = Some(active.id);
                        ui.close();
                    }
                }
                if snapshot.document.diagrams.values().any(|d| d.supplement.is_some()) {
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                        for d in snapshot.document.diagrams.values().filter(|d| d.supplement.is_some()) {
                            let label = format!("{} · {}", snapshot.document.node(d.id), snapshot.document.title(d.id));
                            let item = ui.selectable_label(active.id == d.id, localization::display_text(&label));
                            ui_target(&format!("diagrams.open.{}", d.id), &item, Some(&label));
                            if item.clicked() {
                                self.execute(Command::Navigate { diagram: d.id });
                                ui.close();
                            }
                        }
                    });
                }
            });
            ui_target("menu.diagrams", &diagrams.response, None);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(format!("{}{}",if snapshot.dirty(){"● "}else{""},snapshot.document.meta.title));
            });
        });
    }
    fn plugin_menu_action(&mut self, ui: &mut egui::Ui, spec: &ActionSpec, submenu: Option<&str>) {
        let description = self.tr(&spec.description);
        let prefix = submenu.map(|title| format!("{} — ", self.tr(title)));
        let label = prefix
            .as_deref()
            .and_then(|prefix| description.strip_prefix(prefix))
            .unwrap_or(&description);
        let button = ui.button(localization::display_text(label));
        ui_target(
            &format!("plugin.action.{}", spec.name),
            &button,
            Some(label),
        );
        if button.clicked() {
            let arguments = form_defaults(&spec.input_schema);
            self.dialogs.plugin = Some(PluginForm {
                spec: spec.clone(),
                arguments,
            });
            ui.close();
        }
    }
    fn plugin_menus(&self) -> Vec<PluginMenu> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let host = self.plugins.lock().unwrap();
            let specs = host.specs();
            host.manifests()
                .into_iter()
                .map(|manifest| {
                    let actions = manifest
                        .actions
                        .iter()
                        .filter_map(|action| {
                            let name =
                                format!("plugin_{}_{}", manifest.id, action.name.replace('.', "_"));
                            specs.iter().find(|spec| spec.name == name).cloned()
                        })
                        .collect();
                    PluginMenu {
                        title: manifest
                            .title
                            .filter(|title| !title.trim().is_empty())
                            .unwrap_or_else(|| manifest.id.clone()),
                        id: manifest.id,
                        actions,
                    }
                })
                .collect()
        }
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::plugin_menus()
        }
    }
    pub(super) fn invoke_registered(&mut self, name: &str, args: Value, snapshot: &Engine) {
        self.invoke_registered_at(name, args, snapshot, snapshot.revision);
    }
    pub(super) fn invoke_registered_at(
        &mut self,
        name: &str,
        args: Value,
        snapshot: &Engine,
        expected_revision: u64,
    ) {
        if snapshot.revision != expected_revision {
            self.status = self.tr("Preview is stale; generate a new preview");
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let resolved = self.plugins.lock().unwrap().resolve(name);
            if let Some((id, action)) = resolved {
                let output = self
                    .plugins
                    .lock()
                    .unwrap()
                    .invoke_output(&id, &action, args, snapshot);
                match output {
                    Ok(output) => {
                        if self
                            .execute_at(
                                Command::Transaction {
                                    commands: output.commands,
                                },
                                snapshot.revision,
                            )
                            .is_some()
                            && !output.result.is_null()
                        {
                            self.set_plugin_report(&output.result);
                        }
                    }
                    Err(e) => self.status = e.to_string(),
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            crate::web::invoke_registered(name, args, snapshot.revision);
        }
    }
    fn set_plugin_report(&mut self, result: &Value) {
        if result.is_null() || result == &json!({}) {
            return;
        }
        self.dialogs.report_confirm = result
            .get("confirm_action")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        self.dialogs.report_export = result["filename"]
            .as_str()
            .zip(result["mime"].as_str())
            .map(|(name, mime)| (name.into(), mime.into()));
        self.dialogs.report = Some(
            result["text"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| serde_json::to_string_pretty(result).unwrap()),
        );
    }
    pub fn show_plugin_result(&mut self, result: Value) {
        if result["ok"] == false {
            self.status = result["error"]["message"]
                .as_str()
                .unwrap_or("Plugin error")
                .into();
        } else if let Some(value) = result.get("response").and_then(|r| r.get("result"))
            && value != &json!({})
            && !value.is_null()
        {
            self.set_plugin_report(value);
        }
    }
    pub(super) fn plugin_color(&mut self, snapshot: &Engine, color: Option<String>) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let result = self.plugins.lock().unwrap().invoke(
                "colors",
                if color.is_some() {
                    "colors.set"
                } else {
                    "colors.clear"
                },
                json!({"color":color}),
                snapshot,
            );
            match result {
                Ok(commands) => {
                    self.execute_at(Command::Transaction { commands }, snapshot.revision);
                }
                Err(e) => {
                    self.status = e.to_string();
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        crate::web::invoke_plugin(
            "colors",
            if color.is_some() {
                "colors.set"
            } else {
                "colors.clear"
            },
            json!({"color":color}),
            snapshot,
        );
    }
    pub(super) fn has_modal(&self) -> bool {
        self.dialogs.startup
            || self.dialogs.metadata.is_some()
            || self.dialogs.block.is_some()
            || self.dialogs.arrow.is_some()
            || self.dialogs.validation.is_some()
            || self.dialogs.report.is_some()
            || self.dialogs.versions.is_some()
            || self.dialogs.tree
            || self.dialogs.supplement.is_some()
            || self.dialogs.delete_supplement.is_some()
            || self.dialogs.export
            || self.dialogs.colors
            || self.dialogs.call
            || self.dialogs.transfer.is_some()
            || self.dialogs.swap
            || self.dialogs.plugin.is_some()
            || self.pending.is_some()
    }
}
