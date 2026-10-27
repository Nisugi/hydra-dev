//! The command line: what is typed, sent on Enter, with the ghost of a
//! line sent before after it. One field, drawn at the window's foot, or
//! inside a Command line widget when one is placed: the window lends it
//! what is typed ([`Typing`]) and sends what was entered once its widgets
//! are drawn. Drawn inside the widget, it is that widget's window's own and
//! goes where the window goes, above or behind the others as it is.

use egui::Id;
use hydra_ui::History;

use hydra_ui::complete;

/// What the command line edits and reads, lent to whatever draws it.
pub(super) struct Typing<'a> {
    /// The line being typed.
    pub(super) input: &'a mut String,
    /// Up or down filled the line, or a key did: its cursor goes to the end.
    pub(super) walked: &'a mut bool,
    /// What was sent, which the ghost is taken from.
    pub(super) history: &'a History,
    /// The field's id: the keys' and the focus's way to it.
    pub(super) id: Id,
}

/// The command line in `ui`, filling its width: whether Enter was pressed
/// in it, the line then left for the window to send.
pub(super) fn command_line(ui: &mut egui::Ui, typing: &mut Typing<'_>) -> bool {
    let id = typing.id;
    let output = egui::TextEdit::singleline(&mut *typing.input)
        .id(id)
        // Tab is the keys', never egui's to move the keyboard on.
        .lock_focus(true)
        .hint_text("Type a command")
        .desired_width(f32::INFINITY)
        .show(ui);
    let response = output.response.response.clone();
    if std::mem::take(typing.walked) {
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let end = egui::text::CCursor::new(typing.input.chars().count());
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(end)));
        state.store(ui.ctx(), id);
    }
    ghost(ui, typing, &output);
    let entered = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    if entered {
        response.request_focus();
    }
    entered
}

/// The ghost after what is typed (`hydra_ui::complete`), in the weak colour,
/// while the cursor stands at the end with nothing selected.
fn ghost(ui: &egui::Ui, typing: &Typing<'_>, output: &egui::text_edit::TextEditOutput) {
    let Some(range) = output.cursor_range else {
        return;
    };
    let end = typing.input.chars().count();
    if range.primary.index.0 != end || range.secondary.index.0 != end {
        return;
    }
    let Some(rest) = complete::ghost(typing.input, typing.history) else {
        return;
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(rest, font, ui.visuals().weak_text_color());
    let at = egui::pos2(
        output.galley_pos.x + output.galley.rect.width(),
        output.galley_pos.y,
    );
    // Inside the field, not the text's own clip, which hugs what is typed
    // and would cut the ghost away.
    let field = output.response.rect.shrink2(egui::vec2(0.0, 1.0));
    ui.painter()
        .with_clip_rect(field)
        .galley(at, galley, ui.visuals().weak_text_color());
}
