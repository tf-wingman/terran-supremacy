//! Navigation, clipboard and arrangement actions share one path for keyboard,
//! buttons, menus and gamepad. Control of an approval stays in review.rs.
mod forms;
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
    Recovery,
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
    Command,
    Pages,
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
    Previous,
    Rename,
    Inventory,
    Export(Format),
    Import,
    Reload,
    Recover,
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
    Focus,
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
            DuplicatePage => book.duplicate_page()?,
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
            Previous => {
                let id = self.previous_page().ok_or("No previous diagram.")?.id;
                self.open(id)
            }
            Inventory => self.dialog(Dialog::Inventory),
            Import => self.transfer.import(),
            Export(format) => self.transfer.export(book.project(), book.page(), format),
            Recover => self.dialog(Dialog::Recovery),
            Reload => {
                if self.net.refresh_saved(book) {
                    self.show_notice("Checking for updates from the host.")
                } else {
                    self.dialog(Dialog::Discard)
                }
            }
            Rename => {
                let id = book.single().ok_or("Select one item.")?;
                self.dialog(Dialog::Name(Name::Item(id)))
            }
            Undo | Redo => book.undo(action == Redo)?,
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
            Fit => self.cameras.explicit = true,
            Focus => self.focus_flight(),
            Zoom(f) => self.view.zoom(f, self.view.area.center()),
            Grid => self.view.grid = !self.view.grid,
            Snap => self.view.snap = !self.view.snap,
            Labels => self.view.labels = !self.view.labels,
            Motion => self.view.motion = !self.view.motion,
            Left => {
                self.panels.toggle(Side::Shapes);
                self.focus_search = self.panels.visible(Side::Shapes);
            }
            Right => self.panels.toggle(Side::Inspector),
            Diagram | Orbit => {
                self.view.flat = action == Diagram;
                self.audio.cue(Cue::Servo)
            }
            Layout => {
                book.writable()?;
                book.edit(|b| geometry::layout(b.page_mut()))?;
                self.cameras.explicit = true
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
    pub(super) fn apply_mix(&mut self) {
        let factor = if self.mute { 0. } else { 1. };
        self.audio
            .volume(self.music * factor, self.effects * factor)
    }
}
