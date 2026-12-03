//! The Search page.

use super::widgets::PhoneSheet as _;
use std::sync::Arc;

use egui::{Align, CornerRadius, Layout, Rect, Sense, Vec2, pos2, vec2};

use crate::api::models::{Artist, ArtistRef, PlayableItem, SearchResults, pick_image};
use crate::app::App;
use crate::i18n::gettext;
use crate::model::{Action, Loadable, Page, RowContext, SearchFilter};
use crate::theme::{self, Icon};

use super::phone;
use super::widgets::{self, TrackRow};

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    if app.search.committed.is_empty() && app.search.typed_at.is_none() {
        recent(app, ui);
        return;
    }
    ui.data_mut(|data| data.remove::<bool>(egui::Id::new(super::SEARCH_RECENTS_ID)));
    ui.add_space(4.0);
    let labels: Vec<_> = SearchFilter::ALL
        .iter()
        .map(|f| (*f, f.label(app.locale)))
        .collect();
    let options: Vec<(SearchFilter, &str)> = labels
        .iter()
        .map(|(filter, label)| (*filter, label.as_ref()))
        .collect();
    if let Some(filter) = widgets::chips(ui, &palette, &options, app.search.filter) {
        app.actions.push(Action::SetSearchFilter(filter));
    }
    ui.add_space(12.0);
    let pending = app.search.catalogue_pending || app.search.playlists_pending;
    if pending {
        widgets::loading_row(ui, &palette, app.locale);
    }
    if let Some(error) = app.search.error.clone() {
        widgets::error_row(ui, app, &error, None);
    }
    let results = match &app.search.results {
        Loadable::Loaded(results) => results.clone(),
        Loadable::Loading | Loadable::NotLoaded => {
            if !pending {
                widgets::skeleton_rows(ui, &palette, app.locale, 6);
            }
            return;
        }
        Loadable::Failed(error) => {
            let error = error.clone();
            if app.search.error.is_none() {
                widgets::error_row(ui, app, &error, None);
            }
            return;
        }
    };
    if results.is_empty() && (pending || app.search.error.is_some()) {
        return;
    }
    if results.is_empty() {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Search,
            // Translators: {query} is the text the user searched for.
            &gettext(app.locale, "No results for “{query}”")
                .replace("{query}", &app.search.committed),
            &gettext(app.locale, "Check the spelling, or try fewer words."),
        );
        return;
    }
    match app.search.filter {
        SearchFilter::All => all(app, ui, &results),
        SearchFilter::Songs => songs(app, ui, &results, usize::MAX),
        SearchFilter::Artists => artists_grid(app, ui, &results),
        SearchFilter::Albums => albums_grid(app, ui, &results),
        SearchFilter::Playlists => playlists_grid(app, ui, &results),
        SearchFilter::Podcasts => shows_grid(app, ui, &results),
        SearchFilter::Episodes => episodes(app, ui, &results, usize::MAX),
    }
}

fn recent(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.add_space(6.0);
    // Spotify's phone app opens Search on its category tiles and keeps
    // recent searches for while the box is focused.
    // The recents stay once the box is focused, as Spotify's do: a tap on
    // one takes the focus from the box before it lands, and a scroll hides
    // the keyboard. Back goes to the tiles.
    let recents_id = egui::Id::new(super::SEARCH_RECENTS_ID);
    let typing = ui.memory(|memory| memory.has_focus(egui::Id::new("global-search")))
        || ui.data(|data| data.get_temp::<bool>(recents_id).unwrap_or(false));
    if phone::enabled() && typing {
        ui.data_mut(|data| data.insert_temp(recents_id, true));
    }
    if phone::enabled() && !typing && app.search.categories.get().is_some_and(|c| !c.is_empty()) {
        browse_all(app, ui);
        return;
    }
    if !app.network_reachable && app.settings.search_history.is_empty() {
        widgets::empty_state(
            ui,
            &palette,
            Icon::WifiOff,
            &gettext(app.locale, "You're offline"),
            &gettext(
                app.locale,
                "Connect to the internet to search songs, artists, and playlists.",
            ),
        );
        return;
    }
    if app.settings.search_history.is_empty() {
        widgets::empty_state(
            ui,
            &palette,
            Icon::Search,
            &gettext(app.locale, "Search Spotify"),
            &gettext(
                app.locale,
                "Find songs, artists, albums, playlists, and podcasts.",
            ),
        );
        return;
    }
    theme::section_title(ui, &palette, &gettext(app.locale, "Recent searches"));
    ui.add_space(6.0);
    let history = app.settings.search_history.clone();
    if phone::enabled() {
        recent_rows(app, ui, &history);
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for query in &history {
            let (response, forget) = theme::soft_button_dismiss(ui, &palette, Icon::Clock, query);
            if forget {
                app.actions.push(Action::ForgetSearch(query.clone()));
            } else if response.clicked() {
                app.actions.push(Action::Search(query.clone()));
            }
        }
    });
    if !phone::enabled() && app.search.categories.get().is_some_and(|c| !c.is_empty()) {
        ui.add_space(24.0);
        browse_all(app, ui);
    }
}

/// Recent searches as Spotify's phone app lists them: a row each, with a
/// cross to forget it, and a button under them to forget them all.
fn recent_rows(app: &mut App, ui: &mut egui::Ui, history: &[String]) {
    let palette = app.palette;
    let width = ui.available_width();
    for query in history {
        let (row, response) = ui.allocate_exact_size(vec2(width, 60.0), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, query));
        let forget = Rect::from_min_size(
            egui::pos2(row.right() - 44.0, row.top()),
            vec2(44.0, row.height()),
        );
        let cross = ui.interact(
            forget,
            ui.id().with(("forget-search", query)),
            egui::Sense::click(),
        );
        cross.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                // Translators: {query} is a past search.
                gettext(app.locale, "Remove “{query}”").replace("{query}", query),
            )
        });
        if ui.is_rect_visible(row) {
            if response.is_pointer_button_down_on() && !cross.is_pointer_button_down_on() {
                ui.painter().rect_filled(row, 4.0, palette.surface_hover);
            }
            let thumb = Rect::from_min_size(
                egui::pos2(row.left(), row.center().y - 24.0),
                vec2(48.0, 48.0),
            );
            ui.painter().rect_filled(thumb, 4.0, palette.surface);
            theme::paint_icon(ui, Icon::Search, thumb.shrink(14.0), 20.0, palette.dim);
            crate::bidi::paint_line_elided(
                ui.painter(),
                thumb.right() + 12.0,
                forget.left() - 4.0,
                row.center().y,
                query,
                theme::medium(15.0),
                palette.text,
            );
            theme::paint_icon(
                ui,
                Icon::X,
                Rect::from_center_size(forget.center(), vec2(18.0, 18.0)),
                18.0,
                palette.dim,
            );
        }
        if cross.clicked() {
            app.actions.push(Action::ForgetSearch(query.clone()));
        } else if response.clicked() {
            app.actions.push(Action::Search(query.clone()));
        }
    }
    ui.add_space(16.0);
    ui.vertical_centered(|ui| {
        if theme::pill_button(
            ui,
            &palette,
            &gettext(app.locale, "Clear recent searches"),
            false,
        )
        .clicked()
        {
            app.actions.push(Action::ClearSearchHistory);
        }
    });
}

/// Spotify's tile colours. Tiles take them in turn, so no two neighbours
/// share one and a category keeps its colour while Spotify's order holds.
const TILE_COLOURS: [egui::Color32; 12] = [
    egui::Color32::from_rgb(0xe1, 0x11, 0x8c),
    egui::Color32::from_rgb(0x00, 0x64, 0x50),
    egui::Color32::from_rgb(0x1e, 0x32, 0x64),
    egui::Color32::from_rgb(0x84, 0x00, 0xe7),
    egui::Color32::from_rgb(0x47, 0x7d, 0x95),
    egui::Color32::from_rgb(0xe8, 0x11, 0x5b),
    egui::Color32::from_rgb(0xba, 0x5d, 0x07),
    egui::Color32::from_rgb(0x8d, 0x67, 0xab),
    egui::Color32::from_rgb(0x14, 0x8a, 0x08),
    egui::Color32::from_rgb(0x0d, 0x73, 0xec),
    egui::Color32::from_rgb(0xaf, 0x28, 0x96),
    egui::Color32::from_rgb(0x7d, 0x4b, 0x32),
];

/// The "Browse all" grid: one coloured tile per category, its name at the
/// top left and its art tilted into the bottom right corner. A tile searches
/// for the category's playlists.
pub(super) fn browse_all(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let Some(categories) = app.search.categories.get().cloned() else {
        return;
    };
    if phone::enabled() {
        // Spotify's phone app sets the tiles straight under the search box.
        ui.add_space(6.0);
    } else {
        theme::section_title(ui, &palette, &gettext(app.locale, "Browse all"));
        ui.add_space(12.0);
    }
    let gap = 16.0;
    let width = ui.available_width();
    let columns = if phone::enabled() {
        2
    } else {
        ((width + gap) / (200.0 + gap)).floor().max(2.0) as usize
    };
    let tile_width = ((width - gap * (columns - 1) as f32) / columns as f32).floor();
    let tile_height = if phone::enabled() {
        (tile_width * 0.43).round()
    } else {
        (tile_width * 0.56).round()
    };
    for (row_index, row) in categories.chunks(columns).enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (column, category) in row.iter().enumerate() {
                let fill = TILE_COLOURS[(row_index * columns + column) % TILE_COLOURS.len()];
                let (rect, response) =
                    ui.allocate_exact_size(vec2(tile_width, tile_height), egui::Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &category.name)
                });
                if ui.is_rect_visible(rect) {
                    paint_tile(
                        ui,
                        category,
                        fill,
                        rect,
                        response.hovered(),
                        app.backend.art(),
                    );
                }
                if response.clicked() {
                    app.actions
                        .push(Action::SetSearchFilter(SearchFilter::Playlists));
                    app.actions.push(Action::Search(category.name.clone()));
                }
            }
        });
        ui.add_space(gap - ui.spacing().item_spacing.y);
    }
}

fn paint_tile(
    ui: &mut egui::Ui,
    category: &crate::api::models::Category,
    mut fill: egui::Color32,
    rect: egui::Rect,
    hovered: bool,
    art: &crate::images::ArtLoader,
) {
    if hovered {
        fill = fill.gamma_multiply(0.9);
    }
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(6), fill);
    let mut clip = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    clip.set_clip_rect(rect.intersect(ui.clip_rect()));
    if let Some(icon) = category.icons.first() {
        let side = (rect.height() * 0.82).round();
        let tilted = egui::Rect::from_center_size(
            egui::pos2(rect.right() - side * 0.3, rect.bottom() - side * 0.28),
            vec2(side, side),
        );
        widgets::paint_tilted_cover(&clip, &icon.url, tilted, 25f32.to_radians(), Some(art));
    }
    let text_width = rect.width() * 0.62;
    let galley = clip.painter().layout(
        category.name.clone(),
        theme::bold(16.0),
        egui::Color32::WHITE,
        text_width,
    );
    clip.painter()
        .galley(rect.min + vec2(12.0, 10.0), galley, egui::Color32::WHITE);
}

fn all(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let locale = app.locale;
    let query = app.search.committed.to_lowercase();
    let top_artist = results
        .artists
        .as_ref()
        .and_then(|page| page.items.first())
        .filter(|artist| {
            artist.name.to_lowercase() == query
                || results.tracks.as_ref().is_none_or(|t| t.items.is_empty())
        });
    let top_art = app.art_px(TOP_RESULT_ART);
    let wide = ui.available_width() > 720.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 24.0;
        let top_width = if wide {
            (ui.available_width() * 0.36).clamp(240.0, 380.0)
        } else {
            ui.available_width()
        };
        ui.vertical(|ui| {
            ui.set_width(top_width);
            // A phone's results are one list, its best match first, as
            // Spotify's are; the card is for wider windows.
            if !super::phone::enabled() {
                theme::section_title(ui, &palette, &gettext(locale, "Top result"));
                ui.add_space(4.0);
            }
            if let Some(artist) = top_artist {
                top_result(
                    app,
                    ui,
                    pick_image(&artist.images, top_art),
                    &artist.name,
                    TopResultSubtitle::Text(&gettext(locale, "Artist")),
                    true,
                    Some(artist.uri.clone()),
                    Page::Artist(artist.id.clone()),
                    |ui, app| {
                        widgets::context_menu_items(ui, app, &artist.uri, &artist.name, None);
                    },
                );
            } else if let Some(track) = results.tracks.as_ref().and_then(|page| page.items.first())
            {
                let page = track
                    .album
                    .as_ref()
                    .map(|album| Page::Album(album.id.clone()))
                    .unwrap_or(Page::Search);
                top_result(
                    app,
                    ui,
                    track.image(top_art),
                    &track.name,
                    TopResultSubtitle::SongArtists(&track.artists),
                    false,
                    Some(track.uri.clone()),
                    page,
                    |ui, app| {
                        widgets::item_menu(
                            ui,
                            app,
                            &PlayableItem::Track(track.clone()),
                            None,
                            None,
                        );
                    },
                );
            } else if let Some(album) = results.albums.as_ref().and_then(|page| page.items.first())
            {
                top_result(
                    app,
                    ui,
                    pick_image(&album.images, top_art),
                    &album.name,
                    TopResultSubtitle::Text(
                        // Translators: {artists} is the album's artist names.
                        &gettext(locale, "Album • {artists}").replace(
                            "{artists}",
                            &crate::api::models::join_names(
                                album.artists.iter().map(|a| a.name.as_str()),
                            ),
                        ),
                    ),
                    false,
                    Some(album.uri.clone()),
                    Page::Album(album.id.clone()),
                    |ui, app| {
                        widgets::context_menu_items(ui, app, &album.uri, &album.name, None);
                    },
                );
            } else if let Some(playlist) = results
                .playlists
                .as_ref()
                .and_then(|page| page.items.first())
            {
                top_result(
                    app,
                    ui,
                    pick_image(&playlist.images, top_art),
                    &playlist.name,
                    TopResultSubtitle::Text(
                        // Translators: {owner} is the name of the playlist's owner.
                        &gettext(locale, "Playlist • {owner}")
                            .replace("{owner}", playlist.owner_name()),
                    ),
                    false,
                    Some(playlist.uri.clone()),
                    Page::Playlist(playlist.id.clone()),
                    |ui, app| {
                        let owned = app.user_id().is_some_and(|id| playlist.owned_by(id));
                        widgets::context_menu_items(
                            ui,
                            app,
                            &playlist.uri,
                            &playlist.name,
                            owned.then_some(playlist),
                        );
                    },
                );
            } else if let Some(show) = results.shows.as_ref().and_then(|page| page.items.first()) {
                top_result(
                    app,
                    ui,
                    pick_image(&show.images, top_art),
                    &show.name,
                    TopResultSubtitle::Text(
                        // Translators: {publisher} is the podcast's publisher.
                        &gettext(locale, "Podcast • {publisher}")
                            .replace("{publisher}", &show.publisher),
                    ),
                    false,
                    Some(show.uri.clone()),
                    Page::Show(show.id.clone()),
                    |ui, app| {
                        widgets::context_menu_items(ui, app, &show.uri, &show.name, None);
                    },
                );
            }
        });
        if wide {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                songs(app, ui, results, 4);
            });
        }
    });
    if !wide {
        ui.add_space(12.0);
        songs(app, ui, results, 4);
    }
    ui.add_space(8.0);
    shelf_artists(app, ui, results);
    shelf_albums(app, ui, results);
    shelf_playlists(app, ui, results);
    shelf_shows(app, ui, results);
    if results
        .episodes
        .as_ref()
        .is_some_and(|page| !page.items.is_empty())
    {
        theme::section_title(ui, &palette, &gettext(locale, "Episodes"));
        ui.add_space(4.0);
        episodes(app, ui, results, 4);
    }
}

enum TopResultSubtitle<'a> {
    Text(&'a str),
    SongArtists(&'a [ArtistRef]),
}

/// The top result's cover size.
const TOP_RESULT_ART: f32 = 96.0;

#[allow(clippy::too_many_arguments)]
fn top_result(
    app: &mut App,
    ui: &mut egui::Ui,
    image: Option<&str>,
    title: &str,
    subtitle: TopResultSubtitle<'_>,
    round: bool,
    play_uri: Option<String>,
    page: Page,
    menu: impl FnOnce(&mut egui::Ui, &mut App),
) {
    if super::phone::enabled() {
        phone_result_row(
            app, ui, image, title, subtitle, round, play_uri, page, true, menu,
        );
        return;
    }
    let palette = app.palette;
    let mut subtitle_clicked = false;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 232.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    if ui.is_rect_visible(rect) {
        let hovered = ui.rect_contains_pointer(rect);
        let fill = if hovered {
            palette.surface_hover
        } else {
            palette.surface
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
        let image_rect =
            Rect::from_min_size(rect.min + vec2(20.0, 20.0), Vec2::splat(TOP_RESULT_ART));
        widgets::paint_shadow(ui, &palette, image_rect, if round { 48.0 } else { 6.0 });
        widgets::paint_cover(
            ui,
            &palette,
            image,
            image_rect,
            if round { 48.0 } else { 6.0 },
            if round { Icon::User } else { Icon::Music },
            Some(app.backend.art()),
        );
        let text_clip = Rect::from_min_max(
            pos2(rect.left() + 20.0, image_rect.bottom() + 12.0),
            pos2(rect.right() - 20.0, rect.bottom()),
        );
        let painter = ui.painter().with_clip_rect(text_clip);
        crate::bidi::paint_line(
            &painter,
            text_clip.left(),
            text_clip.right(),
            text_clip.top() + 16.0,
            title,
            theme::bold(26.0),
            palette.text,
        );
        match subtitle {
            TopResultSubtitle::SongArtists(artists) => {
                let subtitle_rect = Rect::from_min_max(
                    pos2(text_clip.left(), text_clip.top() + 36.0),
                    pos2(text_clip.right(), text_clip.top() + 56.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(subtitle_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                child.set_clip_rect(subtitle_rect.intersect(ui.clip_rect()));
                child.spacing_mut().item_spacing.x = 0.0;
                theme::text(
                    &mut child,
                    // Translators: Precedes the song's artist names, which follow as links.
                    gettext(app.locale, "Song • ").as_ref(),
                    theme::regular(13.5),
                    palette.secondary,
                );
                subtitle_clicked = widgets::artist_links(
                    &mut child,
                    app,
                    artists,
                    theme::regular(13.5),
                    palette.secondary,
                );
            }
            TopResultSubtitle::Text(subtitle) => {
                crate::bidi::paint_line(
                    &painter,
                    text_clip.left(),
                    text_clip.right(),
                    text_clip.top() + 46.0,
                    subtitle,
                    theme::regular(13.5),
                    palette.secondary,
                );
            }
        }
        if hovered && let Some(uri) = &play_uri {
            let button = Rect::from_center_size(
                pos2(rect.right() - 44.0, rect.bottom() - 44.0),
                Vec2::splat(48.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(button)
                    .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
            );
            if theme::circle_button(
                &mut child,
                Icon::PlayFilled,
                48.0,
                palette.accent,
                palette.accent_hover,
                palette.on_accent,
                &gettext(app.locale, "Play"),
            )
            .clicked()
            {
                if uri.starts_with("spotify:track:") {
                    app.actions.push(Action::PlayUris {
                        uris: vec![uri.clone()],
                        index: 0,
                    });
                } else {
                    app.actions.push(Action::PlayContext {
                        uri: uri.clone(),
                        offset_uri: None,
                        offset_index: None,
                    });
                }
            }
        }
    }
    if response.clicked() && !subtitle_clicked && page != Page::Search {
        app.actions.push(Action::Open(page));
    }
    egui::Popup::context_menu(&response)
        .frame(widgets::menu_frame(&palette))
        .phone_sheet(&palette)
        .show_sheet(|ui| menu(ui, app));
}

/// A result as a row on a phone, as Spotify lists them; the best match,
/// `top`, is the first and a little larger. A song plays at a tap;
/// anything else opens.
#[allow(clippy::too_many_arguments)]
fn phone_result_row(
    app: &mut App,
    ui: &mut egui::Ui,
    image: Option<&str>,
    title: &str,
    subtitle: TopResultSubtitle<'_>,
    round: bool,
    play_uri: Option<String>,
    page: Page,
    top: bool,
    menu: impl FnOnce(&mut egui::Ui, &mut App),
) {
    let (art_size, height, title_size, subtitle_size) = if top {
        (64.0, 80.0, 17.0, 14.0)
    } else {
        (56.0, 68.0, 16.0, 13.5)
    };
    let palette = app.palette;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    if ui.is_rect_visible(rect) {
        if response.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), palette.surface_hover);
        }
        let art = Rect::from_min_size(
            pos2(rect.left(), rect.center().y - art_size / 2.0),
            Vec2::splat(art_size),
        );
        widgets::paint_cover(
            ui,
            &palette,
            image,
            art,
            if round { art_size / 2.0 } else { 4.0 },
            if round { Icon::User } else { Icon::Music },
            Some(app.backend.art()),
        );
        let left = art.right() + 14.0;
        // Clipped to the text's column, cut with an ellipsis: a long
        // right-to-left title must not run left over the cover.
        let painter = ui
            .painter()
            .with_clip_rect(rect.with_min_x(left).intersect(ui.clip_rect()));
        let subtitle = match subtitle {
            TopResultSubtitle::Text(text) => text.to_owned(),
            TopResultSubtitle::SongArtists(artists) => format!(
                "{}{}",
                gettext(app.locale, "Song • "),
                crate::api::models::join_names(artists.iter().map(|artist| artist.name.as_str()))
            ),
        };
        let is_current = play_uri
            .as_deref()
            .is_some_and(|uri| app.now_playing().is_some_and(|now| now.uri == uri));
        crate::bidi::paint_line_elided(
            &painter,
            left,
            rect.right(),
            rect.center().y - 10.0,
            title,
            theme::semibold(title_size),
            if is_current {
                palette.accent
            } else {
                palette.text
            },
        );
        crate::bidi::paint_line_elided(
            &painter,
            left,
            rect.right(),
            rect.center().y + 12.0,
            &subtitle,
            theme::regular(subtitle_size),
            palette.secondary,
        );
    }
    if response.clicked() {
        match play_uri {
            Some(uri) if uri.starts_with("spotify:track:") => {
                app.actions.push(Action::PlayUris {
                    uris: vec![uri],
                    index: 0,
                });
            }
            _ if page != Page::Search => app.actions.push(Action::Open(page)),
            _ => {}
        }
    }
    egui::Popup::context_menu(&response)
        .frame(widgets::menu_frame(&palette))
        .phone_sheet(&palette)
        .show_sheet(|ui| menu(ui, app));
    if top {
        ui.add_space(8.0);
    }
}

fn songs(app: &mut App, ui: &mut egui::Ui, results: &SearchResults, limit: usize) {
    let palette = app.palette;
    let Some(page) = &results.tracks else {
        return;
    };
    if page.items.is_empty() {
        return;
    }
    theme::section_title(ui, &palette, &gettext(app.locale, "Songs"));
    ui.add_space(4.0);
    let items: Vec<PlayableItem> = page
        .items
        .iter()
        .cloned()
        .map(PlayableItem::Track)
        .collect();
    for (index, item) in items.iter().take(limit).enumerate() {
        // A search result plays on its own, and Spotify continues with what
        // follows it (autoplay), as the Spotify apps do; the other results are
        // not a queue. A one-song list loads as that song's own context.
        let context = RowContext::Uris(Arc::from([item.uri().to_string()]));
        widgets::track_row(
            ui,
            app,
            TrackRow {
                index,
                number: None,
                ranked: false,
                item,
                context: &context,
                show_cover: true,
                show_album: limit == usize::MAX,
                added_at: None,
                added_by: None,
                show_added_by: false,
                show_plays: false,
                compact: limit != usize::MAX,
                thin: false,
                shift: 0.0,
                picked: false,
                picked_songs: &[],
                picked_positions: &[],
                position: None,
            },
        );
    }
}

fn artist_card(app: &mut App, ui: &mut egui::Ui, artist: &Artist) {
    let context_here = app.playing_context_uri().as_deref() == Some(artist.uri.as_str());
    let playing_here = context_here && app.believed_playing();
    let card_art = app.art_px(widgets::CARD_ART);
    let card = widgets::card(
        ui,
        app,
        pick_image(&artist.images, card_art),
        &artist.name,
        &gettext(app.locale, "Artist"),
        widgets::CardCover::portrait(playing_here),
    );
    if card.play {
        if context_here {
            app.actions.push(Action::TogglePlay);
        } else {
            app.actions.push(Action::PlayContext {
                uri: artist.uri.clone(),
                offset_uri: None,
                offset_index: None,
            });
        }
    }
    if card.clicked {
        app.actions
            .push(Action::Open(Page::Artist(artist.id.clone())));
    }
    egui::Popup::context_menu(&card.response)
        .id(ui.make_persistent_id(("search-artist-menu", &artist.uri)))
        .frame(widgets::menu_frame(&app.palette))
        .phone_sheet(&app.palette)
        .show_sheet(|ui| {
            widgets::context_menu_items(ui, app, &artist.uri, &artist.name, None);
        });
}

fn shelf_artists(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.artists else { return };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        "search-artists",
        &gettext(app.locale, "Artists"),
        |ui| {
            for artist in &page.items {
                artist_card(app, ui, artist);
            }
        },
    );
}

fn artists_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.artists else { return };
    if super::phone::enabled() {
        let art = app.art_px(56.0);
        for artist in &page.items {
            phone_result_row(
                app,
                ui,
                pick_image(&artist.images, art),
                &artist.name,
                TopResultSubtitle::Text(&gettext(app.locale, "Artist")),
                true,
                Some(artist.uri.clone()),
                Page::Artist(artist.id.clone()),
                false,
                |ui, app| widgets::context_menu_items(ui, app, &artist.uri, &artist.name, None),
            );
        }
        return;
    }
    widgets::grid(ui, |ui| {
        for artist in &page.items {
            artist_card(app, ui, artist);
        }
    });
}

fn album_card(app: &mut App, ui: &mut egui::Ui, album: &crate::api::models::Album) {
    let subtitle = format!(
        "{} • {}",
        album.year().unwrap_or(""),
        crate::api::models::join_names(album.artists.iter().map(|a| a.name.as_str()))
    );
    let context_here = app.playing_context_uri().as_deref() == Some(album.uri.as_str());
    let playing_here = context_here && app.believed_playing();
    let card_art = app.art_px(widgets::CARD_ART);
    let card = widgets::card(
        ui,
        app,
        pick_image(&album.images, card_art),
        &album.name,
        subtitle.trim_start_matches(" • "),
        widgets::CardCover::square(playing_here),
    );
    if card.play {
        if context_here {
            app.actions.push(Action::TogglePlay);
        } else {
            app.actions.push(Action::PlayContext {
                uri: album.uri.clone(),
                offset_uri: None,
                offset_index: None,
            });
        }
    }
    if card.clicked {
        app.actions
            .push(Action::Open(Page::Album(album.id.clone())));
    }
    egui::Popup::context_menu(&card.response)
        .id(ui.make_persistent_id(("search-album-menu", &album.uri)))
        .frame(widgets::menu_frame(&app.palette))
        .phone_sheet(&app.palette)
        .show_sheet(|ui| {
            widgets::context_menu_items(ui, app, &album.uri, &album.name, None);
        });
}

fn shelf_albums(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.albums else { return };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        "search-albums",
        &gettext(app.locale, "Albums"),
        |ui| {
            for album in &page.items {
                album_card(app, ui, album);
            }
        },
    );
}

fn albums_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.albums else { return };
    if super::phone::enabled() {
        let art = app.art_px(56.0);
        for album in &page.items {
            let subtitle = gettext(app.locale, "Album • {artists}").replace(
                "{artists}",
                &crate::api::models::join_names(album.artists.iter().map(|a| a.name.as_str())),
            );
            phone_result_row(
                app,
                ui,
                pick_image(&album.images, art),
                &album.name,
                TopResultSubtitle::Text(&subtitle),
                false,
                Some(album.uri.clone()),
                Page::Album(album.id.clone()),
                false,
                |ui, app| widgets::context_menu_items(ui, app, &album.uri, &album.name, None),
            );
        }
        return;
    }
    widgets::grid(ui, |ui| {
        for album in &page.items {
            album_card(app, ui, album);
        }
    });
}

fn playlist_card(app: &mut App, ui: &mut egui::Ui, playlist: &crate::api::models::Playlist) {
    let context_here = app.playing_context_uri().as_deref() == Some(playlist.uri.as_str());
    let playing_here = context_here && app.believed_playing();
    let card_art = app.art_px(widgets::CARD_ART);
    let card = widgets::card(
        ui,
        app,
        pick_image(&playlist.images, card_art),
        &playlist.name,
        // Translators: {owner} is the name of the playlist's owner.
        &gettext(app.locale, "By {owner}").replace("{owner}", playlist.owner_name()),
        widgets::CardCover::square(playing_here),
    );
    if card.play {
        if context_here {
            app.actions.push(Action::TogglePlay);
        } else {
            app.actions.push(Action::PlayContext {
                uri: playlist.uri.clone(),
                offset_uri: None,
                offset_index: None,
            });
        }
    }
    if card.clicked {
        app.actions
            .push(Action::Open(Page::Playlist(playlist.id.clone())));
    }
    egui::Popup::context_menu(&card.response)
        .id(ui.make_persistent_id(("search-playlist-menu", &playlist.uri)))
        .frame(widgets::menu_frame(&app.palette))
        .phone_sheet(&app.palette)
        .show_sheet(|ui| {
            let owned = app.user_id().is_some_and(|id| playlist.owned_by(id));
            widgets::context_menu_items(
                ui,
                app,
                &playlist.uri,
                &playlist.name,
                owned.then_some(playlist),
            );
        });
}

fn shelf_playlists(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.playlists else {
        return;
    };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        "search-playlists",
        &gettext(app.locale, "Playlists"),
        |ui| {
            for playlist in &page.items {
                playlist_card(app, ui, playlist);
            }
        },
    );
}

fn playlists_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.playlists else {
        return;
    };
    if super::phone::enabled() {
        let art = app.art_px(56.0);
        for playlist in &page.items {
            let subtitle = format!(
                "{} • {}",
                gettext(app.locale, "Playlist"),
                playlist.owner_name()
            );
            phone_result_row(
                app,
                ui,
                pick_image(&playlist.images, art),
                &playlist.name,
                TopResultSubtitle::Text(&subtitle),
                false,
                Some(playlist.uri.clone()),
                Page::Playlist(playlist.id.clone()),
                false,
                |ui, app| {
                    let owned = app.user_id().is_some_and(|id| playlist.owned_by(id));
                    widgets::context_menu_items(
                        ui,
                        app,
                        &playlist.uri,
                        &playlist.name,
                        owned.then_some(playlist),
                    );
                },
            );
        }
        return;
    }
    widgets::grid(ui, |ui| {
        for playlist in &page.items {
            playlist_card(app, ui, playlist);
        }
    });
}

fn show_card(app: &mut App, ui: &mut egui::Ui, show: &crate::api::models::Show) {
    let card_art = app.art_px(widgets::CARD_ART);
    let card = widgets::card(
        ui,
        app,
        pick_image(&show.images, card_art),
        &show.name,
        &show.publisher,
        widgets::CardCover::default(),
    );
    if card.clicked {
        app.actions.push(Action::Open(Page::Show(show.id.clone())));
    }
    egui::Popup::context_menu(&card.response)
        .id(ui.make_persistent_id(("search-show-menu", &show.uri)))
        .frame(widgets::menu_frame(&app.palette))
        .phone_sheet(&app.palette)
        .show_sheet(|ui| {
            widgets::context_menu_items(ui, app, &show.uri, &show.name, None);
        });
}

fn shelf_shows(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let palette = app.palette;
    let Some(page) = &results.shows else { return };
    if page.items.is_empty() {
        return;
    }
    widgets::shelf(
        ui,
        &palette,
        "search-shows",
        &gettext(app.locale, "Podcasts"),
        |ui| {
            for show in &page.items {
                show_card(app, ui, show);
            }
        },
    );
}

fn shows_grid(app: &mut App, ui: &mut egui::Ui, results: &SearchResults) {
    let Some(page) = &results.shows else { return };
    if super::phone::enabled() {
        let art = app.art_px(56.0);
        for show in &page.items {
            let subtitle = format!("{} • {}", gettext(app.locale, "Podcast"), show.publisher);
            phone_result_row(
                app,
                ui,
                pick_image(&show.images, art),
                &show.name,
                TopResultSubtitle::Text(&subtitle),
                false,
                Some(show.uri.clone()),
                Page::Show(show.id.clone()),
                false,
                |ui, app| widgets::context_menu_items(ui, app, &show.uri, &show.name, None),
            );
        }
        return;
    }
    widgets::grid(ui, |ui| {
        for show in &page.items {
            show_card(app, ui, show);
        }
    });
}

fn episodes(app: &mut App, ui: &mut egui::Ui, results: &SearchResults, limit: usize) {
    let Some(page) = &results.episodes else {
        return;
    };
    for episode in page.items.iter().take(limit) {
        super::show::episode_row(app, ui, episode, None);
    }
}

#[allow(dead_code)]
fn align_right(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.with_layout(Layout::right_to_left(Align::Center), add);
}
