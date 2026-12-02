//! The phone's layout, after Spotify's Android app (see DESIGN.md): three
//! tabs along the bottom, a mini player above them tinted by the cover, and
//! a full-screen Now Playing that scrolls down into the lyrics. The pages
//! themselves are the desktop's, under a slimmer top bar.

use std::sync::OnceLock;

use egui::{Align2, Color32, CornerRadius, Frame, Id, Margin, Rect, Sense, UiBuilder, pos2, vec2};

use crate::app::{App, NowPlaying};
use crate::i18n::{gettext, pgettext};
use crate::model::{Action, HomeShelves, Loadable, Page};
use crate::player::RepeatMode;
use crate::theme::{self, Icon};

use super::widgets;

/// The page's side margins: a phone has less room to give than a window.
pub(crate) const PAGE_PADDING: f32 = 16.0;
/// The tab bar's height.
const TABS_HEIGHT: f32 = 52.0;
/// The mini player's card, its side margins, and the gap above the tabs.
const MINI_HEIGHT: f32 = 56.0;
const MINI_SIDE: f32 = 8.0;
const MINI_GAP: f32 = 8.0;
/// How far above the mini player the page starts fading to black.
const FADE_LEAD: f32 = 48.0;
/// The top bar of a page that is not a tab's own: a back button.
const TOP_BAR_HEIGHT: f32 = 48.0;

/// Whether the window is a phone's: always on Android, and on a computer
/// when `SPOTIFAST_PHONE` is set, to try the layout without a phone.
pub(crate) fn enabled() -> bool {
    static PHONE: OnceLock<bool> = OnceLock::new();
    *PHONE.get_or_init(|| {
        cfg!(target_os = "android") || std::env::var_os("SPOTIFAST_PHONE").is_some()
    })
}

/// What the tabs and the mini player take from the bottom of the screen,
/// for the toasts to clear.
pub(crate) fn bottom_height(app: &App) -> f32 {
    if app.phone_player_open {
        return 0.0;
    }
    let mini = if app.now_playing().is_some() {
        MINI_HEIGHT + MINI_GAP
    } else {
        0.0
    };
    TABS_HEIGHT + mini
}

pub(crate) fn show(app: &mut App, ui: &mut egui::Ui) {
    let now = app.now_playing();
    if app.phone_player_open {
        if let Some(now) = &now {
            // Now Playing is always dark, as its controls are white.
            let palette = app.palette;
            app.palette = player_palette(palette);
            now_playing(app, ui, now);
            app.palette = palette;
            return;
        }
        app.actions.push(Action::SetPhonePlayer(false));
    }
    let screen = ui.max_rect();
    super::page_panel(app, ui, true);
    bottom_bar(app, ui.ctx(), screen, now.as_ref());
}

/// The tabs, and the mini player above them, float over the foot of the
/// page, which fades to black under them, as in Spotify's app. The page
/// leaves [`bottom_height`] free at its end to scroll clear of them.
fn bottom_bar(app: &mut App, ctx: &egui::Context, screen: Rect, now: Option<&NowPlaying>) {
    let palette = app.palette;
    let tabs_rect = Rect::from_min_max(
        pos2(screen.left(), screen.bottom() - TABS_HEIGHT),
        screen.max,
    );
    let mini = now.map(|_| {
        Rect::from_min_max(
            pos2(
                screen.left() + MINI_SIDE,
                tabs_rect.top() - MINI_GAP - MINI_HEIGHT,
            ),
            pos2(screen.right() - MINI_SIDE, tabs_rect.top() - MINI_GAP),
        )
    });
    let top = mini.map_or(tabs_rect.top(), |mini| mini.top());
    let shade = |share: f32| {
        if palette.dark {
            Color32::from_black_alpha((share * 255.0) as u8)
        } else {
            palette.window.gamma_multiply(share)
        }
    };
    // The fade above the bar takes no taps: the page under it still does.
    let lead = Rect::from_min_max(
        pos2(screen.left(), top - FADE_LEAD),
        pos2(screen.right(), top),
    );
    egui::Area::new(Id::new("phone-bottom-fade"))
        .order(egui::Order::Middle)
        .fixed_pos(lead.min)
        .interactable(false)
        .show(ctx, |ui| {
            widgets::paint_vertical_gradient(ui, lead, shade(0.0), shade(0.6));
        });
    egui::Area::new(Id::new("phone-bottom-bar"))
        .order(egui::Order::Middle)
        .fixed_pos(pos2(screen.left(), top))
        .show(ctx, |ui| {
            let bar = Rect::from_min_max(pos2(screen.left(), top), screen.max);
            ui.expand_to_include_rect(bar);
            widgets::paint_vertical_gradient(
                ui,
                Rect::from_min_max(bar.min, pos2(bar.right(), tabs_rect.top())),
                shade(0.6),
                shade(0.9),
            );
            widgets::paint_vertical_gradient(ui, tabs_rect, shade(0.9), shade(1.0));
            if let (Some(now), Some(mini)) = (now, mini) {
                mini_player(app, ui, now, mini);
            }
            tabs(app, ui, tabs_rect);
        });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Search,
    Library,
    Create,
}

/// The tab a page belongs to, lit in the tab bar.
fn tab_of(page: &Page) -> Option<Tab> {
    match page {
        Page::Home => Some(Tab::Home),
        Page::Search => Some(Tab::Search),
        Page::Library => Some(Tab::Library),
        _ => None,
    }
}

fn tabs(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let palette = app.palette;
    let current = tab_of(app.page());
    let tabs = [
        (Tab::Home, Icon::House, gettext(app.locale, "Home")),
        (Tab::Search, Icon::Search, gettext(app.locale, "Search")),
        (
            Tab::Library,
            Icon::Library,
            gettext(app.locale, "Your Library"),
        ),
        (Tab::Create, Icon::Plus, gettext(app.locale, "Create")),
    ];
    let width = rect.width() / tabs.len() as f32;
    for (index, (tab, icon, label)) in tabs.into_iter().enumerate() {
        let cell = Rect::from_min_size(
            pos2(rect.left() + index as f32 * width, rect.top()),
            vec2(width, rect.height()),
        );
        let response = ui.interact(cell, Id::new(("phone-tab", index)), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                true,
                current == Some(tab),
                label.as_ref(),
            )
        });
        let colour = if current == Some(tab) {
            palette.text
        } else {
            palette.secondary
        };
        theme::paint_icon(
            ui,
            icon,
            Rect::from_center_size(pos2(cell.center().x, cell.top() + 17.0), vec2(26.0, 26.0)),
            25.0,
            colour,
        );
        ui.painter().text(
            pos2(cell.center().x, cell.top() + 40.0),
            Align2::CENTER_CENTER,
            label.as_ref(),
            theme::medium(10.5),
            colour,
        );
        if response.clicked() {
            app.actions.push(match tab {
                Tab::Home => Action::Open(Page::Home),
                // Spotify's tab opens Search; the box takes a second tap.
                Tab::Search if current == Some(Tab::Search) => Action::FocusSearch,
                Tab::Search => Action::Open(Page::Search),
                Tab::Library => Action::Open(Page::Library),
                Tab::Create => Action::ShowDialog(crate::model::Dialog::CreatePlaylist {
                    name: String::new(),
                    public: false,
                    add_uris: Vec::new(),
                }),
            });
        }
    }
}

/// The colour behind the mini player and at the top of Now Playing: the
/// cover's own, dark enough for white text, as Spotify's phone app does.
fn cover_colour(app: &mut App, now: &NowPlaying) -> Color32 {
    // Asks for the colours when nothing has yet, as for the song resumed
    // from the last session, which no song change announced.
    let url = now.art_small.clone().or_else(|| now.art_url.clone());
    let accent = app
        .settings
        .accent_from_art
        .then(|| app.tint_for(url.as_deref()))
        .flatten();
    app.now_playing_palette()
        .and_then(vivid)
        .or(accent.map(rich))
        .map(deep)
        .unwrap_or(player_palette(app.palette).surface)
}

/// The colours the player's white text and icons sit on: the app's own in
/// the dark theme, else the dark theme's, keeping an accent of the user's.
fn player_palette(palette: theme::Palette) -> theme::Palette {
    if palette.dark {
        return palette;
    }
    let dark = theme::Palette::phone_dark();
    if palette.accent == theme::Palette::light().accent {
        return dark;
    }
    theme::Palette {
        accent: palette.accent,
        accent_hover: palette.accent_hover,
        on_accent: palette.on_accent,
        ..dark
    }
}

/// The cover's most colourful hue, made rich enough to read as a colour, as
/// Spotify does: a cover's most common colour is often a grey, and its hues
/// come back as their darkest, dullest bucket (a sunset as a brown).
fn vivid(colours: &[[u8; 3]]) -> Option<Color32> {
    let saturation = |colour: [u8; 3]| egui::ecolor::Hsva::from_srgb(colour).s;
    let colour = colours
        .iter()
        .copied()
        .filter(|&colour| crate::images::has_hue(colour))
        .max_by(|&a, &b| saturation(a).total_cmp(&saturation(b)))?;
    Some(rich(Color32::from_rgb(colour[0], colour[1], colour[2])))
}

/// A colour with a hue, saturated at least as Spotify shows a cover's; a
/// grey stays grey.
fn rich(colour: Color32) -> Color32 {
    let rgb = [colour.r(), colour.g(), colour.b()];
    if !crate::images::has_hue(rgb) {
        return colour;
    }
    let mut hsva = egui::ecolor::Hsva::from_srgb(rgb);
    hsva.s = hsva.s.max(MIN_SATURATION);
    let [r, g, b] = hsva.to_srgb();
    Color32::from_rgb(r, g, b)
}

/// The least saturation a cover's hue is shown with.
const MIN_SATURATION: f32 = 0.6;

/// The brightest a cover's colour may be behind white text: about Spotify's
/// own, a deep shade that keeps the hue.
const DEEP_CEILING: f32 = 0.045;

fn deep(colour: Color32) -> Color32 {
    let linear = egui::Rgba::from(colour);
    let luminance = 0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b();
    if luminance <= DEEP_CEILING {
        return colour;
    }
    let scaled = linear * (DEEP_CEILING / luminance);
    Color32::from(egui::Rgba::from_rgb(scaled.r(), scaled.g(), scaled.b()))
}

fn mini_player(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying, card: Rect) {
    let palette = app.palette;
    let fill = cover_colour(app, now);
    ui.painter().rect_filled(card, CornerRadius::same(6), fill);
    // The whole card opens Now Playing; its buttons, added later,
    // take their own taps.
    let open = ui.interact(card, Id::new("phone-mini-player"), Sense::click());
    open.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            gettext(app.locale, "Now playing"),
        )
    });
    let cover = Rect::from_min_size(
        pos2(card.left() + 8.0, card.center().y - 20.0),
        vec2(40.0, 40.0),
    );
    widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "phone-mini-player",
        app.small_art(now, cover.width()),
        cover,
        4.0,
    );

    // Buttons from the right: play, like, devices.
    let mut right = card.right() - 4.0;
    let mut slot = |width: f32| {
        let rect = Rect::from_min_max(pos2(right - width, card.top()), pos2(right, card.bottom()));
        right -= width;
        rect
    };
    let play = slot(46.0);
    let play_icon = if now.playing {
        Icon::PauseFilled
    } else {
        Icon::PlayFilled
    };
    if button_in(
        ui,
        play,
        play_icon,
        26.0,
        Color32::WHITE,
        &gettext(app.locale, if now.playing { "Pause" } else { "Play" }),
    )
    .clicked()
    {
        app.actions.push(Action::TogglePlay);
    }
    if !now.is_episode {
        add_button(app, ui, slot(40.0), 22.0, now, "phone-mini-playlists");
    }
    let device = slot(40.0);
    let (device_icon, device_colour) = device_look(app, now);
    let response = button_in(
        ui,
        device,
        device_icon,
        22.0,
        device_colour,
        &gettext(app.locale, "Connect to a device"),
    );
    remember_devices_button(ui, response.rect);
    if response.clicked() {
        app.actions.push(Action::ToggleDevicesPopup);
    }

    let text_left = cover.right() + 10.0;
    let text_right = right - 2.0;
    let painter = ui.painter().with_clip_rect(Rect::from_min_max(
        pos2(text_left, card.top()),
        pos2(text_right, card.bottom()),
    ));
    crate::bidi::paint_line(
        &painter,
        text_left,
        text_right,
        card.center().y - 9.0,
        &now.title,
        theme::semibold(13.5),
        Color32::WHITE,
    );
    let subtitle = device_subtitle(app, now);
    crate::bidi::paint_line(
        &painter,
        text_left,
        text_right,
        card.center().y + 9.0,
        &subtitle,
        theme::regular(12.0),
        if now.local {
            Color32::from_white_alpha(190)
        } else {
            palette.accent
        },
    );

    // How far into the song, along the card's bottom edge.
    let track = Rect::from_min_max(
        pos2(card.left() + 8.0, card.bottom() - 2.0),
        pos2(card.right() - 8.0, card.bottom()),
    );
    ui.painter()
        .rect_filled(track, CornerRadius::same(1), Color32::from_white_alpha(60));
    let done = progress(now);
    if done > 0.0 {
        let mut filled = track;
        filled.set_right(track.left() + track.width() * done);
        ui.painter()
            .rect_filled(filled, CornerRadius::same(1), Color32::WHITE);
    }
    if open.clicked() {
        app.actions.push(Action::SetPhonePlayer(true));
    }
}

/// The artists, or where the music plays when that is not this phone, as
/// Spotify's mini player shows it.
fn device_subtitle(app: &App, now: &NowPlaying) -> String {
    if now.local {
        return now.subtitle.clone();
    }
    match &now.device_name {
        Some(device) => gettext(app.locale, "Playing on {device}").replace("{device}", device),
        None => gettext(app.locale, "Playing on another device").into_owned(),
    }
}

/// The devices button's icon and colour: the playing device's own icon in
/// the accent colour while the music plays elsewhere.
fn device_look(app: &App, now: &NowPlaying) -> (Icon, Color32) {
    if now.local {
        (Icon::Speaker, Color32::from_white_alpha(220))
    } else {
        (
            now.device_kind
                .as_deref()
                .map_or(Icon::Speaker, super::devices::device_icon),
            app.palette.accent,
        )
    }
}

/// The devices list opens under the button that asked for it.
fn remember_devices_button(ui: &egui::Ui, rect: Rect) {
    ui.ctx().data_mut(|data| {
        data.insert_temp(Id::new(super::devices::BUTTON_RECT_ID), rect);
    });
}

fn progress(now: &NowPlaying) -> f32 {
    if now.duration_ms == 0 {
        0.0
    } else {
        (now.position_ms as f32 / now.duration_ms as f32).clamp(0.0, 1.0)
    }
}

/// Spotify's add button: a plus in a ring, or a green disc with a check
/// once the song is in Liked Songs.
fn saved_button(
    ui: &mut egui::Ui,
    rect: Rect,
    saved: bool,
    size: f32,
    palette: &theme::Palette,
    label: &str,
) -> egui::Response {
    let response = ui.interact(
        rect,
        Id::new(("phone-saved", rect.min.x as i32, rect.min.y as i32)),
        Sense::click(),
    );
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, saved, label));
    let mark = Rect::from_center_size(rect.center(), vec2(size, size));
    if saved {
        ui.painter()
            .circle_filled(mark.center(), size / 2.0, palette.accent);
        theme::paint_icon(
            ui,
            Icon::Check,
            mark.shrink(size * 0.18),
            size * 0.64,
            Color32::BLACK,
        );
    } else {
        theme::paint_icon(ui, Icon::CirclePlus, mark, size, Color32::WHITE);
    }
    response
}

/// An icon button centred in `rect`, which is also where it takes taps.
fn button_in(
    ui: &mut egui::Ui,
    rect: Rect,
    icon: Icon,
    size: f32,
    colour: Color32,
    label: &str,
) -> egui::Response {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
    ));
    theme::icon_button(&mut child, icon, size, colour, Color32::WHITE, label)
}

/// The top of a page that has no tab of its own: a way back. Home, Search
/// and Your Library draw their own headings.
pub(crate) fn top_bar(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let page = app.page().clone();
    match page {
        Page::Home => home_header(app, ui),
        Page::Search => search_header(app, ui),
        Page::Library => {}
        _ => {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), TOP_BAR_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.add_space(PAGE_PADDING - 6.0);
                    if theme::icon_button(
                        ui,
                        Icon::ChevronLeft,
                        26.0,
                        palette.text,
                        palette.text,
                        &gettext(app.locale, "Back"),
                    )
                    .clicked()
                    {
                        app.actions.push(if app.can_go_back() {
                            Action::Back
                        } else {
                            Action::Open(Page::Home)
                        });
                    }
                },
            );
        }
    }
}

/// Home's top: the account, then chips that pick which shelves show.
/// Music hides podcasts, as people have long asked of Spotify.
fn home_header(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(PAGE_PADDING);
        ui.spacing_mut().item_spacing.x = 8.0;
        super::topbar::account_button(app, ui);
        ui.add_space(4.0);
        for (shelves, label) in [
            (HomeShelves::All, gettext(app.locale, "All")),
            (HomeShelves::Music, gettext(app.locale, "Music")),
            (HomeShelves::Podcasts, gettext(app.locale, "Podcasts")),
        ] {
            if chip(ui, &palette, &label, app.home_shelves == shelves).clicked() {
                app.actions.push(Action::SetHomeShelves(shelves));
            }
        }
    });
    ui.add_space(10.0);
}

/// A filter chip: green while chosen, as Spotify's are.
pub(crate) fn chip(
    ui: &mut egui::Ui,
    palette: &theme::Palette,
    label: &str,
    on: bool,
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::regular(13.5), palette.text);
    let size = vec2(galley.size().x + 28.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, label));
    let (fill, text) = if on {
        (palette.accent, palette.on_accent)
    } else {
        (palette.surface_hover, palette.text)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(16), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        theme::regular(13.5),
        text,
    );
    response
}

/// Search's top: a heading and the field, the width of the page.
fn search_header(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(PAGE_PADDING - 2.0);
        super::topbar::account_button(app, ui);
        ui.add_space(4.0);
        theme::text(
            ui,
            gettext(app.locale, "Search"),
            theme::bold(24.0),
            palette.text,
        );
    });
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.add_space(PAGE_PADDING);
        let width = ui.available_width() - PAGE_PADDING;
        super::topbar::search_box(app, ui, width);
    });
    ui.add_space(16.0);
}

/// The full-screen player: the cover large, the song, the controls, where
/// it plays, and the lyrics below, on the cover's colour.
fn now_playing(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let colour = cover_colour(app, now);
    egui::CentralPanel::default()
        .frame(Frame::new().fill(palette.window))
        .show(ui, |ui| {
            let screen = ui.max_rect();
            widgets::paint_vertical_gradient(
                ui,
                Rect::from_min_max(
                    screen.min,
                    pos2(screen.right(), screen.top() + screen.height() * 0.8),
                ),
                colour,
                palette.window,
            );
            egui::ScrollArea::vertical()
                .id_salt("phone-player")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin {
                            left: 24,
                            right: 24,
                            top: 4,
                            bottom: 24,
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            player_header(app, ui);
                            ui.add_space(18.0);
                            let side = ui.available_width();
                            let (art, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                            widgets::playing_cover(
                                ui,
                                &palette,
                                app.backend.art(),
                                "phone-player",
                                app.small_art(now, side),
                                art,
                                4.0,
                            );
                            ui.add_space(16.0);
                            song_row(app, ui, now);
                            ui.add_space(8.0);
                            seek(app, ui, now);
                            ui.add_space(6.0);
                            transport(app, ui, now);
                            ui.add_space(10.0);
                            device_row(app, ui, now);
                            ui.add_space(20.0);
                            lyrics_card(app, ui, colour);
                        });
                });
        });
}

/// Close on the left, where the songs come from in the middle.
fn player_header(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    if button_in(
        ui,
        Rect::from_min_size(row.min - vec2(8.0, 0.0), vec2(44.0, 44.0)),
        Icon::ChevronDown,
        26.0,
        Color32::WHITE,
        &gettext(app.locale, "Close"),
    )
    .clicked()
    {
        app.actions.push(Action::SetPhonePlayer(false));
    }
    // The song's own menu, as Spotify keeps it top right.
    let more = Rect::from_min_size(pos2(row.right() - 36.0, row.top()), vec2(44.0, 44.0));
    let response = button_in(
        ui,
        more,
        Icon::EllipsisVertical,
        24.0,
        Color32::WHITE,
        &gettext(app.locale, "More options"),
    );
    if let Some(item) = app.now_playing_item() {
        egui::Popup::menu(&response)
            .id(Id::new("phone-player-menu"))
            .frame(widgets::menu_frame(&palette))
            .show(|ui| widgets::item_menu(ui, app, &item, None, None));
    }
    let Some(from) = app.playing_from() else {
        return;
    };
    // Spotify names what kind of thing the songs come from.
    let heading = match &from.page {
        Some(Page::Playlist(_) | Page::LikedSongs) => gettext(app.locale, "Playing from Playlist"),
        Some(Page::Album(_)) => gettext(app.locale, "Playing from Album"),
        Some(Page::Artist(_)) => gettext(app.locale, "Playing from Artist"),
        Some(Page::Show(_)) => gettext(app.locale, "Playing from Podcast"),
        Some(Page::Radio(_)) => gettext(app.locale, "Playing from Radio"),
        _ => gettext(app.locale, "Playing from"),
    };
    let middle = Rect::from_min_max(
        pos2(row.left() + 44.0, row.top()),
        pos2(row.right() - 44.0, row.bottom()),
    );
    let painter = ui.painter().with_clip_rect(middle);
    painter.text(
        pos2(middle.center().x, middle.center().y - 8.0),
        Align2::CENTER_CENTER,
        heading,
        theme::regular(11.5),
        Color32::from_white_alpha(220),
    );
    painter.text(
        pos2(middle.center().x, middle.center().y + 8.0),
        Align2::CENTER_CENTER,
        &from.name,
        theme::bold(13.0),
        palette.text,
    );
    if let Some(page) = from.page
        && ui
            .interact(middle, Id::new("phone-player-from"), Sense::click())
            .clicked()
    {
        app.actions.push(Action::Open(page));
    }
}

/// The title and artists, and Spotify's add button.
fn song_row(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let buttons = if now.is_episode { 0.0 } else { 48.0 };
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, 50.0), Sense::hover());
    let text = Rect::from_min_max(row.min, pos2(row.right() - buttons, row.bottom()));
    let mut text_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(text)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    text_ui.set_clip_rect(text.intersect(ui.clip_rect()));
    text_ui.spacing_mut().item_spacing.y = 3.0;
    if theme::link(&mut text_ui, &now.title, theme::bold(22.0), palette.text).clicked() {
        if let Some(id) = &now.album_id {
            app.actions.push(Action::Open(Page::Album(id.clone())));
        } else if let Some(id) = &now.show_id {
            app.actions.push(Action::Open(Page::Show(id.clone())));
        }
    }
    text_ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let soft = Color32::from_white_alpha(200);
        if now.artists.is_empty() {
            theme::text(ui, &now.subtitle, theme::regular(16.0), soft);
        }
        for (index, artist) in now.artists.iter().enumerate() {
            if index > 0 {
                theme::text(ui, ", ", theme::regular(16.0), soft);
            }
            if theme::link(ui, &artist.name, theme::regular(16.0), soft).clicked()
                && let Some(id) = &artist.id
            {
                app.actions.push(Action::Open(Page::Artist(id.clone())));
            }
        }
    });
    if now.is_episode {
        return;
    }
    let add = Rect::from_min_size(
        pos2(row.right() - 38.0, row.center().y - 22.0),
        vec2(44.0, 44.0),
    );
    add_button(app, ui, add, 28.0, now, "phone-player-playlists");
}

/// Spotify's add button: the first tap saves the song to Liked Songs; once
/// saved, a tap opens the playlists to keep it in, Liked Songs among them.
fn add_button(
    app: &mut App,
    ui: &mut egui::Ui,
    rect: Rect,
    size: f32,
    now: &NowPlaying,
    popup: &str,
) {
    let palette = app.palette;
    let saved = app.is_saved(&now.uri).unwrap_or(false);
    let popup_id = Id::new(popup);
    let label = if saved {
        gettext(app.locale, "Add to playlist")
    } else {
        gettext(app.locale, "Save to Liked Songs")
    };
    let response = saved_button(ui, rect, saved, size, &palette, &label);
    // The list stays open while the song is taken out of Liked Songs in it.
    if saved || egui::Popup::is_id_open(ui.ctx(), popup_id) {
        if let Some(item) = app.now_playing_item() {
            super::player_bar::playlist_checklist(app, ui, &response, &item, &now.uri, popup_id);
        }
    } else if response.clicked() {
        app.actions.push(Action::ToggleSaved(now.uri.clone()));
    }
}

fn seek(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let width = ui.available_width();
    let fraction = progress(now);
    match widgets::thin_slider(
        ui,
        &palette,
        Id::new("phone-seek"),
        &gettext(app.locale, "Playback position (%)"),
        fraction,
        width,
        None,
    ) {
        widgets::SliderEvent::Dragging(value) => app.seek_preview = Some(value),
        widgets::SliderEvent::Committed(value) => {
            app.seek_preview = None;
            if now.duration_ms > 0 {
                app.actions
                    .push(Action::Seek((value * now.duration_ms as f32) as u32));
            }
        }
        widgets::SliderEvent::None => {}
    }
    let shown = match app.seek_preview {
        Some(fraction) => (fraction * now.duration_ms as f32) as u32,
        None => now.position_ms,
    };
    let (row, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
    let soft = Color32::from_white_alpha(190);
    ui.painter().text(
        row.left_center(),
        Align2::LEFT_CENTER,
        crate::util::format_duration_ms(shown),
        theme::regular(11.5),
        soft,
    );
    ui.painter().text(
        row.right_center(),
        Align2::RIGHT_CENTER,
        crate::util::format_duration_ms(now.duration_ms),
        theme::regular(11.5),
        soft,
    );
}

/// Shuffle, previous, play, next, repeat, spread across the screen.
fn transport(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, 72.0), Sense::hover());
    let cell = |index: usize, size: f32| {
        let step = (row.width() - size) / 4.0;
        let x = row.left() + size / 2.0 + step * index as f32;
        Rect::from_center_size(pos2(x, row.center().y), vec2(size, size))
    };
    let shuffle_colour = if now.shuffle {
        palette.accent
    } else {
        Color32::WHITE
    };
    if button_in(
        ui,
        cell(0, 44.0),
        Icon::Shuffle,
        24.0,
        shuffle_colour,
        &gettext(app.locale, "Shuffle"),
    )
    .clicked()
    {
        app.actions.push(Action::ToggleShuffle);
    }
    if button_in(
        ui,
        cell(1, 52.0),
        Icon::SkipBackFilled,
        32.0,
        Color32::WHITE,
        &gettext(app.locale, "Previous"),
    )
    .clicked()
    {
        app.actions.push(Action::Previous);
    }
    let disc = Rect::from_center_size(row.center(), vec2(66.0, 66.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(disc).layout(
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
    ));
    if now.loading || app.any_play_pending() {
        theme::circle_spinner(
            &mut child,
            66.0,
            Color32::WHITE,
            Color32::BLACK,
            &gettext(app.locale, "Loading…"),
        );
    } else if theme::circle_button(
        &mut child,
        if now.playing {
            Icon::PauseFilled
        } else {
            Icon::PlayFilled
        },
        66.0,
        Color32::WHITE,
        Color32::WHITE,
        Color32::BLACK,
        &gettext(app.locale, if now.playing { "Pause" } else { "Play" }),
    )
    .clicked()
    {
        app.actions.push(Action::TogglePlay);
    }
    if button_in(
        ui,
        cell(3, 52.0),
        Icon::SkipForwardFilled,
        32.0,
        Color32::WHITE,
        &gettext(app.locale, "Next"),
    )
    .clicked()
    {
        app.actions.push(Action::Next);
    }
    let (icon, colour) = match now.repeat {
        RepeatMode::Off => (Icon::Repeat, Color32::WHITE),
        RepeatMode::Context => (Icon::Repeat, palette.accent),
        RepeatMode::Track => (Icon::Repeat1, palette.accent),
    };
    if button_in(
        ui,
        cell(4, 44.0),
        icon,
        24.0,
        colour,
        &gettext(app.locale, "Repeat"),
    )
    .clicked()
    {
        app.actions.push(Action::CycleRepeat);
    }
}

/// Where the music plays, which opens the devices list, and the queue.
fn device_row(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let width = ui.available_width();
    let (row, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    let (icon, _) = device_look(app, now);
    let label = if now.local {
        gettext(app.locale, "This phone").into_owned()
    } else {
        now.device_name
            .clone()
            .unwrap_or_else(|| gettext(app.locale, "Another device").into_owned())
    };
    // As in Spotify, only music playing elsewhere is named, in green; this
    // phone's own shows the icon alone, in white.
    let colour = if now.local {
        Color32::WHITE
    } else {
        palette.accent
    };
    let shown = if now.local {
        String::new()
    } else {
        label.clone()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(shown, theme::medium(12.5), colour);
    let device = Rect::from_min_size(
        row.min,
        vec2((galley.size().x + 30.0).min(width - 52.0), row.height()),
    );
    let response = ui.interact(device, Id::new("phone-player-device"), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    theme::paint_icon(
        ui,
        icon,
        Rect::from_center_size(
            pos2(device.left() + 10.0, device.center().y),
            vec2(22.0, 22.0),
        ),
        20.0,
        colour,
    );
    ui.painter().with_clip_rect(device).galley(
        pos2(
            device.left() + 26.0,
            device.center().y - galley.size().y / 2.0,
        ),
        galley,
        colour,
    );
    remember_devices_button(ui, device);
    if response.clicked() {
        app.actions.push(Action::ToggleDevicesPopup);
    }
    let queue = Rect::from_min_size(pos2(row.right() - 40.0, row.top()), vec2(44.0, 40.0));
    if button_in(
        ui,
        queue,
        Icon::ListMusic,
        22.0,
        Color32::WHITE,
        &gettext(app.locale, "Queue"),
    )
    .clicked()
    {
        app.actions.push(Action::Open(Page::Queue));
    }
}

/// The lyrics in a card of the cover's colour, following the song.
/// How much lighter than the page the lyrics card is, in linear light: twice
/// the deep shade still reads white text at better than 7:1.
const CARD_LIFT: f32 = 2.0;

fn lyrics_card(app: &mut App, ui: &mut egui::Ui, colour: Color32) {
    let palette = app.palette;
    let fill = if colour == palette.surface {
        palette.surface_hover
    } else {
        // The same hue a step lighter, as blending toward white greys it.
        let linear = egui::Rgba::from(colour) * CARD_LIFT;
        Color32::from(egui::Rgba::from_rgb(linear.r(), linear.g(), linear.b()))
    };
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::text(
                    ui,
                    gettext(app.locale, "Lyrics"),
                    theme::bold(15.0),
                    palette.text,
                );
                // After a scroll, a way back to following the song.
                let loaded = matches!(&app.lyrics, Loadable::Loaded(Some(_)));
                if loaded && !app.lyrics_following {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::pill_button(
                            ui,
                            &palette,
                            &pgettext(app.locale, "lyrics", "Follow"),
                            false,
                        )
                        .clicked()
                        {
                            app.actions.push(Action::FollowLyrics);
                        }
                    });
                }
            });
            ui.add_space(8.0);
            ui.allocate_ui(vec2(ui.available_width(), 340.0), |ui| {
                ui.set_height(340.0);
                super::lyrics::contents(app, ui);
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(colour: Color32) -> f32 {
        let linear = egui::Rgba::from(colour);
        0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
    }

    #[test]
    fn a_bright_cover_colour_deepens_and_keeps_its_hue() {
        let orange = Color32::from_rgb(240, 140, 60);
        let deepened = deep(orange);
        assert!(luminance(deepened) <= DEEP_CEILING + 0.001);
        assert!(deepened.r() > deepened.g() && deepened.g() > deepened.b());
        let already = Color32::from_rgb(40, 20, 10);
        assert_eq!(deep(already), already);
    }

    #[test]
    fn the_most_colourful_cover_colour_wins_over_greys() {
        let colours = [[90, 90, 92], [200, 120, 50], [30, 60, 40]];
        assert_eq!(vivid(&colours), Some(Color32::from_rgb(200, 120, 50)));
        assert_eq!(vivid(&[[90, 90, 92], [20, 22, 25]]), None);
    }

    #[test]
    fn the_player_is_dark_in_the_light_theme() {
        let dark = theme::Palette::phone_dark();
        assert_eq!(player_palette(dark), dark);
        assert_eq!(
            player_palette(theme::Palette::dark()),
            theme::Palette::dark()
        );
        let light = theme::Palette::light();
        let player = player_palette(light);
        assert!(player.dark);
        assert_eq!(player, dark, "the light theme's own accent is for light");
        assert!(luminance(player.surface) <= DEEP_CEILING);
        let own = theme::Palette {
            accent: Color32::from_rgb(200, 40, 90),
            ..light
        };
        assert_eq!(player_palette(own).accent, own.accent);
        assert_eq!(player_palette(own).window, dark.window);
    }

    #[test]
    fn a_dull_cover_hue_is_shown_rich() {
        // The palette read from "Why We Lose", an orange sunset cover: a
        // lavender grey and a dull brown.
        let colour = vivid(&[[118, 115, 131], [71, 57, 50]]).unwrap();
        let hsva = egui::ecolor::Hsva::from(colour);
        assert!(hsva.s >= MIN_SATURATION - 0.02, "{colour:?}");
        assert!(
            colour.r() > colour.g() && colour.g() > colour.b(),
            "{colour:?}"
        );
    }

    #[test]
    fn a_faint_fallback_tint_is_shown_rich_and_a_grey_stays_grey() {
        // The tint the phone fell back to for "Why We Lose": a washed brown.
        let colour = rich(Color32::from_rgb(0x47, 0x35, 0x2c));
        let hsva = egui::ecolor::Hsva::from(colour);
        assert!(hsva.s >= MIN_SATURATION - 0.02, "{colour:?}");
        assert!(colour.r() > colour.g() && colour.g() > colour.b());
        let grey = Color32::from_rgb(0x40, 0x40, 0x40);
        assert_eq!(rich(grey), grey);
    }

    /// Presses and lets go at `at` on a 412 by 880 screen.
    fn tap(app: &mut App, ctx: &egui::Context, at: egui::Pos2) {
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 880.0));
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        // Two frames first: egui lays a new floating area out unseen once
        // before it takes the pointer.
        for events in [
            Vec::new(),
            Vec::new(),
            vec![egui::Event::PointerMoved(at), press(true)],
            vec![press(false)],
        ] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| show(app, ui),
            );
            output.textures_delta.clear();
        }
    }

    #[cfg(feature = "demo")]
    #[test]
    fn a_category_tile_searches_that_categorys_playlists() {
        let (mut app, ctx, root) = demo_phone("phone-browse-tiles");
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 880.0));
        // Inside the first tile whether or not a "Browse all" heading
        // sits above the grid.
        let at = egui::pos2(50.0, 90.0);
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for events in [
            Vec::new(),
            vec![egui::Event::PointerMoved(at), press(true)],
            vec![press(false)],
        ] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| super::super::search::browse_all(&mut app, ui),
            );
            output.textures_delta.clear();
        }
        let actions = std::mem::take(&mut app.actions);
        assert!(
            matches!(
                actions.as_slice(),
                [
                    Action::SetSearchFilter(crate::model::SearchFilter::Playlists),
                    Action::Search(name),
                ] if name == "Music"
            ),
            "{actions:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn spotifys_browse_categories_answer_reads_in_order() {
        let answer: crate::api::models::Categories = serde_json::from_str(
            r#"{"categories":{"items":[
                {"id":"0JQ5DAqbMKFQ00XGBls6ym","name":"Hip-Hop","icons":[{"url":"https://i.scdn.co/image/a","width":274,"height":274}]},
                null,
                {"id":"0JQ5DAqbMKFEC4WFtoNRpw","name":"Pop","icons":null}
            ],"total":2}}"#,
        )
        .unwrap();
        let names: Vec<_> = answer
            .categories
            .items
            .iter()
            .map(|category| category.name.as_str())
            .collect();
        assert_eq!(names, ["Hip-Hop", "Pop"]);
        assert_eq!(answer.categories.items[0].icons.len(), 1);
        assert!(answer.categories.items[1].icons.is_empty());
    }

    #[test]
    fn the_search_tab_opens_search_and_leaves_the_keyboard_down() {
        let (mut app, ctx, root) = demo_phone("phone-search-tab");
        // The second of four tabs along the bottom.
        let search_tab = egui::pos2(412.0 / 8.0 * 3.0, 880.0 - TABS_HEIGHT / 2.0);
        tap(&mut app, &ctx, search_tab);
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::Open(Page::Search))),
            "{:?}",
            app.actions
        );
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::FocusSearch)),
            "{:?}",
            app.actions
        );
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        tap(&mut app, &ctx, search_tab);
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::FocusSearch)),
            "a second tap on Search asks for the keyboard: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_add_button_saves_first_then_offers_the_playlists() {
        let (mut app, ctx, root) = demo_phone("phone-add");
        let uri = app.now_playing().expect("the demo plays a song").uri;
        // The mini player's add button: left of the play button, on the card.
        let card_right = 412.0 - MINI_SIDE - 4.0;
        let add = egui::pos2(
            card_right - 46.0 - 20.0,
            880.0 - TABS_HEIGHT - MINI_GAP - MINI_HEIGHT / 2.0,
        );
        app.saved.insert(uri.clone(), false);
        tap(&mut app, &ctx, add);
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::ToggleSaved(saved) if *saved == uri)),
            "{:?}",
            app.actions
        );
        assert!(!egui::Popup::is_id_open(
            &ctx,
            Id::new("phone-mini-playlists")
        ));
        app.actions.clear();
        app.saved.insert(uri.clone(), true);
        tap(&mut app, &ctx, add);
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::ToggleSaved(_))),
            "a saved song's button opens the playlists: {:?}",
            app.actions
        );
        assert!(egui::Popup::is_id_open(
            &ctx,
            Id::new("phone-mini-playlists")
        ));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn only_the_tabs_own_pages_light_a_tab() {
        assert!(tab_of(&Page::Home) == Some(Tab::Home));
        assert!(tab_of(&Page::Search) == Some(Tab::Search));
        assert!(tab_of(&Page::Library) == Some(Tab::Library));
        assert!(tab_of(&Page::Playlist("pl1".into())).is_none());
    }

    /// The texts drawn by a frame of the phone's layout.
    #[cfg(feature = "demo")]
    fn drawn(app: &mut App, ctx: &egui::Context) -> Vec<String> {
        fn walk(shape: &egui::epaint::Shape, found: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(text) => found.push(text.galley.job.text.clone()),
                egui::epaint::Shape::Vec(shapes) => {
                    shapes.iter().for_each(|shape| walk(shape, found))
                }
                _ => {}
            }
        }
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 880.0))),
            ..Default::default()
        };
        let mut found = Vec::new();
        for _ in 0..2 {
            found.clear();
            let mut output = ctx.run_ui(input.clone(), |ui| show(app, ui));
            output.textures_delta.clear();
            for clipped in &output.shapes {
                walk(&clipped.shape, &mut found);
            }
        }
        found
    }

    /// The tabs, the mini player and Now Playing, with the demo's song
    /// playing: Library is a page of its own, the mini player opens Now
    /// Playing, which hides the tabs and offers like and add apart.
    /// The demo's account and song, drawn on a phone; its files go under
    /// the returned folder.
    #[cfg(feature = "demo")]
    fn demo_phone(name: &str) -> (App, egui::Context, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("spotifast-{name}-{}", std::process::id()));
        let mut app = App::new(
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
        );
        crate::demo::populate(&mut app);
        let ctx = egui::Context::default();
        app.attach(&ctx);
        (app, ctx, root)
    }

    #[cfg(feature = "demo")]
    #[test]
    fn the_phone_shows_tabs_a_mini_player_and_now_playing() {
        let (mut app, ctx, root) = demo_phone("phone");
        let title = app.now_playing().expect("the demo plays a song").title;

        let home = drawn(&mut app, &ctx);
        for label in [
            "Home",
            "Search",
            "Your Library",
            "Create",
            "All",
            "Music",
            "Podcasts",
        ] {
            assert!(home.iter().any(|text| text == label), "{label}: {home:?}");
        }
        assert!(home.contains(&title), "{home:?}");

        app.open(Page::Library);
        let library = drawn(&mut app, &ctx);
        assert!(
            library
                .iter()
                .filter(|text| *text == "Your Library")
                .count()
                >= 2
        );
        assert!(
            library.iter().any(|text| text == "Liked Songs"),
            "{library:?}"
        );

        app.set_phone_player(true);
        let player = drawn(&mut app, &ctx);
        assert!(player.contains(&title));
        assert!(player.iter().any(|text| text == "Lyrics"), "{player:?}");
        assert!(
            !player.iter().any(|text| text == "Your Library"),
            "Now Playing covers the tabs: {player:?}"
        );
        assert!(app.back_pressed());
        assert!(!app.phone_player_open);
        let _ = std::fs::remove_dir_all(root);
    }

    /// After a scroll, the lyrics card's Follow button takes untimed lyrics
    /// back to following the song.
    #[cfg(feature = "demo")]
    #[test]
    fn the_lyrics_cards_follow_button_resumes_following() {
        let (mut app, ctx, root) = demo_phone("phone-follow");
        app.set_phone_player(true);
        app.lyrics = Loadable::Loaded(Some(crate::lyrics::Lyrics {
            lines: ["One", "Two", "Three"]
                .map(|text| crate::lyrics::Line {
                    at_ms: None,
                    text: text.into(),
                })
                .into(),
            synced: false,
            instrumental: false,
        }));
        app.lyrics_following = false;
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 1600.0));
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| show(app, ui),
            );
            output.textures_delta.clear();
            let mut follow = None;
            for clipped in &output.shapes {
                if let egui::epaint::Shape::Text(text) = &clipped.shape
                    && text.galley.job.text == "Follow"
                {
                    follow = Some(text.visual_bounding_rect().center());
                }
            }
            follow
        };
        frame(&mut app, Vec::new());
        let at = frame(&mut app, Vec::new()).expect("Follow shows while not following");
        app.actions.clear();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(at), press(true)]);
        frame(&mut app, vec![press(false)]);
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::FollowLyrics)),
            "{:?}",
            app.actions
        );
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        assert!(app.lyrics_following);
        app.actions.clear();
        assert!(frame(&mut app, Vec::new()).is_none(), "Follow hides again");
        let _ = std::fs::remove_dir_all(root);
    }
}
