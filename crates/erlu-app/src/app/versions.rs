use super::*;
use erlu_core::versions::{Change, ChangeKind, DiagramDiff, ObjectKind};
use std::ops::RangeInclusive;

pub(super) struct VersionDialog {
    name: String,
    review_edit: Option<(String, String, bool)>,
    before: Option<Id>,
    after: Option<Id>,
    diagram: Id,
    zoom: f32,
    pan: Vec2,
    confirm_restore: bool,
    comparison: Option<(ComparisonKey, DiagramDiff)>,
    #[cfg(not(target_arch = "wasm32"))]
    git: Option<GitDialog>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ComparisonKey {
    source: ComparisonSource,
    diagram: Id,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ComparisonSource {
    Local {
        revision: u64,
        before: Id,
        after: Option<Id>,
    },
    #[cfg(not(target_arch = "wasm32"))]
    Git { before: usize, after: usize },
}

struct Comparison<'a> {
    left: &'a Document,
    right: &'a Document,
    left_title: &'a str,
    right_title: &'a str,
    source: ComparisonSource,
    height: f32,
}

impl VersionDialog {
    pub(super) fn new(engine: &Engine) -> Self {
        Self {
            name: String::new(),
            review_edit: None,
            before: engine.document.versions.last_key_value().map(|(&id, _)| id),
            after: None,
            diagram: engine.view.diagram,
            zoom: 1.,
            pan: Vec2::ZERO,
            confirm_restore: false,
            comparison: None,
            #[cfg(not(target_arch = "wasm32"))]
            git: None,
        }
    }

    fn reset_view(&mut self) {
        self.zoom = 1.;
        self.pan = Vec2::ZERO;
    }
}

impl ErluApp {
    fn pick_review_comments(&self) {
        let tx = self.tx.clone();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            {
                let event = std::fs::read_to_string(path)
                    .map(FileEvent::ReviewComments)
                    .unwrap_or_else(|e| FileEvent::Error(e.to_string()));
                let _ = tx.send(event);
            }
        });
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
                .await
            {
                let event = String::from_utf8(file.read().await)
                    .map(FileEvent::ReviewComments)
                    .unwrap_or_else(|e| FileEvent::Error(e.to_string()));
                let _ = tx.send(event);
            }
        });
    }

    pub(super) fn import_review_comments(&mut self, text: &str) {
        let (revision, result) = {
            let state = self.shared.lock().unwrap();
            (state.revision, review::import(&state.document, text))
        };
        match result {
            Ok((count, cmd)) => {
                if let Some(c) = cmd
                    && self.execute_at(c, revision).is_none()
                {
                    return;
                }
                self.status = format!("{}: {count}", self.tr("New comments"));
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    fn author_comments(
        &mut self,
        ui: &mut egui::Ui,
        engine: &Engine,
        dialog: &mut VersionDialog,
    ) -> bool {
        let doc = &engine.document;
        let records = match review::threads(doc) {
            Ok(records) => records,
            Err(e) => {
                ui.label(e.to_string());
                return false;
            }
        };
        let mut navigate = false;
        for (id, thread) in records {
            let c = &thread.comment;
            let title = format!(
                "{} · #{} · {}",
                doc.version(thread.version_id)
                    .map(|v| v.name.as_str())
                    .unwrap_or("?"),
                c.object_id,
                c.text
            );
            ui.push_id(&id, |ui| {
                ui.label(title);
                ui.label(self.tr(if thread.resolved {
                    "Resolved"
                } else {
                    "Open comment"
                }));
                if !thread.reply.is_empty() {
                    ui.label(&thread.reply);
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.button(self.tr("Compare with original")).clicked() {
                        dialog.before = Some(thread.version_id);
                        dialog.after = None;
                        dialog.diagram = c.diagram_id;
                        dialog.reset_view();
                    }
                    if let Some(diagram) = c.location(doc)
                        && ui.button(self.tr("Show on diagram")).clicked()
                    {
                        self.execute(Command::Navigate { diagram });
                        if c.object_kind != review::Target::Diagram {
                            self.select(vec![c.object_id]);
                        }
                        navigate = true;
                    }
                    let control = ui.button(self.tr("Author response"));
                    ui_target(&format!("review.edit.{id}"), &control, None);
                    if control.clicked() {
                        dialog.review_edit =
                            Some((id.clone(), thread.reply.clone(), thread.resolved));
                    }
                });
                if let Some((editing, text, resolved)) = &mut dialog.review_edit
                    && editing == &id
                {
                    let edit = ui.text_edit_multiline(text);
                    ui_target(&format!("review.reply.{id}"), &edit, None);
                    let toggle = ui.checkbox(resolved, self.tr("Resolved"));
                    ui_target(&format!("review.resolved.{id}"), &toggle, None);
                    let control = ui.button(self.tr("Save response"));
                    ui_target(&format!("review.save.{id}"), &control, None);
                    if control.clicked() {
                        match review::respond(doc, &id, text, *resolved) {
                            Ok(c) => {
                                if self.execute_at(c, engine.revision).is_some() {
                                    dialog.review_edit = None;
                                }
                            }
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                }
                ui.separator();
            });
        }
        navigate
    }

    fn export_review(&mut self, engine: &Engine, version: Id) {
        // Legacy named snapshots predate the review namespace. Record identity
        // through the normal transaction so saving persists it in the author file.
        let mut legacy;
        let doc = if engine.document.extensions.contains_key(review::NAMESPACE) {
            &engine.document
        } else {
            let identity = review::new_identity();
            if self
                .execute_at(
                    Command::ExtensionSet {
                        namespace: review::NAMESPACE.into(),
                        version: 1,
                        data: identity.clone(),
                    },
                    engine.revision,
                )
                .is_none()
            {
                return;
            }
            legacy = engine.document.clone();
            legacy.extensions.insert(
                review::NAMESPACE.into(),
                json!({"version":1,"data":identity}),
            );
            &legacy
        };
        let result = review::package(doc, version, &self.language);
        match result {
            Ok(html) => {
                self.save_report(format!("review-{version}.html"), "text/html".into(), &html)
            }
            Err(e) => self.status = e.to_string(),
        }
    }

    pub(super) fn version_dialog(&mut self, ctx: &egui::Context, engine: &Engine) {
        let Some(mut dialog) = self.dialogs.versions.take() else {
            return;
        };
        let mut open = true;
        let mut navigate = false;
        let available = ctx.content_rect().size();
        #[cfg(not(target_arch = "wasm32"))]
        let title = if dialog.git.is_some() {
            "Compare Git commits…"
        } else {
            "Versions…"
        };
        #[cfg(target_arch = "wasm32")]
        let title = "Versions…";
        egui::Window::new(self.ui_text(title))
            .id(egui::Id::unique("versions"))
            .open(&mut open)
            .collapsible(false)
            .default_size([
                920_f32.min(available.x - 30.),
                590_f32.min(available.y - 40.),
            ])
            .min_width(320_f32.min(available.x - 30.))
            .scroll([false, true])
            .show(ctx, |ui| {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(mut git) = dialog.git.take() {
                    self.git_versions(ui, &mut dialog, &mut git, available.y);
                    dialog.git = Some(git);
                    return;
                }
                ui.horizontal(|ui| {
                    let name = ui.add(
                        egui::TextEdit::singleline(&mut dialog.name)
                            .hint_text(self.ui_text("Version name"))
                            .char_limit(erlu_core::versions::MAX_NAME)
                            .desired_width(230.0_f32.min(ui.available_width() * 0.55)),
                    );
                    ui_target("versions.name", &name, Some(&dialog.name));
                    let save = ui.add_enabled(
                        !dialog.name.trim().is_empty(),
                        egui::Button::new(self.ui_text("Save version")),
                    );
                    ui_target("versions.save", &save, None);
                    if (save.clicked()
                        || (name.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                        && let Some(response) = self.execute_at(
                            Command::VersionCreate {
                                name: dialog.name.clone(),
                            },
                            engine.revision,
                        )
                    {
                        dialog.before = response.result["id"].as_u64();
                        dialog.after = None;
                        dialog.name.clear();
                        self.status.clear();
                        dialog.confirm_restore = false;
                    }
                });
                if !self.status.is_empty() {
                    ui.label(localization::display_text(&self.status));
                }
                let document = &engine.document;
                if document.versions.is_empty() {
                    ui.label(self.ui_text("Save a version to compare later."));
                    return;
                }

                let control = ui.button(self.tr("Import review comments…"));
                ui_target("review.import", &control, None);
                if control.clicked() {
                    self.pick_review_comments();
                }
                if document
                    .extensions
                    .get(review::NAMESPACE)
                    .and_then(|ext| ext["data"].get("threads"))
                    .is_some()
                {
                    let panel = ui.collapsing(self.tr("Review comments"), |ui| {
                        navigate = self.author_comments(ui, engine, &mut dialog);
                    });
                    ui_target("review.panel", &panel.header_response, None);
                }
                let before = dialog
                    .before
                    .filter(|id| document.versions.contains_key(id))
                    .unwrap_or_else(|| *document.versions.last_key_value().unwrap().0);
                let after = dialog.after.filter(|id| document.versions.contains_key(id));
                let before_title = version_label(document, before);
                let after_title = after.map_or_else(
                    || self.tr("Current model"),
                    |id| version_label(document, id),
                );
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(self.ui_text("Baseline"));
                    egui::ComboBox::from_id_salt("version-before")
                        .selected_text(localization::display_text(&before_title))
                        .width(145.)
                        .show_ui(ui, |ui| {
                            for &id in document.versions.keys().rev() {
                                let item = ui.selectable_value(
                                    &mut dialog.before,
                                    Some(id),
                                    localization::display_text(&version_label(document, id)),
                                );
                                ui_target(&format!("versions.before.{id}"), &item, None);
                                if item.clicked() {
                                    dialog.confirm_restore = false;
                                }
                            }
                        });
                    ui.label(self.ui_text("Compare with"));
                    let chooser = egui::ComboBox::from_id_salt("version-after")
                        .selected_text(localization::display_text(&after_title))
                        .width(145.)
                        .show_ui(ui, |ui| {
                            let current = ui.selectable_value(
                                &mut dialog.after,
                                None,
                                self.ui_text("Current model"),
                            );
                            ui_target("versions.after.current", &current, None);
                            for &id in document.versions.keys().rev() {
                                let item = ui.selectable_value(
                                    &mut dialog.after,
                                    Some(id),
                                    localization::display_text(&version_label(document, id)),
                                );
                                ui_target(&format!("versions.after.{id}"), &item, None);
                            }
                        });
                    ui_target("versions.after", &chooser.response, None);
                    let restore = ui.button(self.ui_text("Restore baseline…"));
                    ui_target("versions.restore", &restore, None);
                    if restore.clicked() {
                        dialog.confirm_restore = true;
                    }
                });

                let export_label = self.ui_text("Export baseline for review…");
                let control = ui.button(export_label);
                ui_target("review.export", &control, None);
                if control.clicked() {
                    self.export_review(engine, before);
                }
                if dialog.confirm_restore {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(self.ui_text("Replace the current model with this version?"));
                        let confirm = ui.button(self.ui_text("Restore version"));
                        ui_target("versions.restore.confirm", &confirm, None);
                        if confirm.clicked()
                            && self
                                .execute_at(Command::VersionRestore { id: before }, engine.revision)
                                .is_some()
                        {
                            dialog.confirm_restore = false;
                        }
                        if ui.button(self.ui_text("Cancel")).clicked() {
                            dialog.confirm_restore = false;
                        }
                    });
                }

                let left = document.versions[&before].snapshot.as_ref();
                let right = after.map_or(document, |id| document.versions[&id].snapshot.as_ref());
                self.compare_documents(
                    ui,
                    &mut dialog,
                    Comparison {
                        left,
                        right,
                        left_title: &before_title,
                        right_title: &after_title,
                        source: ComparisonSource::Local {
                            revision: engine.revision,
                            before,
                            after,
                        },
                        height: available.y,
                    },
                );
            });
        if open && !navigate {
            self.dialogs.versions = Some(dialog);
        }
    }

    fn compare_documents(
        &self,
        ui: &mut egui::Ui,
        dialog: &mut VersionDialog,
        comparison: Comparison<'_>,
    ) {
        let Comparison {
            left,
            right,
            left_title,
            right_title,
            source,
            height,
        } = comparison;
        let ids = erlu_core::versions::diagram_ids(left, right);
        if !ids.contains(&dialog.diagram) {
            dialog.diagram = right.root;
        }
        ui.horizontal_wrapped(|ui| {
            let chooser = egui::ComboBox::from_id_salt("version-diagram")
                .selected_text(localization::display_text(&diagram_label(
                    left,
                    right,
                    dialog.diagram,
                )))
                .width(205.)
                .show_ui(ui, |ui| {
                    for id in ids {
                        let item = ui.selectable_value(
                            &mut dialog.diagram,
                            id,
                            localization::display_text(&diagram_label(left, right, id)),
                        );
                        ui_target(&format!("versions.diagram.{id}"), &item, None);
                    }
                });
            ui_target("versions.diagram", &chooser.response, None);
            ui.add(
                egui::Slider::new(&mut dialog.zoom, zoom_range())
                    .logarithmic(true)
                    .custom_formatter(|value, _| format!("{:.0}%", value * 100.0))
                    .text(self.ui_text("Zoom")),
            );
            if ui.button(self.ui_text("Fit")).clicked() {
                dialog.reset_view();
            }
        });

        let key = ComparisonKey {
            source,
            diagram: dialog.diagram,
        };
        if dialog
            .comparison
            .as_ref()
            .is_none_or(|(cached, _)| *cached != key)
        {
            let changed_diagram = dialog
                .comparison
                .as_ref()
                .is_some_and(|(old, _)| old.diagram != key.diagram);
            if changed_diagram {
                dialog.reset_view();
            }
            dialog.comparison = erlu_core::versions::compare(left, right, key.diagram)
                .ok()
                .map(|diff| (key, diff));
        }
        let Some((_, diff)) = &dialog.comparison else {
            return;
        };
        self.version_legend(ui, diff);
        let l_size = left
            .diagrams
            .contains_key(&key.diagram)
            .then(|| render::scene_size(left, key.diagram));
        let r_size = right
            .diagrams
            .contains_key(&key.diagram)
            .then(|| render::scene_size(right, key.diagram));
        let common_size = l_size
            .into_iter()
            .chain(r_size)
            .fold(Point::default(), |a, b| {
                Point::new(a.x.max(b.x), a.y.max(b.y))
            });
        let compact = ui.available_width() < 560.;
        let frame_height = if compact {
            215.
        } else {
            (height - 270.).clamp(245., 420.)
        };
        let mut navigation = ViewGesture::default();
        let dark = ui.visuals().dark_mode;
        let left_label = format!("{} · {}", self.tr("Baseline"), left_title);
        let right_label = format!("{} · {}", self.tr("Compare with"), right_title);
        let pane = |ui: &mut egui::Ui, doc, label: &str, after, navigation: &mut ViewGesture| {
            ui.label(localization::display_text(label));
            *navigation += self.version_pane(
                ui,
                doc,
                diff,
                PaneView {
                    common_size,
                    frame_height,
                    after,
                    dark,
                    zoom: dialog.zoom,
                    pan: dialog.pan,
                },
            );
        };
        if compact {
            pane(ui, left, &left_label, false, &mut navigation);
            pane(ui, right, &right_label, true, &mut navigation);
        } else {
            ui.columns(2, |columns| {
                pane(&mut columns[0], left, &left_label, false, &mut navigation);
                pane(&mut columns[1], right, &right_label, true, &mut navigation);
            });
        }
        let next_zoom = (dialog.zoom * navigation.zoom).clamp(0.5, 8.);
        if next_zoom != dialog.zoom || navigation.pan != Vec2::ZERO {
            dialog.pan = dialog.pan * (next_zoom / dialog.zoom) + navigation.pan;
            dialog.zoom = next_zoom;
            ui.ctx().request_repaint();
        }
    }

    fn version_legend(&self, ui: &mut egui::Ui, diff: &DiagramDiff) {
        let dark = ui.visuals().dark_mode;
        ui.horizontal_wrapped(|ui| {
            for (kind, label) in [
                (ChangeKind::Added, "Added"),
                (ChangeKind::Removed, "Removed"),
                (ChangeKind::Modified, "Modified"),
            ] {
                let count = diff
                    .objects
                    .iter()
                    .filter(|change| change.kind == kind)
                    .count();
                ui.colored_label(
                    change_color(kind, dark),
                    localization::display_text(&format!("{} {count}", self.tr(label))),
                );
            }
            if let Some(kind) = diff.diagram_change {
                ui.label(self.ui_text(match kind {
                    ChangeKind::Added => "Diagram added",
                    ChangeKind::Removed => "Diagram removed",
                    ChangeKind::Modified => "Diagram properties changed",
                }));
            } else if diff.objects.is_empty() {
                ui.label(self.ui_text("No differences in this diagram."));
            }
        });
    }

    fn version_pane(
        &self,
        ui: &mut egui::Ui,
        doc: &Document,
        diff: &DiagramDiff,
        view: PaneView,
    ) -> ViewGesture {
        let PaneView {
            common_size,
            frame_height,
            after,
            dark,
            zoom,
            pan,
        } = view;
        let (response, painter) = ui.allocate_painter(
            Vec2::new(ui.available_width(), frame_height),
            egui::Sense::drag(),
        );
        ui_target(
            if after {
                "versions.canvas.after"
            } else {
                "versions.canvas.before"
            },
            &response,
            None,
        );
        let frame = response.rect;
        painter.rect_filled(frame, 2., ui.visuals().faint_bg_color);
        painter.rect_stroke(
            frame,
            2.,
            ui.visuals().widgets.noninteractive.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let Some(diagram) = doc.diagrams.get(&diff.diagram) else {
            painter.text(
                frame.center(),
                egui::Align2::CENTER_CENTER,
                self.ui_text("Diagram absent"),
                egui::FontId::proportional(13.),
                ui.visuals().text_color(),
            );
            return ViewGesture::default();
        };
        let scale = ((frame.width() - 16.).max(1.) / common_size.x as f32)
            .min((frame.height() - 16.).max(1.) / common_size.y as f32)
            * zoom;
        let to_screen = |p: Point| frame.center() + pan + Vec2::new(p.x as f32, p.y as f32) * scale;
        for primitive in
            render::scene_localized(doc, diagram.id, dark, None, &self.language).primitives
        {
            canvas::paint_primitive(&painter, primitive, scale, to_screen);
        }
        let tree = diagram
            .supplement
            .as_ref()
            .filter(|s| s.kind == SupplementKind::NodeTree)
            .map(|s| {
                render::node_tree_layout(doc, s.source)
                    .1
                    .into_iter()
                    .map(|node| (node.block.id, (node.min, node.max())))
                    .collect::<BTreeMap<_, _>>()
            });
        for change in &diff.objects {
            if (after && change.kind == ChangeKind::Removed)
                || (!after && change.kind == ChangeKind::Added)
            {
                continue;
            }
            let stroke = Stroke::new(2., change_color(change.kind, dark));
            paint_change(
                &painter,
                doc,
                diagram,
                tree.as_ref(),
                *change,
                stroke,
                to_screen,
            );
        }
        ViewGesture {
            pan: if response.dragged_by(PointerButton::Primary) {
                response.drag_motion()
            } else {
                Vec2::ZERO
            },
            zoom: if response.hovered() && ui.input(|i| i.modifiers.command) {
                ui.input(|i| (i.smooth_scroll_delta.y * 0.005).exp())
            } else {
                1.
            },
        }
    }
}

fn paint_change(
    painter: &egui::Painter,
    doc: &Document,
    diagram: &Diagram,
    tree: Option<&BTreeMap<Id, (Point, Point)>>,
    change: Change,
    stroke: Stroke,
    to_screen: impl Fn(Point) -> Pos2,
) {
    match change.object {
        ObjectKind::Block => {
            let bounds = if let Some(tree) = tree {
                tree.get(&change.id).copied()
            } else {
                diagram
                    .blocks
                    .get(&change.id)
                    .map(|block| (block.pos, block.corner()))
            };
            if let Some((min, max)) = bounds {
                painter.rect_stroke(
                    Rect::from_two_pos(to_screen(min), to_screen(max)).expand(2.),
                    1.,
                    stroke,
                    egui::StrokeKind::Outside,
                );
            }
        }
        ObjectKind::Arrow => {
            if let Some(arrow) = diagram.arrows.get(&change.id) {
                let path = render::route(doc, diagram.id, arrow)
                    .into_iter()
                    .map(to_screen)
                    .collect::<Vec<_>>();
                if path.len() > 1 {
                    painter.add(egui::Shape::line(path, stroke));
                }
            }
        }
        ObjectKind::Junction => {
            if let Some(junction) = diagram.junctions.get(&change.id) {
                painter.circle_stroke(to_screen(junction.pos), 4., stroke);
            }
        }
    }
}

fn change_color(kind: ChangeKind, dark: bool) -> Color32 {
    parse_color(match (kind, dark) {
        (ChangeKind::Added, true) => "#64dca3",
        (ChangeKind::Removed, true) => "#ff8787",
        (ChangeKind::Modified, true) => "#ffcc71",
        (ChangeKind::Added, false) => "#08704c",
        (ChangeKind::Removed, false) => "#b22138",
        (ChangeKind::Modified, false) => "#935b00",
    })
}

fn version_label(doc: &Document, id: Id) -> String {
    format!("{} · #{id}", doc.versions[&id].name)
}

fn diagram_label(before: &Document, after: &Document, id: Id) -> String {
    let doc = if after.diagrams.contains_key(&id) {
        after
    } else {
        before
    };
    format!("{} · {}", doc.node(id), doc.title(id))
}

struct PaneView {
    common_size: Point,
    frame_height: f32,
    after: bool,
    dark: bool,
    zoom: f32,
    pan: Vec2,
}

struct ViewGesture {
    pan: Vec2,
    zoom: f32,
}

impl Default for ViewGesture {
    fn default() -> Self {
        Self {
            pan: Vec2::ZERO,
            zoom: 1.,
        }
    }
}

impl std::ops::AddAssign for ViewGesture {
    fn add_assign(&mut self, other: Self) {
        self.pan += other.pan;
        self.zoom *= other.zoom;
    }
}

fn zoom_range() -> RangeInclusive<f32> {
    0.5..=8.0
}

#[cfg(not(target_arch = "wasm32"))]
mod git {
    use super::super::git_history::{ComparedCommits, GitError, GitResult, History};
    use super::*;
    use std::path::PathBuf;

    enum Job<T> {
        Pending(mpsc::Receiver<GitResult<T>>),
        Finished(GitResult<T>),
    }

    impl<T: Send + 'static> Job<T> {
        fn start(
            ctx: &egui::Context,
            work: impl FnOnce() -> GitResult<T> + Send + 'static,
        ) -> Self {
            let (send, receive) = mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(work());
                ctx.request_repaint();
            });
            Self::Pending(receive)
        }

        fn result(&mut self) -> Option<&GitResult<T>> {
            if let Self::Pending(receiver) = self {
                match receiver.try_recv() {
                    Ok(result) => *self = Self::Finished(result),
                    Err(mpsc::TryRecvError::Empty) => return None,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        *self = Self::Finished(Err(GitError {
                            message: "Could not read Git history.",
                            detail: String::new(),
                        }));
                    }
                }
            }
            match self {
                Self::Finished(result) => Some(result),
                Self::Pending(_) => None,
            }
        }
    }

    pub(super) struct GitDialog {
        history: Job<History>,
        before: usize,
        after: usize,
        snapshots: Option<CommitPair>,
    }

    struct CommitPair {
        before: usize,
        after: usize,
        documents: Job<ComparedCommits>,
    }

    impl VersionDialog {
        pub(in crate::app) fn git(engine: &Engine, path: &str, ctx: &egui::Context) -> Self {
            let mut dialog = Self::new(engine);
            let history = if path.is_empty() {
                Job::Finished(Err(GitError {
                    message: "Open a saved model from a Git repository.",
                    detail: String::new(),
                }))
            } else {
                let path = PathBuf::from(path);
                Job::start(ctx, move || History::load(&path))
            };
            dialog.git = Some(GitDialog {
                history,
                before: 1,
                after: 0,
                snapshots: None,
            });
            dialog
        }
    }

    impl ErluApp {
        pub(super) fn git_versions(
            &self,
            ui: &mut egui::Ui,
            dialog: &mut VersionDialog,
            git: &mut GitDialog,
            height: f32,
        ) {
            let history = match git.history.result() {
                Some(Ok(history)) => history,
                Some(Err(error)) => return self.git_error(ui, error),
                None => {
                    ui.spinner();
                    ui.label(self.ui_text("Reading Git history…"));
                    return;
                }
            };
            if history.commits.len() < 2 {
                ui.label(self.ui_text("This model has fewer than two Git commits."));
                return;
            }
            ui.horizontal_wrapped(|ui| {
                for (label, salt, selected) in [
                    ("Baseline commit", "git-before", &mut git.before),
                    ("Comparison commit", "git-after", &mut git.after),
                ] {
                    ui.label(self.ui_text(label));
                    egui::ComboBox::from_id_salt(salt)
                        .selected_text(localization::display_text(
                            &history.commits[*selected].label(),
                        ))
                        .width(270_f32.min(ui.available_width().max(120.)))
                        .show_ui(ui, |ui| {
                            for (index, commit) in history.commits.iter().enumerate() {
                                ui.selectable_value(
                                    selected,
                                    index,
                                    localization::display_text(&commit.label()),
                                );
                            }
                        });
                }
            });
            let pair = git
                .snapshots
                .get_or_insert_with(|| commit_pair(ui.ctx(), history, git.before, git.after));
            if (pair.before, pair.after) != (git.before, git.after) {
                *pair = commit_pair(ui.ctx(), history, git.before, git.after);
                dialog.reset_view();
            }
            match pair.documents.result() {
                Some(Ok(compared)) => {
                    if compared.id_collision {
                        ui.label(self.ui_text(
                            "These branches may reuse object IDs. Review matches carefully.",
                        ));
                    }
                    self.compare_documents(
                        ui,
                        dialog,
                        Comparison {
                            left: &compared.left,
                            right: &compared.right,
                            left_title: &history.commits[git.before].label(),
                            right_title: &history.commits[git.after].label(),
                            source: ComparisonSource::Git {
                                before: git.before,
                                after: git.after,
                            },
                            height,
                        },
                    );
                }
                Some(Err(error)) => self.git_error(ui, error),
                None => {
                    ui.spinner();
                    ui.label(self.ui_text("Reading models at selected commits…"));
                }
            }
        }

        fn git_error(&self, ui: &mut egui::Ui, error: &GitError) {
            ui.label(self.ui_text(error.message));
            if !error.detail.is_empty() {
                ui.label(localization::display_text(&error.detail));
            }
        }
    }

    fn commit_pair(
        ctx: &egui::Context,
        history: &History,
        before: usize,
        after: usize,
    ) -> CommitPair {
        let model = history.model.clone();
        let left = history.commit_id(before);
        let right = history.commit_id(after);
        let documents = Job::start(ctx, move || model.compare(&left, &right));
        CommitPair {
            before,
            after,
            documents,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
use git::GitDialog;
