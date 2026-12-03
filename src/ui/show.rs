//! Podcast pages and episode rows.

use super::widgets::PhoneSheet as _;
use std::sync::Arc;

use egui::{CornerRadius, Layout, Rect, Sense, UiBuilder, Vec2, pos2, vec2};

use crate::api::models::{Episode, PlayableItem, Show, pick_image};
use crate::app::App;
use crate::i18n::{gettext, ngettext};
use crate::model::{Action, Loadable, Page, RowContext};
use crate::theme::{self, Icon};
use crate::util;

use super::collection::{Hero, HeroArt, hero, hero_images, refresh_menu_item};
use super::widgets;

const EPISODE_ROW_HEIGHT: f32 = 128.0;
/// The cover of an episode row.
const EPISODE_ART: f32 = 96.0;
/// An episode on the phone, as Spotify lays it out: a small cover beside
/// the title, the description under them, then the date and length, and
/// the menu and play button along the foot.
const PHONE_EPISODE_ROW_HEIGHT: f32 = 194.0;
const PHONE_EPISODE_ART: f32 = 56.0;

/// The height of an episode row here.
pub fn episode_row_height() -> f32 {
    if super::phone::enabled() {
        PHONE_EPISODE_ROW_HEIGHT
    } else {
        EPISODE_ROW_HEIGHT
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui, id: &str) {
    if !app.show_pages.contains_key(id) {
        app.ensure_loaded(Page::Show(id.to_string()));
    }
    let Some(page) = app.show_pages.remove(id) else {
        return;
    };
    let preview = super::loading_preview(ui.ctx(), id, &page.show, || app.known_show(id).cloned());
    let palette = app.palette;
    let locale = app.locale;
    match &page.show {
        Loadable::Loaded(show) => {
            show_hero(app, ui, show, preview.as_deref());
            show_actions(
                app,
                ui,
                show,
                page.episodes.items.first(),
                page.episodes.loading,
            );
            if !show.description.is_empty() {
                theme::section_title(ui, &palette, &gettext(locale, "About"));
                ui.add_space(4.0);
                let description = util::strip_html(&show.description);
                let galley = crate::bidi::layout(
                    ui.painter(),
                    &description,
                    theme::regular(13.5),
                    palette.secondary,
                    ui.available_width(),
                    usize::MAX,
                    None,
                );
                ui.add(egui::Label::new(galley));
                ui.add_space(16.0);
            }
            theme::section_title(ui, &palette, &gettext(locale, "All episodes"));
            ui.add_space(6.0);
            let episodes = page.episodes.items.clone();
            let show_image = pick_image(&show.images, app.art_px(EPISODE_ART)).map(str::to_string);
            if episodes.is_empty() && !app.network_reachable {
                widgets::empty_state(
                    ui,
                    &palette,
                    Icon::WifiOff,
                    &gettext(locale, "You're offline"),
                    &gettext(
                        locale,
                        "Spotifast will reconnect automatically when your connection returns.",
                    ),
                );
            } else {
                let render_episodes = |ui: &mut egui::Ui, app: &mut App| {
                    widgets::virtual_rows(ui, episodes.len(), episode_row_height(), |ui, index| {
                        episode_row(app, ui, &episodes[index], show_image.as_deref());
                    });
                };
                if !app.network_reachable {
                    ui.add_enabled_ui(false, |ui| {
                        ui.multiply_opacity(0.55);
                        render_episodes(ui, app);
                    });
                } else {
                    render_episodes(ui, app);
                }
                if page.episodes.loading {
                    widgets::loading_row(ui, &palette, app.locale);
                }
                if let Some(error) = &page.episodes.error {
                    let error = error.clone();
                    widgets::error_row(ui, app, &error, Some(Page::Show(id.to_string())));
                }
                widgets::load_more_when_near_end(
                    ui,
                    app,
                    Page::Show(id.to_string()),
                    page.episodes.can_load_more(),
                );
            }
        }
        Loadable::Loading | Loadable::NotLoaded => {
            if let Some(show) = &preview {
                show_hero(app, ui, show, None);
            } else {
                ui.add_space(40.0);
            }
            if !app.network_reachable {
                widgets::empty_state(
                    ui,
                    &palette,
                    Icon::WifiOff,
                    &gettext(app.locale, "You're offline"),
                    &gettext(
                        app.locale,
                        "Spotifast will reconnect automatically when your connection returns.",
                    ),
                );
            } else {
                if let Some(show) = &preview {
                    ui.add_enabled_ui(false, |ui| {
                        show_actions(app, ui, show, None, true);
                    });
                }
                widgets::skeleton_rows(ui, &palette, app.locale, 6);
            }
        }
        Loadable::Failed(error) => {
            let error = error.clone();
            if let Some(show) = &preview {
                show_hero(app, ui, show, None);
            } else {
                ui.add_space(40.0);
            }
            if !app.network_reachable
                || error.contains("network error")
                || error.contains("Network connection error")
            {
                widgets::empty_state(
                    ui,
                    &palette,
                    Icon::WifiOff,
                    &gettext(app.locale, "You're offline"),
                    &gettext(
                        app.locale,
                        "Spotifast will reconnect automatically when your connection returns.",
                    ),
                );
            } else {
                if let Some(show) = &preview {
                    ui.add_enabled_ui(false, |ui| {
                        show_actions(app, ui, show, None, true);
                    });
                }
                widgets::error_row(ui, app, &error, Some(Page::Show(id.to_string())));
            }
        }
    }
    app.show_pages.insert(id.to_string(), page);
}

fn show_hero(app: &mut App, ui: &mut egui::Ui, show: &Show, preview: Option<&Show>) {
    let locale = app.locale;
    let mut byline = vec![(show.publisher.clone(), None)];
    if let Some(total) = show.total_episodes {
        byline.push((
            ngettext(
                locale,
                // Translators: {count} is the number of episodes of a podcast.
                "{count} episode",
                "{count} episodes",
                total,
            )
            .replace("{count}", &total.to_string()),
            None,
        ));
    }
    let images = hero_images(
        &show.images,
        preview.map(|show| show.images.as_slice()),
        false,
        HeroArt::of(app),
    );
    hero(
        app,
        ui,
        Hero {
            images,
            liked: false,
            kind: gettext(locale, "Podcast"),
            title: &show.name,
            description: None,
            byline,
            byline_tooltip: None,
            avatar: None,
            round: false,
        },
    );
}

fn show_actions(
    app: &mut App,
    ui: &mut egui::Ui,
    show: &Show,
    latest: Option<&Episode>,
    refreshing: bool,
) {
    let palette = app.palette;
    let locale = app.locale;
    let saved = app.is_saved(&show.uri).unwrap_or(false);
    let phone = super::phone::enabled();
    let play = |app: &mut App, ui: &mut egui::Ui| {
        let Some(latest) = latest else {
            return;
        };
        if app.play_pending(&latest.uri) {
            theme::circle_spinner(
                ui,
                56.0,
                palette.accent,
                palette.on_accent,
                &gettext(locale, "Starting…"),
            );
        } else if theme::circle_button(
            ui,
            Icon::PlayFilled,
            56.0,
            palette.accent,
            palette.accent_hover,
            palette.on_accent,
            &gettext(locale, "Play latest episode"),
        )
        .clicked()
        {
            app.actions.push(Action::PlayEpisode {
                uri: latest.uri.clone(),
                resume_ms: latest.resume_ms(),
            });
        }
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        // Spotify's phone podcast page: a Follow pill and the menu on the
        // left, the play button on the right.
        if !phone {
            play(app, ui);
        }
        let follow = if phone {
            let label = if saved {
                gettext(locale, "Following")
            } else {
                gettext(locale, "Follow")
            };
            theme::pill_button(ui, &palette, &label, false)
        } else {
            let (icon, color, tooltip) = if saved {
                (
                    Icon::CircleCheck,
                    palette.accent,
                    gettext(locale, "Remove from Your Library"),
                )
            } else {
                (
                    Icon::CirclePlus,
                    palette.secondary,
                    gettext(locale, "Follow podcast"),
                )
            };
            theme::icon_button(ui, icon, 26.0, color, palette.text, &tooltip)
        };
        if follow.clicked() {
            app.actions.push(Action::ToggleSaved(show.uri.clone()));
        }
        let more = theme::icon_button(
            ui,
            super::widgets::more_icon(),
            26.0,
            palette.secondary,
            palette.text,
            &gettext(locale, "More"),
        );
        egui::Popup::menu(&more)
            .frame(widgets::menu_frame(&palette))
            .phone_sheet(&palette)
            .show_sheet(|ui| {
                widgets::context_menu_items(ui, app, &show.uri, &show.name, None);
                if app.network_reachable {
                    widgets::menu_separator(ui, &palette);
                    refresh_menu_item(app, ui, &Page::Show(show.id.clone()), refreshing);
                }
            });
        if phone {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                play(app, ui)
            });
        }
    });
    ui.add_space(16.0);
}

/// One episode with its description, date, length, and progress.
pub fn episode_row(
    app: &mut App,
    ui: &mut egui::Ui,
    episode: &Episode,
    fallback_image: Option<&str>,
) {
    if super::phone::enabled() {
        phone_episode_row(app, ui, episode, fallback_image);
        return;
    }
    let palette = app.palette;
    let locale = app.locale;
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), EPISODE_ROW_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, episode.name.as_str())
    });
    if !ui.is_rect_visible(rect) {
        return;
    }
    let hovered = ui.rect_contains_pointer(rect);
    if hovered {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            palette
                .surface_hover
                .gamma_multiply(if palette.dark { 0.7 } else { 1.0 }),
        );
    }
    let inner = rect.shrink2(vec2(12.0, 12.0));
    let cover_rect = Rect::from_min_size(inner.min, Vec2::splat(EPISODE_ART));
    let image = pick_image(&episode.images, app.art_px(EPISODE_ART)).or(fallback_image);
    widgets::paint_cover(
        ui,
        &palette,
        image,
        cover_rect,
        6.0,
        Icon::Mic,
        Some(app.backend.art()),
    );
    let text_left = cover_rect.right() + 16.0;
    let text_rect = Rect::from_min_max(
        pos2(text_left, inner.top()),
        pos2(inner.right() - 40.0, inner.bottom()),
    );
    let painter = ui.painter().with_clip_rect(text_rect);
    let now_playing = app.now_playing();
    let is_current = now_playing
        .as_ref()
        .is_some_and(|now| now.uri == episode.uri);
    let title_color = if is_current {
        palette.accent
    } else {
        palette.text
    };
    crate::bidi::paint_line(
        &painter,
        text_left,
        text_rect.right(),
        text_rect.top() + 10.0,
        &episode.name,
        theme::semibold(15.0),
        title_color,
    );
    let description = util::strip_html(&episode.description);
    let description_galley = crate::bidi::layout(
        ui.painter(),
        &description,
        theme::regular(12.5),
        palette.secondary,
        text_rect.width(),
        2,
        Some('…'),
    );
    let description_rect = Rect::from_min_size(
        pos2(text_left, text_rect.top() + 26.0),
        vec2(text_rect.width(), 34.0),
    );
    ui.painter().with_clip_rect(description_rect).galley(
        crate::bidi::galley_pos(description_rect, &description_galley),
        description_galley,
        palette.secondary,
    );

    // Footer: play, date, duration, progress.
    let footer_y = inner.bottom() - 16.0;
    let button = Rect::from_center_size(pos2(text_left + 16.0, footer_y), Vec2::splat(32.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(button)
            .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
    );
    let playing_here = is_current && now_playing.as_ref().is_some_and(|now| now.playing);
    let icon = if playing_here {
        Icon::PauseFilled
    } else {
        Icon::PlayFilled
    };
    if app.play_pending(&episode.uri) {
        theme::circle_spinner(
            &mut child,
            32.0,
            palette.text,
            palette.window,
            &gettext(locale, "Starting…"),
        );
    } else if theme::circle_button(
        &mut child,
        icon,
        32.0,
        palette.text,
        if palette.dark {
            egui::Color32::WHITE
        } else {
            palette.text
        },
        palette.window,
        &gettext(locale, "Play"),
    )
    .clicked()
    {
        if is_current {
            app.actions.push(Action::TogglePlay);
        } else {
            app.actions.push(Action::PlayEpisode {
                uri: episode.uri.clone(),
                resume_ms: episode.resume_ms(),
            });
        }
    }
    let mut meta = Vec::new();
    if let Some(date) = &episode.release_date {
        meta.push(util::format_date(app.locale, date));
    }
    let resume = episode.resume_point.as_ref();
    let remaining = resume
        .filter(|resume| !resume.fully_played && resume.resume_position_ms > 0)
        .map(|resume| {
            episode
                .duration_ms
                .saturating_sub(resume.resume_position_ms)
        });
    match remaining {
        Some(left) => meta.push(
            // Translators: {duration} is the time left in an episode, such as "12 min".
            gettext(locale, "{duration} left")
                .replace("{duration}", &util::format_episode_ms(app.locale, left)),
        ),
        None => meta.push(util::format_episode_ms(app.locale, episode.duration_ms)),
    }
    let meta_text = meta.join(" • ");
    let meta_galley =
        ui.painter()
            .layout_no_wrap(meta_text, theme::regular(12.5), palette.secondary);
    let meta_pos = pos2(button.right() + 12.0, footer_y - meta_galley.size().y / 2.0);
    ui.painter()
        .galley(meta_pos, meta_galley.clone(), palette.secondary);
    let mut x = meta_pos.x + meta_galley.size().x + 10.0;
    if let Some(resume) = resume {
        if resume.fully_played {
            let check = Rect::from_center_size(pos2(x + 8.0, footer_y), Vec2::splat(14.0));
            Icon::CircleCheck
                .image(palette.accent, 14.0)
                .paint_at(ui, check);
            ui.painter().text(
                pos2(x + 20.0, footer_y),
                egui::Align2::LEFT_CENTER,
                gettext(locale, "Played"),
                theme::regular(12.0),
                palette.secondary,
            );
        } else if resume.resume_position_ms > 0 && episode.duration_ms > 0 {
            let bar = Rect::from_min_size(pos2(x, footer_y - 2.0), vec2(72.0, 4.0));
            ui.painter().rect_filled(bar, 2.0, palette.surface_active);
            let fraction = resume.resume_position_ms as f32 / episode.duration_ms as f32;
            let filled =
                Rect::from_min_size(bar.min, vec2(bar.width() * fraction.clamp(0.0, 1.0), 4.0));
            ui.painter().rect_filled(filled, 2.0, palette.accent);
            x += 80.0;
        }
    }
    let _ = x;
    // More menu.
    let more_rect = Rect::from_center_size(pos2(inner.right() - 16.0, footer_y), Vec2::splat(32.0));
    let mut more_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(more_rect)
            .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
    );
    let more = theme::icon_button(
        &mut more_ui,
        super::widgets::more_icon(),
        18.0,
        palette.secondary,
        palette.text,
        &gettext(locale, "More"),
    );
    let item = PlayableItem::Episode(episode.clone());
    egui::Popup::menu(&more)
        .frame(widgets::menu_frame(&palette))
        .phone_sheet(&palette)
        .show_sheet(|ui| widgets::item_menu(ui, app, &item, None, None));
    egui::Popup::context_menu(&response)
        .frame(widgets::menu_frame(&palette))
        .phone_sheet(&palette)
        .show_sheet(|ui| widgets::item_menu(ui, app, &item, None, None));
    // A double click plays it, and so does activating the row from the
    // keyboard or a screen reader, which has no double click.
    // Not again while it is starting, as its Play button shows.
    if (response.double_clicked() || activated(&response)) && !app.play_pending(&episode.uri) {
        app.actions.push(Action::PlayEpisode {
            uri: episode.uri.clone(),
            resume_ms: episode.resume_ms(),
        });
    }
    let _ = RowContext::Uris(Arc::from([]));
}

/// The row was activated without a pointer: Enter or Space on it, or a
/// screen reader's action.
fn activated(response: &egui::Response) -> bool {
    response.clicked() && !response.clicked_by(egui::PointerButton::Primary)
}

/// Spotify's episode row on a phone. Everything stays inside the row's
/// width: long titles and descriptions end in an ellipsis, and the date,
/// length and progress share a line of their own above the buttons.
fn phone_episode_row(
    app: &mut App,
    ui: &mut egui::Ui,
    episode: &Episode,
    fallback_image: Option<&str>,
) {
    let palette = app.palette;
    let locale = app.locale;
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), PHONE_EPISODE_ROW_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, episode.name.as_str())
    });
    if !ui.is_rect_visible(rect) {
        return;
    }
    if response.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), palette.surface_hover);
    }
    let inner = rect.shrink2(vec2(0.0, 14.0));
    let painter = ui.painter().with_clip_rect(rect);
    let cover = Rect::from_min_size(inner.min, Vec2::splat(PHONE_EPISODE_ART));
    let image = pick_image(&episode.images, app.art_px(PHONE_EPISODE_ART)).or(fallback_image);
    widgets::paint_cover(
        ui,
        &palette,
        image,
        cover,
        6.0,
        Icon::Mic,
        Some(app.backend.art()),
    );
    let now_playing = app.now_playing();
    let is_current = now_playing
        .as_ref()
        .is_some_and(|now| now.uri == episode.uri);
    let title_left = cover.right() + 12.0;
    let title_width = inner.right() - title_left;
    // Away from its podcast's page, a row names the podcast under the
    // title.
    let show_name = episode
        .show
        .as_ref()
        .filter(|_| fallback_image.is_none())
        .map(|show| show.name.as_str())
        .filter(|name| !name.is_empty());
    let title = crate::bidi::layout(
        ui.painter(),
        &episode.name,
        theme::semibold(15.0),
        if is_current {
            palette.accent
        } else {
            palette.text
        },
        title_width,
        if show_name.is_some() { 1 } else { 2 },
        Some('…'),
    );
    let title_height = title.size().y;
    let mut block = vec![title];
    if let Some(name) = show_name {
        block.push(crate::bidi::layout(
            ui.painter(),
            name,
            theme::regular(13.0),
            palette.secondary,
            title_width,
            1,
            Some('…'),
        ));
    }
    let block_height: f32 = block.iter().map(|galley| galley.size().y).sum::<f32>()
        + if block.len() > 1 { 2.0 } else { 0.0 };
    let mut y = cover.center().y - block_height / 2.0;
    for galley in block {
        let line = Rect::from_min_size(pos2(title_left, y), vec2(title_width, galley.size().y));
        y += galley.size().y + 2.0;
        painter.galley(crate::bidi::galley_pos(line, &galley), galley, palette.text);
    }
    let _ = title_height;

    let description = util::strip_html(&episode.description);
    let description = crate::bidi::layout(
        ui.painter(),
        &description,
        theme::regular(13.0),
        palette.secondary,
        inner.width(),
        2,
        Some('…'),
    );
    let description_rect = Rect::from_min_size(
        pos2(inner.left(), cover.bottom() + 10.0),
        vec2(inner.width(), description.size().y),
    );
    painter.galley(
        crate::bidi::galley_pos(description_rect, &description),
        description,
        palette.secondary,
    );

    // Date and length, or what is left, then how far it has been heard.
    let meta_y = cover.bottom() + 10.0 + 36.0 + 8.0 + 8.0;
    let mut meta = Vec::new();
    if let Some(date) = &episode.release_date {
        meta.push(util::format_date(locale, date));
    }
    let resume = episode.resume_point.as_ref();
    let remaining = resume
        .filter(|resume| !resume.fully_played && resume.resume_position_ms > 0)
        .map(|resume| {
            episode
                .duration_ms
                .saturating_sub(resume.resume_position_ms)
        });
    match remaining {
        Some(left) => meta.push(
            // Translators: {duration} is the time left in an episode, such as "12 min".
            gettext(locale, "{duration} left")
                .replace("{duration}", &util::format_episode_ms(locale, left)),
        ),
        None => meta.push(util::format_episode_ms(locale, episode.duration_ms)),
    }
    let mut x = inner.left();
    if resume.is_some_and(|resume| resume.fully_played) {
        let check = Rect::from_center_size(pos2(x + 7.0, meta_y), Vec2::splat(14.0));
        Icon::CircleCheck
            .image(palette.accent, 14.0)
            .paint_at(ui, check);
        x += 20.0;
        meta.push(gettext(locale, "Played").into_owned());
    }
    let meta = crate::bidi::layout(
        ui.painter(),
        &meta.join(" • "),
        theme::regular(12.5),
        palette.secondary,
        inner.right() - x,
        1,
        Some('…'),
    );
    // Right-to-left metadata (an Arabic date) ends at the column's right.
    let meta_rect = Rect::from_min_max(
        pos2(x, meta_y - meta.size().y / 2.0),
        pos2(inner.right(), meta_y + meta.size().y / 2.0),
    );
    let meta_at = crate::bidi::galley_pos(meta_rect, &meta);
    let right_to_left = meta.job.halign == egui::Align::RIGHT;
    let meta_width = meta.size().x;
    painter.galley(meta_at, meta, palette.secondary);
    if let Some(resume) = resume.filter(|resume| {
        !resume.fully_played && resume.resume_position_ms > 0 && episode.duration_ms > 0
    }) {
        // Beside the text: after it, or before it when it reads right to
        // left from the column's right edge.
        let (left, width) = if right_to_left {
            let end = meta_at.x - meta_width - 10.0;
            let width = (end - x).min(72.0);
            (end - width.max(0.0), width)
        } else {
            let left = x + meta_width + 10.0;
            (left, (inner.right() - left).min(72.0))
        };
        if width >= 24.0 {
            let bar = Rect::from_min_size(pos2(left, meta_y - 2.0), vec2(width, 4.0));
            painter.rect_filled(bar, 2.0, palette.surface_active);
            let fraction = resume.resume_position_ms as f32 / episode.duration_ms as f32;
            let filled =
                Rect::from_min_size(bar.min, vec2(bar.width() * fraction.clamp(0.0, 1.0), 4.0));
            painter.rect_filled(filled, 2.0, palette.accent);
        }
    }

    // The foot: the menu on the left, play on the right.
    let foot_y = inner.bottom() - 18.0;
    let more_rect = Rect::from_center_size(pos2(inner.left() + 12.0, foot_y), Vec2::splat(44.0));
    let mut more_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(more_rect)
            .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
    );
    let more = theme::icon_button(
        &mut more_ui,
        super::widgets::more_icon(),
        20.0,
        palette.secondary,
        palette.text,
        &gettext(locale, "More"),
    );
    let button = Rect::from_center_size(pos2(inner.right() - 18.0, foot_y), Vec2::splat(36.0));
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(button)
            .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
    );
    let playing_here = is_current && now_playing.as_ref().is_some_and(|now| now.playing);
    if app.play_pending(&episode.uri) {
        theme::circle_spinner(
            &mut child,
            36.0,
            palette.text,
            palette.window,
            &gettext(locale, "Starting…"),
        );
    } else if theme::circle_button(
        &mut child,
        if playing_here {
            Icon::PauseFilled
        } else {
            Icon::PlayFilled
        },
        36.0,
        palette.text,
        if palette.dark {
            egui::Color32::WHITE
        } else {
            palette.text
        },
        palette.window,
        &gettext(locale, if playing_here { "Pause" } else { "Play" }),
    )
    .clicked()
    {
        if is_current {
            app.actions.push(Action::TogglePlay);
        } else {
            app.actions.push(Action::PlayEpisode {
                uri: episode.uri.clone(),
                resume_ms: episode.resume_ms(),
            });
        }
    }
    painter.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        egui::Stroke::new(1.0, palette.outline),
    );
    let item = PlayableItem::Episode(episode.clone());
    egui::Popup::menu(&more)
        .frame(widgets::menu_frame(&palette))
        .phone_sheet(&palette)
        .show_sheet(|ui| widgets::item_menu(ui, app, &item, None, None));
    egui::Popup::context_menu(&response)
        .frame(widgets::menu_frame(&palette))
        .phone_sheet(&palette)
        .show_sheet(|ui| widgets::item_menu(ui, app, &item, None, None));
    // A screen reader's activation plays it; a finger uses Play.
    if activated(&response) && !app.play_pending(&episode.uri) {
        app.actions.push(Action::PlayEpisode {
            uri: episode.uri.clone(),
            resume_ms: episode.resume_ms(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        let root = std::env::temp_dir().join(format!(
            "spotifast-show-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        App::new(
            &crate::backend::Waker::default(),
            crate::paths::AppDirs {
                config: root.join("config"),
                state: root.join("state"),
                cache: root.join("cache"),
            },
            crate::settings::Settings::default(),
            crate::app::AppOptions {
                media_controls: false,
                restore_sign_in: false,
                tray: false,
                autostart: false,
            },
        )
    }

    /// A podcast's More menu offers the playlist page's Refresh, which
    /// reloads the podcast, and reads Refreshing… while it loads.
    #[test]
    fn podcast_more_menu_refreshes_the_podcast() {
        let show = Show {
            id: "sh1".into(),
            uri: "spotify:show:sh1".into(),
            name: "Rework".into(),
            ..Show::default()
        };
        for refreshing in [false, true] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            theme::install(&ctx);
            let mut app = test_app();
            let mut frame = |events| {
                app.actions.clear();
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(800.0, 520.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| show_actions(&mut app, ui, &show, None, refreshing),
                );
                output.textures_delta.clear();
                (
                    output.platform_output.accesskit_update.unwrap(),
                    std::mem::take(&mut app.actions),
                )
            };
            let locate = |tree: &egui::accesskit::TreeUpdate, label: &str| {
                let (_, node) = tree
                    .nodes
                    .iter()
                    .find(|(_, n)| n.label() == Some(label))
                    .unwrap_or_else(|| panic!("missing {label}"));
                let b = node.bounds().unwrap();
                (
                    node.is_disabled(),
                    pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32),
                )
            };
            let click = |pos| {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            frame(vec![]);
            let (closed, _) = frame(vec![]);
            let (_, more) = locate(&closed, "More");
            frame(click(more));
            let (open, _) = frame(vec![]);
            if refreshing {
                let (disabled, _) = locate(&open, "Refreshing…");
                assert!(disabled, "no second refresh while one loads");
                continue;
            }
            let (disabled, refresh) = locate(&open, "Refresh");
            assert!(!disabled);
            let (_, actions) = frame(click(refresh));
            assert!(
                actions
                    .iter()
                    .any(|action| matches!(action, Action::Reload(Page::Show(id)) if id == "sh1")),
                "Refresh reloads the podcast: {actions:?}"
            );
        }
    }
}
