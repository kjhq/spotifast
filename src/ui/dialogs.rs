//! Modal dialogs: playlist details, confirmations, shortcuts.

use egui::{Align, CornerRadius, Frame, Layout, Margin, Stroke};

use crate::app::App;
use crate::i18n::{Locale, gettext, ngettext};
use crate::model::{Action, Dialog};
use crate::theme;

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(dialog) = app.dialog.clone() else {
        ctx.data_mut(|data| {
            data.remove::<bool>(egui::Id::new(AUTOFOCUSED));
            data.remove::<String>(egui::Id::new(ADD_QUERY));
            data.remove::<super::widgets::PlaylistChecks>(egui::Id::new(ADD_CHECKS));
        });
        return;
    };
    if let Dialog::CoverArt { url, shown, title } = &dialog {
        cover_art(app, ctx, url, shown.as_deref(), title);
        return;
    }
    if super::phone::enabled() && matches!(dialog, Dialog::CreatePlaylist { .. }) {
        phone_create_playlist(app, ctx);
        return;
    }
    if let Dialog::AddToPlaylist { item } = &dialog {
        phone_add_to_playlist(app, ctx, item);
        return;
    }
    let palette = app.palette;
    let locale = app.locale;
    // 420 wide where it fits; on a phone, the screen less a margin each side,
    // or the dialog runs off both edges.
    let margin = if super::phone::enabled() { 20.0 } else { 24.0 };
    let width = 420.0_f32.min(ctx.content_rect().width() - 2.0 * (16.0 + margin));
    let frame = Frame::new()
        .fill(palette.overlay)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(theme::RADIUS + 4))
        .inner_margin(Margin::same(margin as i8))
        .shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 40,
            spread: 0,
            color: palette.shadow,
        });
    if super::phone::enabled() {
        // The status bar dims with the screen under the dialog.
        super::phone::dim_top(ctx);
    }
    let response = egui::Modal::new(egui::Id::new("dialog"))
        .frame(frame)
        .backdrop_color(egui::Color32::from_black_alpha(if palette.dark {
            150
        } else {
            80
        }))
        .show(ctx, |ui| {
            ui.set_width(width);
            match dialog {
                // Drawn by cover_art above.
                Dialog::CoverArt { .. } | Dialog::AddToPlaylist { .. } => {}
                Dialog::PersonalAppIntro => {
                    theme::text(ui, gettext(locale, "Register Spotifast with Spotify"), theme::bold(20.0), palette.text);
                    ui.add_space(12.0);
                    ui.add(egui::Label::new(egui::RichText::new(gettext(locale, "You're on the shared sign-in Spotifast used before. Spotifast no longer offers it, and Spotify can stop accepting it at any time. Register Spotifast so nothing stops your music. It takes about two minutes.")).font(theme::regular(14.0)).color(palette.secondary)).wrap());
                    ui.add_space(10.0);
                    ui.add_space(8.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Register Spotifast"), true).clicked() {
                            app.actions.push(Action::OpenPersonalAppSetup);
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Not now"), false).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::CreatePlaylist { .. } => create_playlist(app, ui),
                Dialog::EditPlaylist { .. } => edit_playlist(app, ui),
                Dialog::ConfirmDeletePlaylist { id, name, owned } => {
                    theme::text(
                        ui,
                        if owned {
                            gettext(locale, "Delete playlist?")
                        } else {
                            gettext(locale, "Remove from Your Library?")
                        },
                        theme::bold(20.0),
                        palette.text,
                    );
                    ui.add_space(8.0);
                    let body = if owned {
                        // Translators: {name} is a playlist name.
                        gettext(locale, "Delete “{name}”? You can recover it from Spotify for 90 days.")
                    } else {
                        // Translators: {name} is a playlist name.
                        gettext(locale, "“{name}” will no longer appear in Your Library.")
                    }
                    .replace("{name}", &name);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(body)
                                .font(theme::regular(14.0))
                                .color(palette.secondary),
                        )
                        .wrap(),
                    );
                    ui.add_space(20.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(
                            ui,
                            &palette,
                            &if owned {
                                gettext(locale, "Delete")
                            } else {
                                gettext(locale, "Remove")
                            },
                            true,
                        )
                        .clicked()
                        {
                            app.actions.push(Action::DeletePlaylist(id.clone()));
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::ConfirmPlaylistDuplicates {
                    playlist_id,
                    playlist_name,
                    items,
                    position,
                    duplicate_uris,
                } => {
                    let multiple = items.len() > 1;
                    theme::text(
                        ui,
                        if multiple {
                            gettext(locale, "Songs already in this playlist")
                        } else {
                            gettext(locale, "Song already in this playlist")
                        },
                        theme::bold(20.0),
                        palette.text,
                    );
                    ui.add_space(8.0);
                    let body = duplicate_message(locale, &playlist_name, &items, &duplicate_uris);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(body)
                                .font(theme::regular(14.0))
                                .color(palette.secondary),
                        )
                        .wrap(),
                    );
                    ui.add_space(20.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Add anyway"), true).clicked() {
                            app.actions.push(Action::ConfirmAddToPlaylist {
                                playlist_id: playlist_id.clone(),
                                playlist_name: playlist_name.clone(),
                                items: items.clone(),
                                position,
                            });
                        }
                        if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::Shortcuts => {
                    theme::text(ui, gettext(locale, "Keyboard shortcuts"), theme::bold(20.0), palette.text);
                    ui.add_space(12.0);
                    // `theme::text` truncates, which in a grid makes each cell
                    // claim almost no width and turns "Ctrl+Shift+A" into
                    // "Ctrl…". A shortcut is unusable when abbreviated, so
                    // these cells are sized to their content.
                    let cell = |ui: &mut egui::Ui, text: &str, font: egui::FontId, color| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(text).font(font).color(color))
                                .extend()
                                .selectable(false),
                        );
                    };
                    // The list is longer than a small screen is tall, so it
                    // scrolls inside the dialog rather than running off the
                    // bottom with the Done button beyond reach.
                    let room = ui.ctx().content_rect().height() - 190.0;
                    crate::autoscroll::show(
                        ui,
                        egui::ScrollArea::vertical()
                        .max_height(room.max(120.0))
                        .auto_shrink([false, true]),
                        egui::Vec2b::new(false, true),
                        |ui| {
                            // Too narrow for two columns, as on a phone with
                            // a keyboard: each description under its keys.
                            if width < 420.0 {
                                for (keys, description) in super::keys::shortcuts(locale) {
                                    cell(ui, &keys, theme::semibold(13.0), palette.text);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(description)
                                                .font(theme::regular(13.5))
                                                .color(palette.secondary),
                                        )
                                        .wrap()
                                        .selectable(false),
                                    );
                                    ui.add_space(6.0);
                                }
                                return;
                            }
                            egui::Grid::new("shortcuts")
                                .num_columns(2)
                                .spacing([24.0, 8.0])
                                .show(ui, |ui| {
                                    for (keys, description) in super::keys::shortcuts(locale) {
                                        cell(ui, &keys, theme::semibold(13.0), palette.text);
                                        cell(
                                            ui,
                                            &description,
                                            theme::regular(13.5),
                                            palette.secondary,
                                        );
                                        ui.end_row();
                                    }
                                });
                        },
                    );
                    ui.add_space(16.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "Done"), true).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
                Dialog::PremiumNeeded => {
                    theme::text(
                        ui,
                        gettext(locale, "This account cannot play music here"),
                        theme::bold(20.0),
                        palette.text,
                    );
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(gettext(
                                locale,
                                "Playback needs Spotify Premium. Free accounts can browse and search, but cannot play music through Spotifast.",
                            ))
                            .font(theme::regular(14.0))
                            .color(palette.secondary),
                        )
                        .wrap(),
                    );
                    ui.add_space(20.0);
                    buttons(ui, |ui| {
                        if theme::pill_button(ui, &palette, &gettext(locale, "OK"), true).clicked() {
                            app.actions.push(Action::CloseDialog);
                        }
                    });
                }
            }
        });
    app.dialog_rect = Some(response.response.rect);
    if response.should_close() {
        app.actions.push(Action::CloseDialog);
    }
}

// Keep button rows content-sized when the shared modal area last held a taller dialog.
fn buttons(ui: &mut egui::Ui, add_buttons: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
        Layout::right_to_left(Align::Center),
        add_buttons,
    );
}

fn duplicate_message(
    locale: Locale,
    playlist_name: &str,
    items: &[crate::api::models::PlayableItem],
    duplicate_uris: &[String],
) -> String {
    let mut seen = std::collections::HashSet::new();
    let names: Vec<&str> = items
        .iter()
        .filter(|item| duplicate_uris.iter().any(|uri| uri == item.uri()))
        .map(crate::api::models::PlayableItem::name)
        .filter(|name| seen.insert(*name))
        .collect();
    let one_item = items.len() == 1;
    let message = match names.as_slice() {
        [] if one_item => {
            // Translators: {playlist} is a playlist name.
            gettext(
                locale,
                "This song is already in “{playlist}”. Add it again?",
            )
        }
        [] => {
            // Translators: {playlist} is a playlist name.
            gettext(
                locale,
                "This song is already in “{playlist}”. Add them anyway?",
            )
        }
        [name] if one_item => {
            // Translators: {name} is a song name and {playlist} a playlist name.
            gettext(locale, "“{name}” is already in “{playlist}”. Add it again?")
                .replace("{name}", name)
                .into()
        }
        [name] => {
            // Translators: {name} is a song name and {playlist} a playlist name.
            gettext(
                locale,
                "“{name}” is already in “{playlist}”. Add them anyway?",
            )
            .replace("{name}", name)
            .into()
        }
        [first, second] => {
            // Translators: {first} and {second} are song names, {playlist} a playlist name.
            gettext(
                locale,
                "“{first}” and “{second}” are already in “{playlist}”. Add them anyway?",
            )
            .replace("{first}", first)
            .replace("{second}", second)
            .into()
        }
        [first, second, rest @ ..] => ngettext(
            locale,
            // Translators: {first} and {second} are song names, {count} is how many more songs are already in the playlist, and {playlist} is a playlist name.
            "“{first}”, “{second}”, and {count} more are already in “{playlist}”. Add them anyway?",
            "“{first}”, “{second}”, and {count} more are already in “{playlist}”. Add them anyway?",
            rest.len() as u32,
        )
        .replace("{first}", first)
        .replace("{second}", second)
        .replace("{count}", &rest.len().to_string())
        .into(),
    };
    message.replace("{playlist}", playlist_name)
}

/// What the phone's "Add to playlist" screen holds while open: the filter
/// and the ticks, dropped when it closes.
const ADD_QUERY: &str = "phone-add-to-playlist-query";
const ADD_CHECKS: &str = "phone-add-to-playlist-checks";

/// Spotify's phone "Add to playlist" screen: Cancel and the title at the
/// top, the playlists to tick (Liked Songs first), and Done at the foot.
/// Nothing changes until Done.
fn phone_add_to_playlist(
    app: &mut App,
    ctx: &egui::Context,
    item: &crate::api::models::PlayableItem,
) {
    let palette = app.palette;
    let locale = app.locale;
    let screen = ctx.content_rect();
    let saved = app.is_saved(item.uri()).unwrap_or(false);
    let checks_id = egui::Id::new(ADD_CHECKS);
    let query_id = egui::Id::new(ADD_QUERY);
    let mut checks = ctx
        .data(|data| data.get_temp::<super::widgets::PlaylistChecks>(checks_id))
        .filter(|checks| checks.uri == item.uri())
        .unwrap_or_else(|| super::widgets::PlaylistChecks::new(app, item).liked_at_open(saved));
    let mut query = ctx
        .data(|data| data.get_temp::<String>(query_id))
        .unwrap_or_default();
    super::phone::set_top_colour(ctx, palette.window);
    let header = 56.0;
    let foot = 88.0;
    let mut cancel = false;
    let mut done = false;
    egui::Modal::new(egui::Id::new("dialog"))
        .frame(Frame::new().fill(palette.window))
        .backdrop_color(palette.window)
        .show(ctx, |ui| {
            ui.set_width(screen.width());
            ui.set_height(screen.height());
            let top = egui::Rect::from_min_size(screen.min, egui::vec2(screen.width(), header));
            let title = ui.painter().layout_no_wrap(
                gettext(locale, "Add to playlist").into_owned(),
                theme::bold(16.0),
                palette.text,
            );
            ui.painter()
                .galley(top.center() - title.size() / 2.0, title, palette.text);
            let cancel_rect = egui::Rect::from_min_size(
                egui::pos2(top.left() + 8.0, top.top()),
                egui::vec2(88.0, header),
            );
            cancel = ui
                .put(
                    cancel_rect,
                    egui::Button::new(
                        egui::RichText::new(gettext(locale, "Cancel"))
                            .font(theme::semibold(15.0))
                            .color(palette.text),
                    )
                    .frame(false),
                )
                .clicked();
            ui.add_space(header);
            let list = egui::Rect::from_min_max(
                egui::pos2(screen.left() + 16.0, top.bottom()),
                egui::pos2(screen.right() - 16.0, screen.bottom() - foot),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        super::widgets::playlist_picker(
                            ui,
                            app,
                            std::slice::from_ref(item),
                            &mut query,
                            Some(&mut checks),
                        );
                        ui.add_space(24.0);
                    });
            });
            let done_rect = egui::Rect::from_center_size(
                egui::pos2(screen.center().x, screen.bottom() - foot / 2.0),
                egui::vec2(120.0, 48.0),
            );
            done = ui
                .scope_builder(
                    egui::UiBuilder::new().max_rect(done_rect).layout(
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    ),
                    |ui| {
                        // Spotify's big green Done.
                        ui.add(
                            egui::Button::new(
                                egui::RichText::new(gettext(locale, "Done"))
                                    .font(theme::bold(16.0))
                                    .color(palette.on_accent),
                            )
                            .fill(palette.accent)
                            .corner_radius(egui::CornerRadius::same(24))
                            .min_size(egui::vec2(120.0, 48.0)),
                        )
                    },
                )
                .inner
                .clicked();
        });
    if done {
        if checks.toggles_liked(app.is_saved(item.uri()).unwrap_or(false)) {
            app.actions.push(Action::ToggleSaved(item.uri().to_owned()));
        }
        let changes = checks.changes(app, item);
        app.actions.extend(changes);
    }
    if done || cancel {
        app.actions.push(Action::CloseDialog);
    }
    ctx.data_mut(|data| {
        data.insert_temp(checks_id, checks);
        data.insert_temp(query_id, query);
    });
}

/// Marks that the open dialog's field has taken focus once.
const AUTOFOCUSED: &str = "dialog-autofocused";

/// Whether a dialog's field should take focus now: whenever nothing has
/// it on a desktop, but on a phone only once per dialog, so Back puts the
/// keyboard away for good instead of the field grabbing it again.
fn wants_focus(ui: &egui::Ui) -> bool {
    if ui.memory(|memory| memory.focused().is_some()) {
        return false;
    }
    if !super::phone::enabled() {
        return true;
    }
    let id = egui::Id::new(AUTOFOCUSED);
    let done = ui
        .ctx()
        .data(|data| data.get_temp::<bool>(id))
        .unwrap_or(false);
    ui.ctx().data_mut(|data| data.insert_temp(id, true));
    !done
}

fn text_field(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    locale: crate::i18n::Locale,
    id: &str,
    text: &mut String,
    hint: &str,
    focus: bool,
) -> egui::Response {
    let response = Frame::new()
        .fill(palette.surface)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            super::widgets::text_edit(
                ui,
                locale,
                crate::ui::widgets::finger_field(
                    egui::TextEdit::singleline(text)
                        .id(egui::Id::new(id))
                        .hint_text(egui::RichText::new(hint).color(palette.dim))
                        .font(theme::regular(14.0))
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY),
                ),
            )
        })
        .inner;
    if focus && wants_focus(ui) {
        response.request_focus();
    }
    response
}

fn create_playlist(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let locale = app.locale;
    let busy = app.playlist_busy;
    let Some(Dialog::CreatePlaylist {
        name,
        public,
        add_uris,
    }) = &mut app.dialog
    else {
        return;
    };
    theme::text(
        ui,
        gettext(locale, "New playlist"),
        theme::bold(20.0),
        palette.text,
    );
    ui.add_space(12.0);
    theme::text(
        ui,
        gettext(locale, "Name"),
        theme::medium(13.0),
        palette.secondary,
    );
    let field = text_field(
        ui,
        &palette,
        locale,
        "playlist-name",
        name,
        &gettext(locale, "My playlist"),
        true,
    );
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        super::widgets::switch(ui, &palette, &gettext(locale, "Public playlist"), public);
        theme::text(
            ui,
            gettext(locale, "Public playlist"),
            theme::regular(14.0),
            palette.text,
        );
    });
    if !add_uris.is_empty() {
        ui.add_space(6.0);
        let count = add_uris.len();
        theme::text(
            ui,
            ngettext(
                locale,
                // Translators: {count} is the number of songs.
                "{count} song will be added.",
                "{count} songs will be added.",
                count as u32,
            )
            .replace("{count}", &count.to_string()),
            theme::regular(13.0),
            palette.secondary,
        );
    }
    ui.add_space(20.0);
    let submit = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let name_value = name.trim().to_string();
    let public_value = *public;
    let uris = add_uris.clone();
    buttons(ui, |ui| {
        if busy {
            theme::spinner(ui, 18.0, palette.accent);
        } else {
            let create = theme::pill_button(ui, &palette, &gettext(locale, "Create"), true)
                .clicked()
                || submit;
            if create && !name_value.is_empty() {
                app.actions.push(Action::CreatePlaylist {
                    name: name_value.clone(),
                    public: public_value,
                    add_uris: uris.clone(),
                });
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        }
    });
}

/// Spotify's phone names a new playlist on a screen of its own: the
/// question in the middle, the name large under it on a line, and Cancel
/// and Create side by side.
fn phone_create_playlist(app: &mut App, ctx: &egui::Context) {
    let palette = app.palette;
    let locale = app.locale;
    let busy = app.playlist_busy;
    let screen = ctx.content_rect();
    let mut create = false;
    let mut cancel = false;
    // Spotify fills in "My playlist #N", the next of the account's own,
    // chosen so a word typed replaces it.
    let user = app.user.as_ref().map(|user| user.id.clone());
    let own = app.library.playlists.get().map_or(0, |playlists| {
        playlists
            .iter()
            .filter(|playlist| playlist.owner.id.is_some() && playlist.owner.id == user)
            .count()
    });
    let suggested = format!("{} #{}", gettext(locale, "My playlist"), own + 1);
    // The status bar continues the screen's grey.
    super::phone::set_top_colour(ctx, palette.surface_hover);
    egui::Modal::new(egui::Id::new("dialog"))
        .frame(Frame::new().fill(palette.window))
        .backdrop_color(palette.window)
        .show(ctx, |ui| {
            ui.set_width(screen.width());
            ui.set_height(screen.height());
            super::widgets::paint_vertical_gradient(
                ui,
                egui::Rect::from_min_size(
                    screen.min,
                    egui::vec2(screen.width(), screen.height() * 0.7),
                ),
                palette.surface_hover,
                palette.window,
            );
            // It scrolls: with the keyboard up the page can be shorter than
            // the form, and Create and Cancel must stay in reach.
            let mut area = egui::ScrollArea::vertical()
                .id_salt("phone-create-playlist")
                .auto_shrink([false, false]);
            if super::phone::enabled() {
                area = area.scroll_source(super::touch::vertical_source(ui.ctx()));
            }
            area.show(ui, |ui| {
                let Some(Dialog::CreatePlaylist {
                    name,
                    public,
                    add_uris,
                }) = &mut app.dialog
                else {
                    return;
                };
                let side = 24.0;
                let inner = screen.width() - 2.0 * side;
                // The space above shrinks before the form has to scroll.
                ui.add_space((screen.height() * 0.26).min((screen.height() - 340.0).max(16.0)));
                ui.vertical_centered(|ui| {
                    ui.set_width(inner);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(gettext(locale, "Give your playlist a name"))
                                .font(theme::bold(22.0))
                                .color(palette.text),
                        )
                        .wrap(),
                    );
                });
                ui.add_space(28.0);
                let field = ui
                    .horizontal(|ui| {
                        ui.add_space(side);
                        super::widgets::text_edit(
                            ui,
                            locale,
                            egui::TextEdit::singleline(name)
                                .id(egui::Id::new("playlist-name"))
                                .hint_text(
                                    egui::RichText::new(gettext(locale, "My playlist"))
                                        .font(theme::bold(30.0))
                                        .color(palette.dim),
                                )
                                .font(theme::bold(30.0))
                                .horizontal_align(egui::Align::Center)
                                .frame(Frame::NONE)
                                .desired_width(inner),
                        )
                    })
                    .inner;
                if wants_focus(ui) {
                    if name.is_empty() {
                        name.clone_from(&suggested);
                        let id = egui::Id::new("playlist-name");
                        let mut state =
                            egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(name.chars().count()),
                            )));
                        state.store(ui.ctx(), id);
                    }
                    field.request_focus();
                }
                ui.painter().hline(
                    screen.left() + side..=screen.right() - side,
                    field.rect.bottom() + 6.0,
                    egui::Stroke::new(1.0, palette.secondary),
                );
                ui.add_space(24.0);
                // The switch and its words, centred together.
                let label = gettext(locale, "Public playlist");
                let words = ui
                    .painter()
                    .layout_no_wrap(label.to_string(), theme::regular(14.0), palette.text)
                    .size()
                    .x;
                ui.horizontal(|ui| {
                    ui.add_space(((screen.width() - words - 52.0) / 2.0).max(side));
                    super::widgets::switch(ui, &palette, &label, public);
                    theme::text(ui, label.as_ref(), theme::regular(14.0), palette.text);
                });
                if !add_uris.is_empty() {
                    ui.add_space(8.0);
                    let count = add_uris.len();
                    ui.vertical_centered(|ui| {
                        theme::text(
                            ui,
                            ngettext(
                                locale,
                                // Translators: {count} is the number of songs.
                                "{count} song will be added.",
                                "{count} songs will be added.",
                                count as u32,
                            )
                            .replace("{count}", &count.to_string()),
                            theme::regular(13.0),
                            palette.secondary,
                        );
                    });
                }
                ui.add_space(32.0);
                create =
                    field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if busy {
                    ui.vertical_centered(|ui| theme::spinner(ui, 22.0, palette.accent));
                    return;
                }
                // Held to one row: a layout in a column fills the height left.
                ui.allocate_ui(egui::vec2(screen.width(), 44.0), |ui| {
                    ui.columns(2, |columns| {
                        columns[0].with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add_space(6.0);
                                cancel = theme::pill_button(
                                    ui,
                                    &palette,
                                    &gettext(locale, "Cancel"),
                                    false,
                                )
                                .clicked();
                            },
                        );
                        columns[1].with_layout(
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add_space(6.0);
                                create |= theme::pill_button(
                                    ui,
                                    &palette,
                                    &gettext(locale, "Create"),
                                    true,
                                )
                                .clicked();
                            },
                        );
                    });
                });
            });
        });
    if cancel {
        app.actions.push(Action::CloseDialog);
    }
    if create
        && !busy
        && let Some(Dialog::CreatePlaylist {
            name,
            public,
            add_uris,
        }) = &app.dialog
        && !name.trim().is_empty()
    {
        app.actions.push(Action::CreatePlaylist {
            name: name.trim().to_string(),
            public: *public,
            add_uris: add_uris.clone(),
        });
    }
}

fn edit_playlist(app: &mut App, ui: &mut egui::Ui) {
    let existing_image = if let Some(Dialog::EditPlaylist { id, .. }) = &app.dialog {
        app.library
            .playlists
            .get()
            .and_then(|playlists| playlists.iter().find(|playlist| &playlist.id == id))
            .and_then(|playlist| crate::api::models::pick_image(&playlist.images, 100))
            .map(str::to_owned)
    } else {
        None
    };
    let palette = app.palette;
    let locale = app.locale;
    let busy = app.playlist_busy;
    let Some(Dialog::EditPlaylist {
        cover,
        id,
        name,
        description,
        public,
    }) = &mut app.dialog
    else {
        return;
    };
    theme::text(
        ui,
        gettext(locale, "Edit details"),
        theme::bold(20.0),
        palette.text,
    );
    ui.add_space(12.0);
    egui::ScrollArea::vertical()
        .max_height((ui.ctx().content_rect().height() - 210.0).max(100.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if let Some(selected) = &cover.selection {
                    ui.ctx()
                        .include_bytes(selected.uri.clone(), selected.jpeg.clone());
                    ui.add(
                        egui::Image::new(selected.uri.clone())
                            .texture_options(crate::images::COVER_TEXTURE)
                            .fit_to_exact_size(egui::vec2(72.0, 72.0))
                            .alt_text(gettext(locale, "Selected playlist cover")),
                    );
                } else if let Some(url) = &existing_image {
                    ui.add(
                        egui::Image::new(url)
                            .texture_options(crate::images::COVER_TEXTURE)
                            .fit_to_exact_size(egui::vec2(72.0, 72.0))
                            .alt_text(gettext(locale, "Current playlist cover")),
                    );
                }
                ui.vertical(|ui| {
                    if cover.request.is_some() || cover.uploading.is_some() {
                        theme::spinner(ui, 18.0, palette.accent);
                        theme::text(
                            ui,
                            if cover.uploading.is_some() {
                                gettext(locale, "Uploading cover…")
                            } else {
                                gettext(locale, "Choosing cover…")
                            },
                            theme::regular(13.0),
                            palette.secondary,
                        );
                    } else {
                        // Android has no image picker here yet; the button
                        // would do nothing.
                        if !cfg!(target_os = "android")
                            && theme::pill_button(
                                ui,
                                &palette,
                                &gettext(locale, "Change cover"),
                                false,
                            )
                            .clicked()
                        {
                            app.actions.push(Action::ChoosePlaylistCover(id.clone()));
                        }
                        if cover.selection.is_some()
                            && theme::pill_button(
                                ui,
                                &palette,
                                &gettext(locale, "Upload cover"),
                                true,
                            )
                            .clicked()
                        {
                            app.actions.push(Action::UploadPlaylistCover(id.clone()));
                        }
                    }
                });
            });
            if let Some(error) = &cover.error {
                ui.add(egui::Label::new(egui::RichText::new(error).color(palette.text)).wrap());
            }
            ui.add_space(10.0);
            theme::text(
                ui,
                gettext(locale, "Name"),
                theme::medium(13.0),
                palette.secondary,
            );
            text_field(
                ui,
                &palette,
                locale,
                "edit-name",
                name,
                &gettext(locale, "Playlist name"),
                true,
            );
            ui.add_space(10.0);
            theme::text(
                ui,
                gettext(locale, "Description"),
                theme::medium(13.0),
                palette.secondary,
            );
            Frame::new()
                .fill(palette.surface)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    super::widgets::text_edit(
                        ui,
                        locale,
                        egui::TextEdit::multiline(description)
                            .id(egui::Id::new("edit-description"))
                            .hint_text(
                                egui::RichText::new(gettext(locale, "Optional description"))
                                    .color(palette.dim),
                            )
                            .font(theme::regular(14.0))
                            .frame(egui::Frame::NONE)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                // Unknown shows as off; only a change of the switch is sent, so
                // a playlist nothing has described keeps whatever it was.
                let mut shown = public.unwrap_or(false);
                if super::widgets::switch(
                    ui,
                    &palette,
                    &gettext(locale, "Public playlist"),
                    &mut shown,
                )
                .changed()
                {
                    *public = Some(shown);
                }
                theme::text(
                    ui,
                    gettext(locale, "Public playlist"),
                    theme::regular(14.0),
                    palette.text,
                );
            });
        });
    ui.add_space(20.0);
    let id = id.clone();
    let busy = busy || cover.uploading.is_some() || cover.request.is_some();
    let name_value = name.trim().to_string();
    let description_value = description.trim().to_string();
    let public_value = *public;
    buttons(ui, |ui| {
        if busy {
            theme::spinner(ui, 18.0, palette.accent);
        } else {
            if theme::pill_button(ui, &palette, &gettext(locale, "Save"), true).clicked()
                && !name_value.is_empty()
            {
                app.actions.push(Action::UpdatePlaylist {
                    id: id.clone(),
                    name: name_value.clone(),
                    description: description_value.clone(),
                    public: public_value,
                });
            }
            if theme::pill_button(ui, &palette, &gettext(locale, "Cancel"), false).clicked() {
                app.actions.push(Action::CloseDialog);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::duplicate_message;
    use crate::api::models::{PlayableItem, Track};
    use crate::i18n::Locale;

    fn song(uri: &str, name: &str) -> PlayableItem {
        PlayableItem::Track(Track {
            uri: uri.into(),
            name: name.into(),
            ..Default::default()
        })
    }

    #[test]
    fn duplicate_dialog_names_the_song() {
        let items = vec![song("spotify:track:honey", "Honey")];
        let message = duplicate_message(
            Locale::English,
            "The best music ever",
            &items,
            &["spotify:track:honey".into()],
        );

        assert_eq!(
            message,
            "“Honey” is already in “The best music ever”. Add it again?"
        );
    }

    #[test]
    fn duplicate_dialog_names_only_the_duplicates_in_a_selection() {
        let items = vec![
            song("spotify:track:honey", "Honey"),
            song("spotify:track:new", "New song"),
        ];
        let message = duplicate_message(
            Locale::English,
            "The best music ever",
            &items,
            &["spotify:track:honey".into()],
        );

        assert_eq!(
            message,
            "“Honey” is already in “The best music ever”. Add them anyway?"
        );
    }
}

/// A page's header cover, as large as the window allows, over the dimmed
/// page. A click anywhere, on the cover or around it, or Esc closes it.
fn cover_art(app: &mut App, ctx: &egui::Context, url: &str, shown: Option<&str>, title: &str) {
    let palette = app.palette;
    let side = cover_art_side(ctx.content_rect().size());
    let response = egui::Modal::new(egui::Id::new("cover-art"))
        .frame(Frame::new().shadow(egui::epaint::Shadow {
            offset: [0, 10],
            blur: 40,
            spread: 0,
            color: palette.shadow,
        }))
        .backdrop_color(egui::Color32::from_black_alpha(if palette.dark {
            190
        } else {
            150
        }))
        .show(ctx, |ui| {
            let (rect, cover) =
                ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
            cover.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, title));
            super::widgets::paint_cover_with_thumbnail(
                ui,
                &palette,
                super::widgets::CoverSources {
                    requested: Some(url),
                    previous: shown,
                    ..Default::default()
                },
                rect,
                8.0,
                theme::Icon::Music,
                Some(app.backend.art()),
            );
            cover.clicked()
        });
    app.dialog_rect = Some(response.response.rect);
    if response.inner || response.should_close() {
        app.actions.push(Action::CloseDialog);
    }
}

/// The enlarged cover's side: as much of the window as leaves a margin
/// around it, and no larger than Spotify's largest artwork, 640 pixels wide.
fn cover_art_side(window: egui::Vec2) -> f32 {
    (window.x.min(window.y) - 96.0).clamp(120.0, 640.0)
}

#[cfg(test)]
mod cover_art_tests {
    use super::cover_art_side;

    #[test]
    fn the_enlarged_cover_fits_the_window_up_to_spotifys_largest_artwork() {
        assert_eq!(cover_art_side(egui::vec2(1240.0, 800.0)), 640.0);
        assert_eq!(cover_art_side(egui::vec2(760.0, 620.0)), 524.0);
        assert_eq!(cover_art_side(egui::vec2(100.0, 100.0)), 120.0);
    }
}
