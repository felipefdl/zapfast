//! The MCP page: the server's switch and state, and what a client needs to
//! connect. A child of [`super`] so that it is built from the Settings page's
//! own sections and rows.

use egui::{Align, Layout, Rect, pos2, vec2};

use super::{COLUMN_WIDTH, Filter, SIDE_MARGIN, Section, TITLE_MIN_CONTENT, TOP_MARGIN, Text};
use crate::app::App;
use crate::mcp::{PageAction, Status, tools};
use crate::model::{Action, Page};
use crate::theme::{self, Icon};
use crate::ui::mirror;

/// The page's name, and the rail's tooltip. This fork's own text is English only,
/// so it stays out of the translation sources.
pub(crate) const TITLE: &str = "MCP server";

/// What stands in for the token until it is shown.
const MASK: &str = "••••••••••••••••";

/// What the rail's MCP button does.
pub(crate) fn open(app: &App, actions: &mut Vec<Action>) {
    if app.page != Page::Mcp {
        // The rail's destinations take turns, as for Calls.
        if app.show_starred {
            actions.push(Action::ToggleStarred);
        }
        actions.push(Action::Open(Page::Mcp));
    }
}

/// The page, laid out as Settings is.
pub(crate) fn show(app: &mut App, ui: &mut egui::Ui) {
    crate::ui::banner(app, ui);
    let palette = app.palette;
    let page = ui.max_rect();
    let width = (page.width() - 2.0 * SIDE_MARGIN).clamp(0.0, COLUMN_WIDTH);
    let room = crate::ui::caption_room(
        ui.ctx(),
        Rect::from_min_size(
            pos2(page.center().x - width / 2.0, page.top() + TOP_MARGIN),
            vec2(width, 32.0),
        ),
        TITLE_MIN_CONTENT,
    );
    egui::ScrollArea::vertical()
        .id_salt("mcp")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let full = ui.available_width();
            let width = (full - 2.0 * SIDE_MARGIN).clamp(0.0, COLUMN_WIDTH);
            let column = Rect::from_min_size(
                ui.cursor().min + vec2((full - width) / 2.0, TOP_MARGIN),
                vec2(width, ui.available_height()),
            );
            let rtl = mirror::rtl(ui.ctx());
            let align = if rtl { Align::Max } else { Align::Min };
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(column)
                    .layout(Layout::top_down(align)),
                |ui| {
                    ui.set_width(width);
                    ui.add_space(room.top);
                    ui.horizontal(|ui| {
                        ui.add_space(if rtl { room.right } else { room.left });
                        if theme::icon_button(
                            ui,
                            mirror::icon(Icon::ArrowLeft, rtl),
                            20.0,
                            palette.secondary,
                            palette.text,
                            "Back (Esc)",
                        )
                        .clicked()
                        {
                            app.actions.push(Action::Open(Page::Chats));
                        }
                        theme::text(ui, TITLE, theme::bold(24.0), palette.text);
                    });
                    ui.add_space(6.0);
                    let everything = Filter::new("");
                    for section in sections(app) {
                        section.show(ui, app, &everything);
                    }
                },
            );
            ui.add_space(TOP_MARGIN);
        });
}

fn sections(app: &App) -> [Section; 3] {
    [server(app), client(app), tool_list()]
}

fn server(app: &App) -> Section {
    let config = &app.settings.mcp;
    let mut section = Section::new("Server".into());
    section.toggle(
        "Enable",
        "Agents with the token can read chats and send messages as you, even while ZapFast is hidden or locked. Locked chats stay private.",
        |settings| &mut settings.mcp.enabled,
    );
    let status = match &app.mcp.status {
        Status::Running => format!("Running on {}", config.address()),
        Status::Stopped => "Stopped".to_owned(),
        Status::Failed(error) => format!("Could not start on {}: {error}", config.address()),
    };
    section.row("Status", status, |_, _| {});
    section.row("URL", config.url(), |ui, app| {
        copy_button(ui, app, |app| app.settings.mcp.url());
    });
    let token = if config.token.is_empty() {
        Text::from("Created when you first turn on the server, then kept until you replace it.")
    } else if app.mcp.token_shown {
        Text::from(config.token.clone())
    } else {
        Text::from(MASK)
    };
    section.row("Token", token, token_buttons);
    section
}

/// Show, Copy and Regenerate, the last at the row's end.
fn token_buttons(ui: &mut egui::Ui, app: &mut App) {
    if app.settings.mcp.token.is_empty() {
        return;
    }
    let palette = app.palette;
    if theme::soft_button(ui, &palette, Some(Icon::Refresh), "Regenerate", false).clicked() {
        app.actions.push(Action::Mcp(PageAction::RegenerateToken));
    }
    // Icons alone, so the row keeps clear of the token in a narrow window.
    if theme::icon_button(
        ui,
        Icon::Copy,
        18.0,
        palette.secondary,
        palette.text,
        "Copy",
    )
    .clicked()
    {
        app.actions
            .push(Action::CopyText(app.settings.mcp.token.clone()));
    }
    let shown = app.mcp.token_shown;
    let (icon, label) = if shown {
        (Icon::EyeOff, "Hide")
    } else {
        (Icon::Eye, "Show")
    };
    if theme::icon_button(ui, icon, 18.0, palette.secondary, palette.text, label).clicked() {
        app.actions.push(Action::Mcp(PageAction::ShowToken(!shown)));
    }
}

fn copy_button(ui: &mut egui::Ui, app: &mut App, text: impl FnOnce(&App) -> String) {
    let palette = app.palette;
    if theme::soft_button(ui, &palette, Some(Icon::Copy), "Copy", false).clicked() {
        let text = text(app);
        app.actions.push(Action::CopyText(text));
    }
}

fn client(app: &App) -> Section {
    let mut section = Section::new("Client configuration".into());
    if app.settings.mcp.token.is_empty() {
        section.row(
            "MCP client JSON",
            "Turn on the server to get it.",
            |_, _| {},
        );
        return section;
    }
    section.row(
        "MCP client JSON",
        "Paste it into your agent's MCP settings. The copy includes the token.",
        |ui, app| {
            copy_button(ui, app, |app| {
                let config = &app.settings.mcp;
                config.client_json(&config.token)
            });
        },
    );
    section.block(Vec::new(), |ui, app| {
        let config = &app.settings.mcp;
        let token: &str = if app.mcp.token_shown {
            &config.token
        } else {
            MASK
        };
        theme::paragraph(
            ui,
            config.client_json(token),
            egui::FontId::monospace(12.0),
            app.palette.secondary,
        );
        ui.add_space(10.0);
    });
    section
}

fn tool_list() -> Section {
    let mut section = Section::new("Tools".into());
    for (name, summary) in tools::SUMMARIES {
        section.row(name, summary, |_, _| {});
    }
    section
}

/// The page as it looks with the server running, for demos.
#[cfg(any(test, feature = "demo"))]
pub(crate) fn sample(app: &mut App) {
    app.settings.mcp.enabled = true;
    app.settings.mcp.token = "sample-token-for-the-demo".to_owned();
    app.mcp.status = Status::Running;
    app.page = Page::Mcp;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::AppDirs;
    use crate::settings::Settings;

    /// Everything the page paints at `width`, in a window tall enough for it.
    fn drawn(app: &mut App, width: f32) -> Vec<(String, Rect)> {
        let ctx = egui::Context::default();
        app.attach(&ctx);
        let mut output = egui::FullOutput::default();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 1400.0))),
                ..Default::default()
            };
            output = ctx.run_ui(input, |ui| show(app, ui));
            output.textures_delta.clear();
        }
        fn texts(shape: &egui::Shape, found: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(text) => {
                    found.push((text.galley.text().to_owned(), text.visual_bounding_rect()));
                }
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, found)),
                _ => {}
            }
        }
        let mut found = Vec::new();
        for shape in &output.shapes {
            texts(&shape.shape, &mut found);
        }
        found
    }

    #[test]
    fn the_mcp_page_fits_and_hides_the_token() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, _events) = App::headless(AppDirs::under(root.path()), Settings::default());
        sample(&mut app);
        let token = app.settings.mcp.token.clone();
        for width in [480.0, 1000.0] {
            let painted = drawn(&mut app, width);
            for (name, _) in tools::SUMMARIES {
                assert!(painted.iter().any(|(text, _)| text == name), "{name}");
            }
            assert!(painted.iter().all(|(text, _)| !text.contains(&token)));
            for (text, rect) in &painted {
                assert!(
                    rect.left() >= 0.0 && rect.right() <= width,
                    "{width}: {text:?} at {rect:?}"
                );
            }
        }
        app.mcp.token_shown = true;
        for width in [480.0, 1000.0] {
            let painted = drawn(&mut app, width);
            let (_, rect) = painted.iter().find(|(text, _)| *text == token).unwrap();
            assert!(
                rect.left() >= 0.0 && rect.right() <= width,
                "{width}: {rect:?}"
            );
        }
    }
}
