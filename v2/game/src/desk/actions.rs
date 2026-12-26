//! Navigation, clipboard and arrangement actions share one path for keyboard,
//! buttons, menus and gamepad. Control of an approval stays in review.rs.
use super::*;
use editor::canvas::Sky;
use station::{
    Diagram, Project,
    geometry::{self, Align as Position},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Name {
    NewProject,
    Project,
    NewPage,
    Page,
    Detail(KeyId),
    Item(KeyId),
}
impl Name {
    fn title(self) -> &'static str {
        match self {
            Self::NewProject => "New project",
            Self::Project => "Rename project",
            Self::NewPage => "New diagram",
            Self::Page => "Rename diagram",
            Self::Detail(_) => "New detail diagram",
            Self::Item(_) => "Edit label",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialog {
    Name(Name),
    Delete(bool),
    Discard,
    Plan,
    Report(KeyId),
    Inventory,
    Help,
    Settings,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Menu {
    Project,
    File,
    Edit,
    View,
    Arrange,
    Insert,
    Pages,
    Context,
    Quick,
    Export,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    NewProject,
    NewPage,
    RenameProject,
    RenamePage,
    RemoveProject,
    RemovePage,
    DuplicatePage,
    MakeMaster,
    Open(KeyId),
    Rename,
    Inventory,
    Export(Format),
    Import,
    Reload,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    Delete,
    SelectAll,
    Lock,
    LockPage,
    Fit,
    Zoom(f32),
    Align(Position),
    Layout,
    Front,
    Back,
    Grid,
    Snap,
    Labels,
    Motion,
    Left,
    Right,
    Settings,
    Help,
    Tool(Tool),
    Detail,
    Orbit,
    Diagram,
}
impl Desk {
    pub(super) fn dialog(&mut self, dlg: Dialog) {
        self.gesture.cancel(&mut self.book);
        self.menu = None;
        self.field = match dlg {
            Dialog::Name(Name::NewProject) => String::new(),
            Dialog::Name(Name::NewPage) => String::new(),
            Dialog::Name(Name::Project) => self.book.project().name.clone(),
            Dialog::Name(Name::Page) => self.book.page().name.clone(),
            Dialog::Name(Name::Item(id)) => self
                .book
                .page()
                .node(id)
                .map(|n| n.label.clone())
                .or_else(|| self.book.page().link(id).map(|e| e.label.clone()))
                .unwrap_or_default(),
            Dialog::Name(Name::Detail(id)) => self
                .book
                .page()
                .node(id)
                .map(|n| n.label.clone())
                .unwrap_or_default(),
            _ => String::new(),
        };
        self.form_error.clear();
        self.need_focus = true;
        self.new_voice_form();
        self.dialog = Some(dlg);
    }
    fn name(&mut self, what: Name) -> Result<(), String> {
        let name = self.field.trim().to_string();
        if !matches!(what, Name::Item(_)) && (name.is_empty() || name.len() > 256) {
            return Err("Enter a name up to 256 bytes long.".into());
        }
        match what {
            Name::NewProject => self.book.add_project(Project::new(name))?,
            Name::Project => self.book.edit(|b| b.project_mut().name = name)?,
            Name::Page => {
                self.book.writable()?;
                self.book.edit(|b| b.page_mut().name = name)?
            }
            Name::NewPage => self.book.add_page(Diagram::new(name), None)?,
            Name::Detail(id) => self.book.add_page(Diagram::new(name), Some(id))?,
            Name::Item(id) => {
                if self.book.page().locked(id) {
                    return Err("Unlock this item to change its label.".into());
                }
                self.book.edit(|b| {
                    if let Some(n) = b.page_mut().nodes.iter_mut().find(|n| n.id == id) {
                        n.label = name
                    } else if let Some(e) = b.page_mut().links.iter_mut().find(|e| e.id == id) {
                        e.label = name
                    }
                })?;
            }
        }
        self.fit |= matches!(what, Name::NewPage | Name::NewProject | Name::Detail(_));
        self.audio.cue(Cue::Confirm);
        Ok(())
    }

    pub(super) fn act(&mut self, action: Act) {
        self.menu = None;
        if let Err(e) = self.execute(action) {
            self.show_notice(e)
        }
    }
    pub(super) fn execute(&mut self, action: Act) -> Result<(), String> {
        use Act::*;
        let book = &mut self.book;
        match action {
            NewProject => self.dialog(Dialog::Name(Name::NewProject)),
            RenameProject => self.dialog(Dialog::Name(Name::Project)),
            RenamePage => self.dialog(Dialog::Name(Name::Page)),
            NewPage => self.dialog(Dialog::Name(Name::NewPage)),
            RemoveProject => self.dialog(Dialog::Delete(true)),
            RemovePage => self.dialog(Dialog::Delete(false)),
            DuplicatePage => {
                book.duplicate_page()?;
                self.fit = true
            }
            MakeMaster => {
                let id = book.page().id;
                book.edit(|b| {
                    if let Some(i) = b.project().diagrams.iter().position(|d| d.id == id) {
                        b.project_mut().diagrams[..=i].rotate_right(1);
                        b.open(id);
                    }
                })?;
            }
            Open(id) => self.open(id),
            Inventory => self.dialog(Dialog::Inventory),
            Import => self.transfer.import(),
            Export(format) => self.transfer.export(book.project(), book.page(), format),
            Reload => {
                if self.net.synced(book) {
                    self.net.reload()
                } else {
                    self.dialog(Dialog::Discard)
                }
            }
            Rename => {
                let id = book.single().ok_or("Select one item.")?;
                self.dialog(Dialog::Name(Name::Item(id)))
            }
            Undo | Redo => {
                let id = book.page().id;
                book.undo(action == Redo)?;
                self.fit |= id != book.page().id;
            }
            Cut => {
                book.copy()?;
                book.delete()?
            }
            Copy => {
                book.copy()?;
                self.show_notice("Selection copied")
            }
            Paste => book.paste()?,
            Duplicate => {
                book.copy()?;
                book.paste()?
            }
            SelectAll => book.selection = book.page().ids().collect(),
            Delete => book.delete()?,
            Lock | LockPage => {
                let all = action == LockPage || book.selection.is_empty();
                let locked = if all {
                    book.page().locked
                } else {
                    book.selection.iter().all(|id| book.page().locked(*id))
                };
                book.lock(all, !locked)?;
                self.audio.cue(Cue::Dock);
            }
            Fit => self.fit = true,
            Zoom(f) => self.view.zoom(f, self.view.area.center()),
            Grid => self.view.grid = !self.view.grid,
            Snap => self.view.snap = !self.view.snap,
            Labels => self.view.labels = !self.view.labels,
            Motion => self.view.motion = !self.view.motion,
            Left => self.library_open = !self.library_open,
            Right => self.inspector_open = !self.inspector_open,
            Diagram | Orbit => {
                self.view.flat = action == Diagram;
                self.audio.cue(Cue::Servo)
            }
            Layout => {
                book.writable()?;
                book.edit(|b| geometry::layout(b.page_mut()))?;
                self.fit = true
            }
            Align(mode) => {
                let ids = book.selection.clone();
                if ids
                    .iter()
                    .filter(|id| book.page().node(**id).is_some())
                    .count()
                    < 2
                {
                    return Err("Select at least two shapes to align.".into());
                }
                book.edit(|b| geometry::align(b.page_mut(), &ids, mode))?;
            }
            Front | Back => {
                book.writable()?;
                book.edit(|b| {
                    let ids = b.selection.clone();
                    b.page_mut()
                        .nodes
                        .sort_by_key(|n| (ids.contains(&n.id) && !n.locked) == (action == Front));
                })?;
            }
            Tool(t) => {
                self.tool = t;
                self.gesture.cancel(&mut self.book);
            }
            Settings => self.dialog(Dialog::Settings),
            Help => self.dialog(Dialog::Help),
            Detail => {
                let id = book.single().ok_or("Select one node.")?;
                let n = book
                    .page()
                    .node(id)
                    .ok_or("Select a node to open its detail diagram.")?;
                if let Some(page) = n.detail {
                    self.open(page)
                } else {
                    self.dialog(Dialog::Name(Name::Detail(id)))
                }
            }
        }
        Ok(())
    }
    pub(super) fn dialogs(&mut self, ctx: &Context) {
        let Some(dialog) = self.dialog else { return };
        if let Dialog::Report(id) = dialog {
            return self.run_dialog(ctx, id);
        }
        let mut close = false;
        let mut action = None;
        let resp=Modal::new(Id::new("dialog")).show(ctx,|ui|{
            ui.set_width((ctx.content_rect().width()-56.).clamp(215.,455.));
            ui.spacing_mut().item_spacing=vec2(10.,10.);
            let name=match dialog{
                Dialog::Name(n)=>n.title(), Dialog::Delete(project)=>if project{"Delete project?"}else{"Delete diagram?"},
                Dialog::Inventory=>"Projects and diagrams",Dialog::Help=>"Editor controls",Dialog::Settings=>"View and sound",
                Dialog::Discard=>"Reload saved diagrams?",Dialog::Plan=>"Create plan",Dialog::Report(_)=>"Assignment",
            };
            ui.horizontal(|ui|{
                ui.label(RichText::new(name).font(font(21.)));
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.button("Close").clicked(){close=true}});
            });
            ui.separator();
            match dialog{
                Dialog::Plan=>close|=self.plan_dialog(ui),
                Dialog::Report(_)=>{},
                Dialog::Name(n)=>{
                    let response=ui.add(TextEdit::singleline(&mut self.field).id(Id::new("name field")).desired_width(f32::INFINITY).hint_text("Name").margin(vec2(10.,9.)));
                    if self.need_focus{
                        response.request_focus();self.need_focus=false;
                        if let Some(mut state)=TextEdit::load_state(ctx,response.id){
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0),egui::text::CCursor::new(self.field.chars().count()))));state.store(ctx,response.id)
                        }
                    }
                    if ui.button(if matches!(n,Name::NewPage|Name::NewProject|Name::Detail(_)){"Create"}else{"Save"}).clicked()||
                        response.lost_focus() && ui.input(|i|i.key_pressed(Key::Enter)){
                        match self.name(n){Ok(())=>close=true,Err(e)=>self.form_error=e}
                    }
                }
                Dialog::Inventory=>{
                    ui.add(TextEdit::singleline(&mut self.field).id(Id::new("inventory search")).hint_text("Find a project or diagram").desired_width(f32::INFINITY));
                    let q=self.field.to_lowercase();
                    ScrollArea::vertical().max_height(ctx.content_rect().height()*0.54).show(ui,|ui|{
                        for project in &self.book.data.projects{
                            let all=project.name.to_lowercase().contains(&q);
                            if !all && !project.diagrams.iter().any(|p|p.name.to_lowercase().contains(&q)){continue}
                            ui.label(RichText::new(&project.name).font(font(17.)).color(AMBER));
                            for (i,d) in project.diagrams.iter().enumerate(){
                                if !all&&!d.name.to_lowercase().contains(&q){continue}
                                let label=format!("{}{}    ·    {}",d.name,if i==0{"   /   Master"}else{""},quantity(d.nodes.len(),"node"));
                                if ui.selectable_label(d.id==self.book.page().id,label).clicked(){action=Some(Act::Open(d.id))}
                            }
                            ui.separator();
                        }
                    });
                    ui.horizontal(|ui|{if ui.button("New project").clicked(){action=Some(Act::NewProject)}
                        if ui.button("Import diagram").clicked(){action=Some(Act::Import)}});
                }
                Dialog::Delete(project)=>{
                    let what=if project{&self.book.project().name}else{&self.book.page().name};
                    ui.label(format!("Remove “{what}” from your library? Completed releases stay on disk."));
                    if ui.button(RichText::new("Delete").color(RED)).clicked(){
                        match self.book.remove_page(project){Ok(())=>{close=true;self.fit=true;},Err(s)=>self.form_error=s}
                    }
                }
                Dialog::Discard=>{
                    ui.label("Reloading discards unsaved changes in this window. Export a copy first if you need to keep them.");
                    if ui.button(RichText::new("Discard changes and reload").color(RED)).clicked(){self.net.reload();close=true}
                }
                Dialog::Settings=>{
                    ui.label(RichText::new("Space background").color(MUTED));
                    ui.horizontal_wrapped(|ui|{for (s,name) in [(Sky::Orbit,"Black hole"),(Sky::WhiteHole,"White hole"),(Sky::Gravastar,"Gravastar"),(Sky::DeepSpace,"Stars")]{
                        if ui.selectable_value(&mut self.view.sky,s,name).changed(){self.view.flat=false}
                    }});
                    ui.checkbox(&mut self.view.motion,"Animate ships and traffic");
                    ui.checkbox(&mut self.view.grid,"Show grid");ui.checkbox(&mut self.view.snap,"Snap to grid");
                    ui.checkbox(&mut self.view.labels,"Show labels");
                    ui.separator();
                    ui.add(Slider::new(&mut self.music,0.0..=1.0).text("Exploration score"));
                    ui.add(Slider::new(&mut self.effects,0.0..=1.0).text("Sound effects"));
                    ui.checkbox(&mut self.mute,"Mute music and effects");
                    self.apply_mix();
                }
                Dialog::Help=>{
                    ScrollArea::vertical().max_height(ctx.content_rect().height()*0.62).show(ui,|ui|{
                        for (input,result) in [("Drag a shape","Add a component. Double-click a label to edit it."),("Drag a side port","Link nodes. Drag corners to resize and the middle of a line to bend it."),("Shift + click","Select several items for a group edit or a partial lock."),("Wheel / Space + drag","Zoom / pan"),("V  H  C  T  N","Select, hand, connect, text, note"),("F / Ctrl + 0","Fit diagram"),("Arrow keys","Nudge selection. Shift for a larger step."),("Ctrl + C / X / V / D","Copy, cut, paste, duplicate"),("Ctrl + Z / Shift + Z","Undo / redo"),("Ctrl + L","Lock or unlock selection, or the entire page"),("Ctrl + O / S","Import / export draw.io"),("Ctrl + K","Find projects and diagrams"),("F3 / F4","Dictate into a field or note / Talk to Emma"),("Controller","Left stick moves the cursor. Right stick pans. Cross selects or drags, Circle goes back, Square opens a menu, Triangle opens tools or the keyboard."),("L1 / R1  ·  L2 / R2","Switch diagrams and zoom. L3 fits the diagram, R3 dictates and Share opens live Emma.") ]{
                            ui.label(RichText::new(input).color(BLUE).strong());ui.label(result);ui.separator();
                        }
                    });
                }
            }
            if !self.form_error.is_empty(){ui.colored_label(RED,&self.form_error);}
        });
        if close || resp.should_close() || action.is_some() {
            self.dialog = None
        }
        if let Some(act) = action {
            self.act(act)
        }
    }
    pub(super) fn apply_mix(&mut self) {
        let factor = if self.mute { 0. } else { 1. };
        self.audio
            .volume(self.music * factor, self.effects * factor)
    }
}
