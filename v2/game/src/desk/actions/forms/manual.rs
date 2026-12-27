//! An in-flight reference with short, self-contained pages. No command here
//! alters the active diagram or dismisses the guide.
use super::*;
use editor::icons::glyph;
use skin::{GOLD, ICE, STEEL, WHITE};

struct Chapter {
    title: &'static str,
    icon: Icon,
    steps: &'static [(&'static str, &'static str)],
}

const GUIDE: [Chapter; 4] = [
    Chapter {
        title: "Flight",
        icon: Icon::Orbit,
        steps: &[
            (
                "Ctrl Shift N",
                "Start a project. Its first diagram is the master map.",
            ),
            ("Ctrl N", "Add another diagram to this project."),
            (
                "Ctrl K",
                "Search projects and diagrams. Enter opens the first match.",
            ),
            (
                "Q  /  Right-click",
                "Open quick orders or actions for the ship under the cursor.",
            ),
            (
                "W A S D",
                "Fly over the map, or hold Space and drag to pan.",
            ),
            (
                "Wheel  /  +  −",
                "Zoom in or out. Follow a bridge marker to its destination.",
            ),
            (
                "Z  /  F",
                "Focus a selection and return with Z. Fit the whole map with F.",
            ),
            ("M", "Switch between orbital and flat diagram views."),
            ("F10  /  F11", "Hide instruments or toggle fullscreen."),
            (
                "Esc",
                "Cancel, clear selection, then open the command deck.",
            ),
            (
                "F1",
                "Open this manual. Use Page Up and Page Down to turn pages.",
            ),
        ],
    },
    Chapter {
        title: "Build",
        icon: Icon::Connect,
        steps: &[
            (
                "B",
                "Search the hangar, then drag a ship or shape onto the map.",
            ),
            (
                "V  H  C  T  N",
                "Select, pan, connect, place text or drop a freestanding note.",
            ),
            (
                "Drag a port",
                "Drop on a ship for auto routing or on a port to pin the side.",
            ),
            (
                "Drag a handle",
                "Resize a ship, bend a bridge or reconnect an endpoint.",
            ),
            (
                "Double-click",
                "Follow a linked ship to its diagram. Alt+Left returns.",
            ),
            ("F2  /  Enter", "Edit the selected label. Enter saves it."),
            (
                "E",
                "Inspect a ship or bridge and attach requirements in Notes.",
            ),
            (
                "Shift + click",
                "Add to the selection. Drag empty space to select a group.",
            ),
            (
                "Arrow keys",
                "Nudge a selection. Hold Shift to move in larger steps.",
            ),
            (
                "Ctrl C / X / V / D",
                "Copy, cut, paste or duplicate the selection.",
            ),
            ("Ctrl Z  /  Ctrl Y", "Undo or redo a change."),
            (
                "Ctrl O  /  Ctrl S",
                "Import a project or export a draw.io file.",
            ),
        ],
    },
    Chapter {
        title: "Fleet",
        icon: Icon::Fleet,
        steps: &[
            (
                "Captain Emma",
                "Click her portrait to chat. Drag to pin her or right-click to follow.",
            ),
            ("F3", "Dictate into a field or note. Press again to stop."),
            (
                "F4",
                "Talk to Emma about the project or direct her to fly the map.",
            ),
            (
                "Detail diagram",
                "Select a ship and press E. Link a diagram or use + to create one.",
            ),
            (
                "Ctrl L",
                "Lock the selection and internal bridges, or the map if empty.",
            ),
            (
                "Ctrl Shift L",
                "Lock or unlock this entire diagram, even with a selection.",
            ),
            ("Plan", "Choose Codex or OpenCode and give the crew a goal."),
            (
                "Lock scope",
                "Submit the plan request. Keep editing outside the locked area.",
            ),
            (
                "Fleet",
                "Review the scope, specification, plan, directives and checks.",
            ),
            (
                "Approve",
                "Approve implementation yourself or send the plan back for edits.",
            ),
            (
                "Source ready",
                "Inspect files, export the source or preview a static site.",
            ),
        ],
    },
    Chapter {
        title: "Controller",
        icon: Icon::Controller,
        steps: &[
            (
                "Left stick",
                "Move the pointer. Aim within a command wheel.",
            ),
            (
                "Right stick",
                "Pan the map or scroll the panel under the pointer.",
            ),
            (
                "D-pad",
                "Jump between ships. Make fine adjustments while placing.",
            ),
            (
                "Cross  /  Circle",
                "Select or hold to drag. Circle cancels or goes back.",
            ),
            (
                "Square",
                "Open the action wheel. Aim and confirm with Cross.",
            ),
            (
                "Triangle",
                "Open quick orders or bring up the keyboard in a text field.",
            ),
            (
                "L1  /  R1",
                "Switch diagrams. On the keyboard, toggle case or symbols.",
            ),
            (
                "L2  /  R2",
                "Zoom out or in. On the keyboard, move the text cursor.",
            ),
            ("L3  /  R3", "Fit the diagram or toggle dictation."),
            (
                "Share / Create",
                "Start or stop the live voice channel with Emma.",
            ),
            (
                "Options",
                "Open the command deck. On the keyboard, send Enter.",
            ),
        ],
    },
];

pub(super) fn show(ui: &mut Ui) {
    let key = ui.make_persistent_id("manual chapter");
    let mut page = ui.data(|data| data.get_temp::<usize>(key)).unwrap_or(0);
    let count = GUIDE.len();
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::PageDown) {
            page = (page + 1) % count;
        }
        if i.consume_key(Modifiers::NONE, Key::PageUp) {
            page = (page + count - 1) % count;
        }
    });
    ui.spacing_mut().item_spacing = vec2(5., 4.);
    ui.horizontal_wrapped(|ui| {
        let cols = if ui.available_width() >= 505. { 4. } else { 2. };
        let w = ((ui.available_width() - (cols - 1.) * 5.) / cols).floor();
        for (index, chapter) in GUIDE.iter().enumerate() {
            let (r, hit) = ui.allocate_exact_size(vec2(w, 36.), Sense::click());
            let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
            if hit.clicked() {
                page = index;
            }
            let selected = page == index;
            hit.widget_info(|| {
                WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, chapter.title)
            });
            let p = ui.painter();
            skin::blade(
                p,
                r.shrink(1.),
                7.,
                selected,
                hit.hovered() || hit.has_focus(),
            );
            let tint = if selected { WHITE } else { ICE };
            if w > 120. {
                glyph(p, chapter.icon, r.left_center() + vec2(23., 0.), 18., tint);
                title(
                    p,
                    r.left_center() + vec2(41., 0.),
                    A::LEFT_CENTER,
                    chapter.title,
                    15.,
                    tint,
                );
            } else {
                title(p, r.center(), A::CENTER_CENTER, chapter.title, 14., tint);
            }
        }
    });
    ui.data_mut(|data| data.insert_temp(key, page));
    ui.add_space(6.);
    for &(shortcut, action) in GUIDE[page].steps {
        row(ui, shortcut, action);
    }
}

fn row(ui: &mut Ui, shortcut: &str, action: &str) {
    let w = ui.available_width();
    let stacked = w < 402.;
    let gap = if stacked { 0. } else { 152. };
    let body = ui.painter().layout(
        action.to_owned(),
        FontId::proportional(15.),
        WHITE,
        w - gap - 6.,
    );
    let top = if stacked { 26. } else { 0. };
    let h = top + (body.size().y + 11.).max(33.);
    let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter();
    line(
        p,
        r.left_bottom(),
        r.right_bottom(),
        STEEL.gamma_multiply(0.19),
        1.,
    );
    let key = p.layout_no_wrap(shortcut.to_owned(), font(13.5), GOLD);
    let y = if stacked { r.top() + 13. } else { r.center().y };
    let pad = Rect::from_min_size(pos2(r.left() + 1., y - 12.), vec2(key.size().x + 18., 24.));
    skin::blade(p, pad, 4., false, false);
    p.galley(pad.center() - key.size() * 0.5, key, GOLD);
    let textpos = pos2(
        r.left() + gap + 2.,
        r.center().y + (top - body.size().y) * 0.5,
    );
    p.galley(textpos, body, WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_pages_shows_every_binding_at_laptop_height() {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("Display".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let mut desk = Desk::default();
        desk.act(Act::Help);
        let screen = rect(0., 0., 1280., 720.);
        for page in 0..=GUIDE.len() {
            let mut out = FullOutput::default();
            for frame in 0..4 {
                let mut input = RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                };
                if frame == 0 && page > 0 {
                    input.events.extend([true, false].map(|pressed| Event::Key {
                        key: Key::PageDown,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }));
                }
                out = ctx.run(input, |ctx| desk.dialogs(ctx));
            }
            let chapter = &GUIDE[page % GUIDE.len()];
            for &(shortcut, action) in chapter.steps {
                for content in [shortcut, action] {
                    assert!(
                        out.shapes.iter().any(|clipped| {
                            let Shape::Text(text) = &clipped.shape else {
                                return false;
                            };
                            text.galley.text() == content
                                && clipped
                                    .clip_rect
                                    .intersect(screen)
                                    .expand(1.)
                                    .contains_rect(Rect::from_min_size(
                                        text.pos,
                                        text.galley.size(),
                                    ))
                        }),
                        "{} is missing {content}",
                        chapter.title
                    );
                }
            }
        }
    }
}
