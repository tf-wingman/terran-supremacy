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
            ("Ctrl Shift N", "Create a project. Ctrl+N adds a diagram."),
            (
                "Ctrl K",
                "Search the inventory. Enter opens the first match.",
            ),
            (
                "Arrows  /  Tab",
                "Pick a ship by direction. Tab cycles every object.",
            ),
            (
                "[   ]",
                "Browse bridges, or stations when nothing is selected.",
            ),
            (
                "Enter  /  Esc",
                "Inspect, follow or open a detail. Esc steps back.",
            ),
            (
                "Q  /  R",
                "Open orders or target actions. Aim and press Enter.",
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
                "Q  /  Build",
                "Choose a bay with Page Up or Page Down. Aim and confirm.",
            ),
            ("G  /  C", "Move the target or start a bridge from it."),
            (
                "Arrows  /  [   ]",
                "Place on the grid. Brackets set fine or wide steps.",
            ),
            (
                "Space",
                "Add or remove a bridge from the selected ship to a new one.",
            ),
            (
                "Enter  /  Esc",
                "Confirm the preview or cancel without changes.",
            ),
            (
                "B  /  Right-click",
                "Search the hangar or open actions at the pointer.",
            ),
            (
                "Drag a port",
                "Route on 45° or 90° turns. Drop on a port to pin it.",
            ),
            (
                "F2  /  E",
                "Rename or inspect. Attach requirements in Notes.",
            ),
            (
                "Ctrl / Shift",
                "With arrows, nudge by 1 or 10. Shift-click adds targets.",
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
            (
                "F3  /  Dictate",
                "Speak into a field or note. Press again to stop.",
            ),
            (
                "F4  /  Talk",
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
                "Stick  /  D-pad",
                "Pick a ship in that direction, or position a preview.",
            ),
            (
                "Cross  /  Circle",
                "Inspect, follow or confirm. Circle cancels or goes back.",
            ),
            (
                "L1  /  R1",
                "Cycle bridges. Clear your selection to switch stations.",
            ),
            (
                "Square",
                "Open ship actions. Choose Move or Connect to preview.",
            ),
            (
                "Triangle",
                "Open orders. In a text field, open the keyboard.",
            ),
            ("Wheel", "Aim or rotate with L1 and R1. Cross confirms."),
            (
                "Build",
                "L1 and R1 change bays, then set fine or wide steps.",
            ),
            ("Deploy", "Square toggles a bridge from the selected ship."),
            ("Right stick", "Pan the map. L2 and R2 zoom at the target."),
            ("L3", "Toggle the cursor. Hold Cross to drag or resize."),
            (
                "Create  /  R3",
                "Talk to Emma or dictate text. Press again to stop.",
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
