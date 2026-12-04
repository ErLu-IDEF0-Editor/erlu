use super::*;

pub(super) fn file_event(name: String, bytes: std::result::Result<Vec<u8>, String>) -> FileEvent {
    let result = bytes.and_then(|bytes| {
        if std::path::Path::new(&name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("rsf"))
        {
            ramus::Project::read(&bytes)
                .map(|p| FileEvent::Ramus(Box::new(p)))
                .map_err(|e| e.to_string())
        } else if std::path::Path::new(&name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("bp1"))
        {
            erlu_core::bp1::import_idef0(&bytes)
                .map(|import| FileEvent::Bp1(Box::new(import)))
                .or_else(|e| Ok(FileEvent::Bp1Error(e)))
        } else {
            String::from_utf8(bytes)
                .map(|s| FileEvent::Opened(s, name))
                .map_err(|e| e.to_string())
        }
    });
    result.unwrap_or_else(FileEvent::Error)
}

pub(super) struct Preview {
    project: Option<Box<ramus::Project>>,
    selection: i64,
    sheet: Option<Id>,
    result: Result<ramus::Import>,
    diagnostics: Vec<validation::Diagnostic>,
}
impl Preview {
    fn select(&mut self, id: i64) {
        self.sheet = None;
        self.selection = id;
        self.result = self.project.as_ref().unwrap().import(id);
        self.diagnostics = self
            .result
            .as_ref()
            .map(|r| validation::validate(&r.document))
            .unwrap_or_default();
    }
}
impl ErluApp {
    pub fn preview_ramus(&mut self, project: Box<ramus::Project>) {
        let Some(model) = project.models.first() else {
            self.status = "Ramus: no models found".into();
            return;
        };
        let selection = model.id;
        let result = project.import(selection);
        let diagnostics = result
            .as_ref()
            .map(|r| validation::validate(&r.document))
            .unwrap_or_default();
        self.ramus = Some(Preview {
            project: Some(project),
            sheet: None,
            selection,
            result,
            diagnostics,
        });
    }
    pub fn preview_bp1(&mut self, import: ramus::Import) {
        let diagnostics = validation::validate(&import.document);
        self.ramus = Some(Preview {
            project: None,
            selection: 0,
            sheet: None,
            result: Ok(import),
            diagnostics,
        });
    }
    pub(super) fn ramus_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut preview) = self.ramus.take() else {
            return;
        };
        let mut open = true;
        let mut accept = false;
        let title = if preview.project.is_some() {
            self.ui_text("Import Ramus project")
        } else {
            self.ui_text("Import BP1 project")
        };
        egui::Window::new(title)
            .open(&mut open)
            .default_width(560.)
            .show(ctx, |ui| {
                if let Some(project) = &preview.project {
                    let mut id = preview.selection;
                    let chooser = egui::ComboBox::from_id_salt("ramus_model")
                        .selected_text(
                            project
                                .models
                                .iter()
                                .find(|m| m.id == id)
                                .map(|m| m.title.as_str())
                                .unwrap_or(""),
                        )
                        .show_ui(ui, |ui| {
                            for m in &project.models {
                                let choice = ui.selectable_value(&mut id, m.id, &m.title);
                                ui_target(&format!("ramus.model.{}", m.id), &choice, None);
                            }
                        });
                    ui_target("ramus.models", &chooser.response, None);
                    if id != preview.selection {
                        preview.select(id);
                    }
                }
                match &preview.result {
                    Ok(result) => {
                        ui.label(localization::display_text(&format!(
                            "{}: {}",
                            self.tr("Diagrams"),
                            result.document.diagrams.len()
                        )));
                        let blocks: usize = result
                            .document
                            .diagrams
                            .values()
                            .map(|d| d.blocks.len())
                            .sum();
                        let arrows: usize = result
                            .document
                            .diagrams
                            .values()
                            .map(|d| d.arrows.len())
                            .sum();
                        ui.label(localization::display_text(&format!(
                            "{}: {} · {}: {}",
                            self.tr("Blocks"),
                            blocks,
                            self.tr("Arrows"),
                            arrows
                        )));
                        ui.collapsing(self.ui_text("Model tree"), |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("ramus_tree")
                                .max_height(160.)
                                .show(ui, |ui| {
                                    show_tree(ui, &result.document, result.document.root);
                                });
                        });
                        ui.collapsing(
                            if preview.project.is_some() {
                                "Ramus ID → ErLu ID"
                            } else {
                                "BP1 → ErLu"
                            },
                            |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt("ramus_correspondence")
                                    .max_height(140.)
                                    .show_rows(
                                        ui,
                                        ui.text_style_height(&egui::TextStyle::Body),
                                        result.correspondence.len(),
                                        |ui, range| {
                                            for row in &result.correspondence[range] {
                                                ui.label(row);
                                            }
                                        },
                                    );
                            },
                        );
                        egui::ScrollArea::vertical()
                            .max_height(320.)
                            .show(ui, |ui| {
                                ui.strong(self.ui_text("Import changes"));
                                for (index, change) in result.changes.iter().enumerate() {
                                    if let Some(id) = change.diagram {
                                        let label = format!(
                                            "{} · {}",
                                            result.document.node(id),
                                            change.localized_message(&self.language)
                                        );
                                        let jump = ui.link(localization::display_text(&label));
                                        ui_target(
                                            &format!("ramus.change.{index}"),
                                            &jump,
                                            Some(&id.to_string()),
                                        );
                                        if jump.clicked() {
                                            preview.sheet = Some(id);
                                        }
                                    } else {
                                        ui.label(localization::display_text(
                                            &change.localized_message(&self.language),
                                        ));
                                    }
                                }
                                ui.separator();
                                ui.strong(self.ui_text("IDEF0 diagnostics"));
                                for d in &preview.diagnostics {
                                    ui.label(localization::display_text(&format!(
                                        "{} · {} · {}",
                                        result.document.node(d.diagram),
                                        d.code,
                                        d.localized_message(&self.language)
                                    )));
                                }
                            });
                        let button = ui.button(self.ui_text("Open as new document"));
                        ui_target("ramus.accept", &button, None);
                        accept = button.clicked();
                    }
                    Err(e) => {
                        ui.label(localization::display_text(
                            &e.localized_message(&self.language),
                        ));
                    }
                }
            });
        if let (Some(sheet), Ok(result)) = (preview.sheet, &preview.result) {
            let mut shown = true;
            let mut close = false;
            egui::Window::new(format!(
                "{} · {}",
                result.document.node(sheet),
                result.document.title(sheet)
            ))
            .id(egui::Id::unique("ramus_sheet_preview"))
            .open(&mut shown)
            .default_size([590., 400.])
            .show(ctx, |ui| {
                let button = ui.button(self.ui_text("Close"));
                ui_target("ramus.preview.close", &button, None);
                close = button.clicked();
                let size = render::scene_size(&result.document, sheet);
                let (response, painter) =
                    ui.allocate_painter(ui.available_size(), egui::Sense::hover());
                ui_target("ramus.preview.diagram", &response, Some(&sheet.to_string()));
                let rect = response.rect;
                let scale = (rect.width() / size.x as f32).min(rect.height() / size.y as f32);
                let scene =
                    render::scene_localized(&result.document, sheet, false, None, &self.language);
                for primitive in scene.primitives {
                    super::canvas::paint_primitive(&painter, primitive, scale, |p| {
                        rect.center() + Vec2::new(p.x as f32 * scale, p.y as f32 * scale)
                    });
                }
            });
            if close || !shown {
                preview.sheet = None;
            }
        }
        if accept {
            if let Ok(result) = preview.result {
                match serde_json::to_string(&result.document) {
                    Ok(text) => self.request(Pending::Loaded(text, String::new())),
                    Err(e) => self.status = e.to_string(),
                }
            }
        } else if open {
            self.ramus = Some(preview);
        }
    }
}

fn show_tree(ui: &mut egui::Ui, doc: &Document, sheet: Id) {
    for b in doc.diagrams[&sheet].blocks.values() {
        let title = localization::display_text(&format!("{}  {}", b.number, b.title));
        if let Some(child) = b.child {
            egui::CollapsingHeader::new(title)
                .id_salt(b.id)
                .show(ui, |ui| show_tree(ui, doc, child));
        } else {
            ui.label(title);
        }
    }
}
