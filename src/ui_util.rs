use eframe::egui;

use crate::control::{CommandClient, MetaCommand};
use crate::fuzzy;
use gui_common::MessageModal;

// ---------------------------------------------------------------------------
// Layout helpers — font-scaled sizing for scroll areas and text fields.
//
// These compute dimensions relative to the current font and spacing so that
// layouts adapt automatically when the font or theme changes.
// ---------------------------------------------------------------------------

/// Compute the height needed for `rows` table rows, scaled to the current font and spacing.
///
/// Useful for setting `ScrollArea::max_height` or `min_scrolled_height` so that
/// a table shows a predictable number of rows regardless of font size.
pub fn row_height_for(ui: &egui::Ui, rows: usize) -> f32 {
    let row_height = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
    row_height * rows as f32
}

/// Default number of table rows a bounded list shows before it scrolls.
pub const SCROLL_MAX_ROWS: usize = 8;

/// Wrap `content` in a vertical scroll area that grows with its content up to
/// `max_rows` rows, then scrolls. The scrollbar stays hidden until the content
/// exceeds that height.
pub fn bounded_scroll<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    max_rows: usize,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::ScrollArea::vertical()
        .max_height(row_height_for(ui, max_rows))
        .auto_shrink([false, true]) // keep full width; shrink height to content
        .id_salt(id_salt)
        .show(ui, content)
        .inner
}

/// Compute the width needed for `chars` characters of text, scaled to the current font.
///
/// Useful for setting `TextEdit::desired_width` on numeric fields so they
/// don't stretch to fill available space. Includes padding for the text
/// edit frame.
pub fn char_width_for(ui: &egui::Ui, chars: usize) -> f32 {
    let char_width = ui.text_style_height(&egui::TextStyle::Body) * 0.6;
    char_width * chars as f32 + ui.spacing().button_padding.x * 2.0
}

/// The typed query and highlighted match of an open [`search_combo`].
#[derive(Clone, Default)]
struct SearchComboState {
    query: String,
    /// Position of the highlighted name among the query's matches.
    highlight: usize,
}

/// A combo box choosing `selected` from `names`. While it is open, typing
/// narrows the list to the [`fuzzy::matches`] of the query, Up and Down move
/// the highlight, and Enter chooses the highlighted name.
///
/// Each opening starts with an empty query, with the current choice
/// highlighted.
pub fn search_combo(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    names: &[&str],
    selected: &mut usize,
) -> egui::Response {
    // The id ComboBox gives its button for this salt.
    let button_id = ui.make_persistent_id(egui::Id::new(&id_salt));
    let state_id = button_id.with("search");
    let opening = !egui::ComboBox::is_open(ui.ctx(), button_id);
    let mut chosen = None;
    let mut response = egui::ComboBox::from_id_salt(&id_salt)
        .selected_text(names.get(*selected).copied().unwrap_or_default())
        // Only the match list scrolls, so the search field stays in view.
        .height(f32::INFINITY)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut state: SearchComboState = if opening {
                SearchComboState::default()
            } else {
                ui.data(|d| d.get_temp(state_id)).unwrap_or_default()
            };
            // Up and Down move the highlight, so the search field never sees them.
            let (up, down) = ui.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                )
            });
            let field = ui.add(
                egui::TextEdit::singleline(&mut state.query)
                    .hint_text("Search")
                    .desired_width(f32::INFINITY),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            let found = fuzzy::matches(&state.query, names);
            if opening || field.changed() {
                state.highlight = if state.query.is_empty() {
                    found.iter().position(|&i| i == *selected).unwrap_or(0)
                } else {
                    0
                };
            }
            if down {
                state.highlight = (state.highlight + 1).min(found.len().saturating_sub(1));
            }
            if up {
                state.highlight = state.highlight.saturating_sub(1);
            }

            // The list keeps one height, whatever it holds. A popup lays out
            // within its size from the last frame, so a list that shrank
            // would never grow back.
            let list_height = ui.spacing().combo_height;
            egui::ScrollArea::vertical()
                .max_height(list_height)
                .min_scrolled_height(list_height)
                .auto_shrink([true, false])
                .show(ui, |ui| {
                    if found.is_empty() {
                        ui.weak("(no match)");
                    }
                    for (position, &index) in found.iter().enumerate() {
                        let Some(name) = names.get(index) else {
                            continue;
                        };
                        let highlighted = position == state.highlight;
                        let row = ui.selectable_label(highlighted, *name);
                        if highlighted && (opening || field.changed() || up || down) {
                            row.scroll_to_me(None);
                        }
                        if row.clicked() {
                            chosen = Some(index);
                        }
                    }
                });

            if entered {
                chosen = chosen.or_else(|| found.get(state.highlight).copied());
            }
            if chosen.is_some() {
                ui.close();
            } else if opening || entered {
                field.request_focus();
            }
            ui.data_mut(|d| d.insert_temp(state_id, state));
        })
        .response;
    if let Some(index) = chosen
        && index != *selected
    {
        *selected = index;
        response.mark_changed();
    }
    response
}

/// Shared rendering context for GUI panels.
///
/// Bundles the dependencies common to all panel renderers so they don't
/// need to be threaded through every method call.
pub(crate) struct GuiContext<'a> {
    pub modal: &'a mut MessageModal,
    pub client: &'a CommandClient,
}

impl GuiContext<'_> {
    pub fn report_error(&mut self, error: impl std::fmt::Display) {
        self.modal.show("Error", error.to_string());
    }

    pub fn report_info(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.modal.show(title, message);
    }

    pub fn send_command(&mut self, cmd: MetaCommand) -> Result<(), anyhow::Error> {
        self.client.send_command(cmd).inspect_err(|e| {
            self.modal.show("Error", format!("{e:#}"));
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    struct Combo {
        visible: bool,
        selected: usize,
    }

    #[test]
    fn search_combo_chooses_by_keyboard() {
        let names = ["Flight", "Night", "Light", "Strobe"];
        let mut harness = Harness::new_ui_state(
            |ui, combo: &mut Combo| {
                if combo.visible {
                    search_combo(ui, "combo", &names, &mut combo.selected);
                }
            },
            Combo {
                visible: true,
                selected: 0,
            },
        );
        let open_and_type = |harness: &mut Harness<Combo>, query: &str| {
            harness.get_by_role(Role::ComboBox).click();
            harness.run();
            let field = harness.get_by_role(Role::TextInput);
            assert!(
                field.is_focused(),
                "the search field takes focus on opening"
            );
            field.type_text(query);
            harness.run();
        };

        // A query with a typo still finds its name, and Enter chooses it.
        open_and_type(&mut harness, "strboe");
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().selected, 3);
        assert!(
            harness.query_by_role(Role::TextInput).is_none(),
            "choosing closes"
        );

        // Down moves the highlight from the closest match to the next.
        open_and_type(&mut harness, "light");
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(harness.state().selected, 2);

        // Escape closes without choosing.
        open_and_type(&mut harness, "night");
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert_eq!(harness.state().selected, 2);
        assert!(
            harness.query_by_role(Role::TextInput).is_none(),
            "escape closes"
        );

        // Each opening starts with an empty query, even after the combo
        // disappeared while open.
        open_and_type(&mut harness, "zzz");
        harness.state_mut().visible = false;
        harness.run();
        harness.state_mut().visible = true;
        harness.run();
        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        assert_eq!(
            harness.get_by_role(Role::TextInput).value().as_deref(),
            Some("")
        );
    }

    #[test]
    fn render_search_combo() {
        let names = [
            "Amber",
            "Beacon",
            "Blinder",
            "Cyclorama",
            "Floodlight",
            "Followspot",
            "Fresnel",
            "Gobo",
            "Laser",
            "Moonflower",
            "Par",
            "Scanner",
            "Spotlight",
            "Strobe",
            "Uplight",
            "Wash",
        ];
        let mut harness = Harness::builder()
            .with_size(egui::vec2(240.0, 300.0))
            .build_ui_state(
                |ui, selected: &mut usize| {
                    search_combo(ui, "combo", &names, selected);
                },
                names.len() - 2,
            );

        // The search field sits above the list, scrolled to the current choice.
        harness.get_by_role(Role::ComboBox).click();
        harness.run();
        harness.snapshot("search_combo_open");

        // A query with a typo narrows the list.
        let query = "lihgt";
        harness.get_by_role(Role::TextInput).type_text(query);
        harness.run();
        harness.snapshot("search_combo_filtered");

        // Clearing the query brings back the popup as it opened.
        for _ in query.chars() {
            harness.key_press(egui::Key::Backspace);
        }
        harness.run();
        harness.snapshot("search_combo_open");
    }
}
