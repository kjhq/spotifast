//! The phone's layout, after Spotify's Android app (see DESIGN.md): three
//! tabs along the bottom, a mini player above them tinted by the cover, and
//! a full-screen Now Playing that scrolls down into the lyrics. The pages
//! themselves are the desktop's, under a slimmer top bar.

use super::widgets::PhoneSheet as _;
use std::sync::OnceLock;

use egui::{Align2, Color32, CornerRadius, Frame, Id, Margin, Rect, Sense, UiBuilder, pos2, vec2};

use crate::app::{App, NowPlaying};
use crate::i18n::{gettext, ngettext, pgettext};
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
pub(crate) const TOP_BAR_HEIGHT: f32 = 48.0;

/// Whether the window is a phone's: always on Android, and on a computer
/// when `SPOTIFAST_PHONE` is set, to try the layout without a phone.
pub(crate) fn enabled() -> bool {
    #[cfg(test)]
    if TEST_PHONE.with(std::cell::Cell::get) {
        return true;
    }
    static PHONE: OnceLock<bool> = OnceLock::new();
    *PHONE.get_or_init(|| {
        cfg!(target_os = "android") || std::env::var_os("SPOTIFAST_PHONE").is_some()
    })
}

#[cfg(test)]
thread_local! {
    /// A test's own phone switch: each test runs on its own thread, so
    /// phone tests take the phone's paths while the others keep the
    /// computer's.
    static TEST_PHONE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Makes this test thread lay out the phone's way.
#[cfg(test)]
pub(crate) fn force_for_test(on: bool) {
    TEST_PHONE.with(|phone| phone.set(on));
}

/// What the tabs and the mini player take from the bottom of the screen,
/// for the toasts to clear.
pub(crate) fn bottom_height(app: &App, ctx: &egui::Context) -> f32 {
    if app.phone_player_open || typing(ctx) {
        return 0.0;
    }
    if matches!(app.page(), Page::Queue) {
        return QUEUE_FOOT;
    }
    let mini = if app.now_playing().is_some() {
        MINI_HEIGHT + MINI_GAP
    } else {
        0.0
    };
    TABS_HEIGHT + mini
}

/// Whether a text field has the keyboard. The tabs and the mini player
/// then step aside, as in Spotify's app, and leave the room above the
/// keyboard to what is typed and found.
fn typing(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(typing_id()))
        .unwrap_or(false)
}

fn typing_id() -> Id {
    Id::new("phone-typing")
}

/// The screen the phone layout fills, for sheets that open from its foot.
pub(crate) fn screen(ctx: &egui::Context) -> Rect {
    ctx.data(|data| data.get_temp::<Rect>(screen_id()))
        .unwrap_or_else(|| ctx.content_rect())
}

fn screen_id() -> Id {
    Id::new("phone-screen")
}

/// The colour at the top of the screen this frame, which the status bar
/// above it takes on Android.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn top_colour(ctx: &egui::Context) -> Option<Color32> {
    ctx.data(|data| data.get_temp::<Color32>(top_colour_id()))
}

pub(crate) fn set_top_colour(ctx: &egui::Context, colour: Color32) {
    ctx.data_mut(|data| data.insert_temp(top_colour_id(), colour));
}

fn top_colour_id() -> Id {
    Id::new("phone-top-colour")
}

/// The dimming over the whole screen under an open sheet, which the
/// status bar takes too, as Spotify's does.
pub(crate) const SCRIM: Color32 = Color32::from_black_alpha(150);

fn dimmed_id() -> Id {
    Id::new("phone-top-dimmed")
}

/// Marks this frame's screen as dimmed under a sheet.
pub(crate) fn dim_top(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(dimmed_id(), true));
}

/// The colour the status bar takes this frame: the top of the screen,
/// dimmed with it under a sheet.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn status_bar_colour(ctx: &egui::Context) -> Option<Color32> {
    let colour = top_colour(ctx)?;
    let dimmed = ctx.data(|data| data.get_temp::<bool>(dimmed_id()).unwrap_or(false));
    Some(if dimmed {
        colour.blend(SCRIM).to_opaque()
    } else {
        colour
    })
}

pub(crate) fn show(app: &mut App, ui: &mut egui::Ui) {
    super::touch::update(ui.ctx());
    let screen = ui.max_rect();
    ui.ctx()
        .data_mut(|data| data.insert_temp(screen_id(), screen));
    set_top_colour(ui.ctx(), app.palette.window);
    ui.ctx()
        .data_mut(|data| data.insert_temp(dimmed_id(), false));
    // On Android only while the keyboard is up: with a hardware keyboard
    // the tabs stay, and a tap meant for them never lands on the page.
    let keyboard = ui.ctx().data(|data| {
        data.get_temp::<bool>(Id::new(super::KEYBOARD_SHOWN_ID))
            .unwrap_or(true)
    });
    let typing = ui.ctx().text_edit_focused() && keyboard;
    ui.ctx()
        .data_mut(|data| data.insert_temp(typing_id(), typing));
    let now = app.now_playing();
    if app.phone_player_open {
        if let Some(now) = &now {
            // Now Playing is always dark, as its controls are white.
            let palette = app.palette;
            app.palette = player_palette(palette);
            now_playing(app, ui, now);
            sleep_timer_sheet(app, ui.ctx());
            app.palette = palette;
            return;
        }
        app.actions.push(Action::SetPhonePlayer(false));
    }
    super::page_panel(app, ui, true);
    if typing {
        return;
    }
    if matches!(app.page(), Page::Queue) {
        queue_foot(app, ui.ctx(), screen, now.as_ref());
        sleep_timer_sheet(app, ui.ctx());
    } else {
        bottom_bar(app, ui.ctx(), screen, now.as_ref());
    }
}

/// The height of the queue's foot.
const QUEUE_FOOT: f32 = 72.0;

/// Spotify's queue is a screen of the player's: no tabs or mini player,
/// and shuffle and repeat, named, at its foot.
fn queue_foot(app: &mut App, ctx: &egui::Context, screen: Rect, now: Option<&NowPlaying>) {
    let palette = app.palette;
    let foot = Rect::from_min_max(
        pos2(screen.left(), screen.bottom() - QUEUE_FOOT),
        screen.max,
    );
    let lead = Rect::from_min_max(
        pos2(screen.left(), foot.top() - FADE_LEAD),
        pos2(screen.right(), foot.top()),
    );
    egui::Area::new(Id::new("phone-queue-fade"))
        .order(egui::Order::Middle)
        .fixed_pos(lead.min)
        .constrain(false)
        .interactable(false)
        .show(ctx, |ui| {
            widgets::paint_vertical_gradient(
                ui,
                lead,
                palette.window.gamma_multiply(0.0),
                palette.window,
            );
        });
    egui::Area::new(Id::new("phone-queue-foot"))
        .order(egui::Order::Middle)
        .fixed_pos(foot.min)
        .constrain(false)
        .show(ctx, |ui| {
            ui.expand_to_include_rect(foot);
            ui.painter().rect_filled(foot, 0.0, palette.window);
            let Some(now) = now else {
                return;
            };
            let (repeat_icon, repeat_on) = match now.repeat {
                RepeatMode::Off => (Icon::Repeat, false),
                RepeatMode::Context => (Icon::Repeat, true),
                RepeatMode::Track => (Icon::Repeat1, true),
            };
            let timer_on = app.sleep_timer.is_some();
            let buttons = [
                (
                    Icon::Shuffle,
                    now.shuffle,
                    gettext(app.locale, "Shuffle"),
                    Some(Action::ToggleShuffle),
                ),
                (
                    repeat_icon,
                    repeat_on,
                    gettext(app.locale, "Repeat"),
                    Some(Action::CycleRepeat),
                ),
                // Spotify's sleep timer, which opens its choices.
                (Icon::Moon, timer_on, gettext(app.locale, "Timer"), None),
            ];
            let count = buttons.len() as f32;
            let width = 96.0;
            for (index, (icon, on, label, action)) in buttons.into_iter().enumerate() {
                let x = foot.left() + foot.width() * ((index as f32 + 0.5) / count);
                let cell = Rect::from_center_size(pos2(x, foot.center().y), vec2(width, 56.0));
                let response =
                    ui.interact(cell, Id::new(("phone-queue-foot", index)), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, label.as_ref())
                });
                let colour = if on { palette.accent } else { palette.text };
                theme::paint_icon(
                    ui,
                    icon,
                    Rect::from_center_size(pos2(x, cell.top() + 17.0), vec2(26.0, 26.0)),
                    24.0,
                    colour,
                );
                ui.painter().text(
                    pos2(x, cell.top() + 42.0),
                    Align2::CENTER_CENTER,
                    label.as_ref(),
                    theme::medium(11.5),
                    colour,
                );
                match action {
                    Some(action) if response.clicked() => app.actions.push(action),
                    Some(_) => {}
                    None if response.clicked() => egui::Popup::open_id(ui.ctx(), sleep_sheet_id()),
                    None => {}
                }
            }
        });
}

/// The sleep timer sheet's popup id.
fn sleep_sheet_id() -> Id {
    Id::new("phone-sleep-timer")
}

/// Spotify's sleep timer choices, in a sheet; with a timer set, a way to
/// turn it off first.
fn sleep_timer_sheet(app: &mut App, ctx: &egui::Context) {
    use crate::model::SleepChoice;
    let id = sleep_sheet_id();
    if !egui::Popup::is_id_open(ctx, id) {
        return;
    }
    let palette = app.palette;
    let locale = app.locale;
    let on = app.sleep_timer.is_some();
    // Opened by id, from the queue's foot or the player's menu; the sheet
    // places itself across the foot of the screen.
    egui::Popup::new(
        id,
        ctx.clone(),
        egui::PopupAnchor::Position(egui::Pos2::ZERO),
        egui::LayerId::background(),
    )
    .kind(egui::PopupKind::Menu)
    .layout(egui::Layout::top_down_justified(egui::Align::Min))
    .style(egui::containers::menu::menu_style)
    .open_memory(None)
    .frame(widgets::menu_frame(&palette))
    .phone_sheet(&palette)
    .show_sheet(|ui| {
        widgets::sheet_title(ui, &palette, &gettext(locale, "Sleep timer"));
        if on && widgets::sheet_choice(ui, &palette, &gettext(locale, "Turn off timer"), false) {
            app.actions.push(Action::SetSleepTimer(None));
        }
        for minutes in [5, 10, 15, 30, 45] {
            let label = ngettext(locale, "{count} minute", "{count} minutes", minutes)
                .replace("{count}", &minutes.to_string());
            if widgets::sheet_choice(ui, &palette, &label, false) {
                app.actions
                    .push(Action::SetSleepTimer(Some(SleepChoice::Minutes(minutes))));
            }
        }
        if widgets::sheet_choice(ui, &palette, &gettext(locale, "1 hour"), false) {
            app.actions
                .push(Action::SetSleepTimer(Some(SleepChoice::Minutes(60))));
        }
        if widgets::sheet_choice(ui, &palette, &gettext(locale, "End of song"), false) {
            app.actions
                .push(Action::SetSleepTimer(Some(SleepChoice::EndOfTrack)));
        }
    });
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
        .constrain(false)
        .interactable(false)
        .show(ctx, |ui| {
            widgets::paint_vertical_gradient(ui, lead, shade(0.0), shade(0.6));
        });
    // Pinned where it is drawn: egui otherwise keeps an area on screen by
    // the size it remembers, and a first frame laid out tall left the bar's
    // box reaching halfway up the page, where it swallowed every swipe.
    egui::Area::new(Id::new("phone-bottom-bar"))
        .order(egui::Order::Middle)
        .fixed_pos(pos2(screen.left(), top))
        .constrain(false)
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

/// The tab lit while `app` shows its page: the page's own, or for a page
/// opened from a tab, as a playlist from Your Library, the tab it was
/// opened from, as Spotify keeps it lit.
fn lit_tab(app: &App) -> Option<Tab> {
    app.history[..=app.history_index.min(app.history.len().saturating_sub(1))]
        .iter()
        .rev()
        .find_map(tab_of)
}

fn tabs(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let palette = app.palette;
    let current = tab_of(app.page());
    let lit = lit_tab(app);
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
                lit == Some(tab),
                label.as_ref(),
            )
        });
        let colour = if lit == Some(tab) {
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

/// How far a finger must travel on the mini player to change the song or
/// open the player.
const MINI_SWIPE: f32 = 56.0;

fn mini_player(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying, card: Rect) {
    let palette = app.palette;
    let fill = cover_colour(app, now);
    ui.painter().rect_filled(card, CornerRadius::same(6), fill);
    // The whole card opens Now Playing; its buttons, added later,
    // take their own taps. A sideways swipe changes the song, as in
    // Spotify, and the song slides with the finger on the way.
    let open = ui.interact(card, Id::new("phone-mini-player"), Sense::click_and_drag());
    let slide_id = Id::new("phone-mini-player-slide");
    let mut slide = 0.0;
    if open.dragged()
        && let Some(drag) = open.total_drag_delta()
    {
        let sideways = if drag.x.abs() > drag.y.abs() {
            drag.x
        } else {
            0.0
        };
        // Where the drag began, to judge it where the finger lifts.
        if let Some(origin) = ui.input(|input| input.pointer.press_origin()) {
            ui.ctx().data_mut(|data| data.insert_temp(slide_id, origin));
        }
        slide = sideways.clamp(-card.width() * 0.5, card.width() * 0.5);
    }
    if open.drag_stopped() {
        let origin = ui
            .ctx()
            .data_mut(|data| data.remove_temp::<egui::Pos2>(slide_id));
        // Let go back where it began, or cancelled, it does nothing.
        let drag = origin
            .zip(super::touch::lifted_at(ui.ctx()))
            .map(|(origin, lifted)| lifted - origin)
            .unwrap_or_default();
        if drag.x.abs() > MINI_SWIPE && drag.x.abs() > drag.y.abs() {
            app.actions.push(if drag.x < 0.0 {
                Action::Next
            } else {
                Action::Previous
            });
        } else if -drag.y > MINI_SWIPE && -drag.y > drag.x.abs() {
            app.actions.push(Action::SetPhonePlayer(true));
        }
    }
    open.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            gettext(app.locale, "Now playing"),
        )
    });
    let cover = Rect::from_min_size(
        pos2(card.left() + 8.0 + slide, card.center().y - 20.0),
        vec2(40.0, 40.0),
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
        add_button(app, ui, slot(40.0), 22.0, now);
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

    // The song, cover and words, slides inside the card's left part and
    // never over the buttons.
    let song_area = Rect::from_min_max(
        pos2(card.left() + 4.0, card.top()),
        pos2(right - 2.0, card.bottom()),
    );
    let mut song_ui = ui.new_child(egui::UiBuilder::new().max_rect(song_area));
    song_ui.set_clip_rect(song_area.intersect(ui.clip_rect()));
    widgets::playing_cover(
        &song_ui,
        &palette,
        app.backend.art(),
        "phone-mini-player",
        app.small_art(now, cover.width()),
        cover,
        4.0,
    );
    let text_left = cover.right() + 10.0;
    // The width the words have at rest, so they keep their cut while they
    // slide.
    let text_right = text_left + (right - 2.0 - (card.left() + 58.0)).max(0.0);
    let painter = ui.painter().with_clip_rect(
        Rect::from_min_max(
            pos2(text_left.max(card.left() + 4.0), card.top()),
            pos2(right - 2.0, card.bottom()),
        )
        .intersect(ui.clip_rect()),
    );
    crate::bidi::paint_line_elided(
        &painter,
        text_left,
        text_right,
        card.center().y - 9.0,
        &now.title,
        theme::semibold(13.5),
        Color32::WHITE,
    );
    let subtitle = device_subtitle(app, now);
    crate::bidi::paint_line_elided(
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

/// The top bar filled with the page's colour, `solid` of the way, with the
/// page's name in the middle, as Spotify's bar is once the page's own name
/// has scrolled away. Returns the full fill.
pub(crate) fn solid_bar(
    ui: &egui::Ui,
    palette: &theme::Palette,
    bar: Rect,
    solid: f32,
    title: Option<&str>,
    tint: Option<Color32>,
) -> Color32 {
    let fill = tint.map_or(palette.window, |tint| {
        palette.window.lerp_to_gamma(tint, 0.55)
    });
    if solid <= 0.0 {
        return fill;
    }
    ui.painter()
        .rect_filled(bar, 0.0, fill.gamma_multiply(solid));
    if let Some(title) = title {
        let room = bar.width() - 2.0 * (PAGE_PADDING + 40.0);
        let galley = ui.painter().layout(
            title.to_owned(),
            theme::bold(16.0),
            palette.text.gamma_multiply(solid),
            room,
        );
        // One line, cut short when long.
        let mut job = (*galley.job).clone();
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        ui.painter().galley(
            bar.center() - galley.size() / 2.0,
            galley,
            palette.text.gamma_multiply(solid),
        );
    }
    fill
}

/// The back button over a page whose photo runs to the top of the screen.
/// Once the photo has scrolled away the bar fills with the page's colour
/// and shows its title, as Spotify's artist pages do.
pub(crate) fn floating_top_bar(
    app: &mut App,
    ui: &mut egui::Ui,
    page: Rect,
    scrolled: f32,
    title: Option<&str>,
    tint: Option<Color32>,
) {
    let palette = app.palette;
    let bar = Rect::from_min_size(page.min, vec2(page.width(), TOP_BAR_HEIGHT));
    // The photo is three quarters as tall as it is wide.
    let photo = page.width() * 0.75;
    let solid = ((scrolled - (photo - 2.0 * TOP_BAR_HEIGHT)) / TOP_BAR_HEIGHT).clamp(0.0, 1.0);
    let fill = solid_bar(ui, &palette, bar, solid, title, tint);
    // The status bar above takes the page's colour, which the photo's top
    // fades into, then the bar's as it fills.
    set_top_colour(ui.ctx(), palette.window.lerp_to_gamma(fill, solid));
    // A dark disc keeps the arrow readable on a pale photo.
    let button = Rect::from_center_size(
        pos2(bar.left() + PAGE_PADDING + 10.0, bar.center().y),
        vec2(36.0, 36.0),
    );
    if solid < 1.0 {
        ui.painter().circle_filled(
            button.center(),
            16.0,
            Color32::from_black_alpha((110.0 * (1.0 - solid)) as u8),
        );
    }
    if button_in(
        ui,
        button,
        Icon::ChevronLeft,
        24.0,
        Color32::WHITE,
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

/// Search's top: a heading and the field, the width of the page. Once a
/// search is under way the heading gives way to a back arrow beside a dark
/// field, as Spotify's does.
fn search_header(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let focused = ui.memory(|memory| memory.has_focus(Id::new("global-search")));
    let recents = ui.data(|data| {
        data.get_temp::<bool>(Id::new(super::SEARCH_RECENTS_ID))
            .unwrap_or(false)
    });
    // As Search's page decides between its tiles and results.
    let searching =
        focused || recents || !app.search.committed.is_empty() || app.search.typed_at.is_some();
    if searching {
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space(4.0);
            let (button, response) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Button,
                    true,
                    gettext(app.locale, "Back"),
                )
            });
            theme::paint_icon(
                ui,
                Icon::ChevronLeft,
                button.shrink(10.0),
                24.0,
                palette.text,
            );
            if response.clicked() {
                ui.memory_mut(|memory| memory.surrender_focus(Id::new("global-search")));
                ui.data_mut(|data| data.remove::<bool>(Id::new(super::SEARCH_RECENTS_ID)));
                app.actions.push(Action::LeaveSearch);
                // Opened to type from another page: back to it, as Back does.
                if app.search_from_elsewhere && app.can_go_back() {
                    app.actions.push(Action::Back);
                }
            }
            let width = ui.available_width() - PAGE_PADDING;
            super::topbar::search_box_styled(app, ui, width, true);
        });
        ui.add_space(12.0);
        return;
    }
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
    // Spotify's player colours the status bar too.
    set_top_colour(ui.ctx(), colour);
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
            // Where the song's name sits, to know when it has scrolled under
            // the top, and whether a tap on the bar asked to go back up.
            let mut song_top = f32::INFINITY;
            let to_top_id = Id::new("phone-player-to-top");
            let to_top = ui
                .ctx()
                .data_mut(|data| data.remove_temp::<bool>(to_top_id))
                .unwrap_or(false);
            let mut area = egui::ScrollArea::vertical()
                .id_salt("phone-player")
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .scroll_source(super::touch::vertical_source(ui.ctx()));
            if to_top {
                area = area.vertical_scroll_offset(0.0);
            }
            area.show(ui, |ui| {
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
                        let slide = cover_swipe(app, ui, art);
                        widgets::playing_cover(
                            ui,
                            &palette,
                            app.backend.art(),
                            "phone-player",
                            app.small_art(now, side),
                            art.translate(vec2(slide, 0.0)),
                            4.0,
                        );
                        ui.add_space(16.0);
                        song_top = ui.cursor().top();
                        song_row(app, ui, now);
                        ui.add_space(8.0);
                        seek(app, ui, now);
                        ui.add_space(6.0);
                        transport(app, ui, now);
                        ui.add_space(10.0);
                        device_row(app, ui, now);
                        ui.add_space(20.0);
                        let cards_top = ui.cursor().top();
                        lyrics_card(app, ui, colour);
                        artist_card(app, ui, now);
                        up_next_card(app, ui);
                        // The cards can always rise to the sticky bar, so the
                        // controls scroll away under it as in Spotify and are
                        // never left half under the bar when the cards are few.
                        let room = screen.height() - STICKY_BAR_HEIGHT - 24.0;
                        let used = ui.cursor().top() - cards_top;
                        if used < room {
                            ui.add_space(room - used);
                        }
                    });
            });
            if song_top < screen.top() + 8.0 && sticky_bar(app, ui, now, screen, colour).clicked() {
                ui.ctx().data_mut(|data| data.insert_temp(to_top_id, true));
            }
        });
}

const STICKY_BAR_HEIGHT: f32 = 64.0;

/// How fast a flick of the cover changes the song however short it was,
/// in points a second.
const COVER_FLICK: f32 = 600.0;

/// How far a flick must have taken the cover, in points, so a finger let
/// go where it started changes nothing.
const COVER_FLICK_MIN: f32 = 12.0;

/// A sideways swipe on the player's cover changes the song, as in
/// Spotify: the cover follows the finger, and let go a quarter of the way
/// across, or flicked, it goes to the next song or the one before. Returns
/// how far the cover has moved. An up-and-down swipe scrolls the player.
fn cover_swipe(app: &mut App, ui: &egui::Ui, art: Rect) -> f32 {
    let id = Id::new("phone-player-cover-slide");
    let (origin, at, down, flick) = ui.input(|input| {
        (
            input.pointer.press_origin(),
            input.pointer.latest_pos(),
            input.pointer.primary_down(),
            input.pointer.velocity().x,
        )
    });
    let mine = origin.is_some_and(|origin| {
        art.contains(origin)
            && ui
                .ctx()
                .layer_id_at(origin)
                .is_none_or(|layer| layer == ui.layer_id())
    });
    if down
        && mine
        && super::touch::axis(ui.ctx()) == Some(super::touch::Axis::Horizontal)
        && let (Some(origin), Some(at)) = (origin, at)
    {
        let slide = (at.x - origin.x).clamp(-art.width(), art.width());
        ui.ctx()
            .data_mut(|data| data.insert_temp(id, (origin.x, slide)));
        return slide;
    }
    let Some((start, _)) = ui.ctx().data_mut(|data| data.remove_temp::<(f32, f32)>(id)) else {
        return 0.0;
    };
    // Judged where the finger lifted: let go back at the start, the song
    // stays, however far the cover went on the way.
    if let Some(lifted) = super::touch::lifted_at(ui.ctx()) {
        let slide = lifted.x - start;
        let far = slide.abs() > art.width() * 0.25;
        let flicked = flick.abs() > COVER_FLICK
            && slide.abs() > COVER_FLICK_MIN
            && flick.signum() == slide.signum();
        if far || flicked {
            app.actions.push(if slide < 0.0 {
                Action::Next
            } else {
                Action::Previous
            });
        }
    }
    0.0
}

/// Once the song's name scrolls under the top, Spotify keeps it there in
/// a bar of the cover's colour, with save and play and a line of progress.
/// A tap on the bar goes back up.
fn sticky_bar(
    app: &mut App,
    ui: &mut egui::Ui,
    now: &NowPlaying,
    screen: Rect,
    colour: Color32,
) -> egui::Response {
    let palette = app.palette;
    let bar = Rect::from_min_size(screen.min, vec2(screen.width(), STICKY_BAR_HEIGHT));
    let response = ui.interact(bar, Id::new("phone-player-sticky"), Sense::click());
    ui.painter().rect_filled(bar, 0.0, colour);
    let play = Rect::from_center_size(pos2(bar.right() - 36.0, bar.center().y), vec2(44.0, 44.0));
    let add = Rect::from_center_size(pos2(play.left() - 26.0, bar.center().y), vec2(44.0, 44.0));
    let text = Rect::from_min_max(
        pos2(bar.left() + 24.0, bar.top()),
        pos2(add.left() - 8.0, bar.bottom()),
    );
    let painter = ui.painter().with_clip_rect(text.intersect(ui.clip_rect()));
    crate::bidi::paint_line_elided(
        &painter,
        text.left(),
        text.right(),
        bar.center().y - 10.0,
        &now.title,
        theme::regular(16.0),
        palette.text,
    );
    let artists = if now.artists.is_empty() {
        now.subtitle.clone()
    } else {
        now.artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    crate::bidi::paint_line_elided(
        &painter,
        text.left(),
        text.right(),
        bar.center().y + 11.0,
        &artists,
        theme::regular(14.0),
        Color32::from_white_alpha(200),
    );
    if !now.is_episode {
        add_button(app, ui, add, 26.0, now);
    }
    let (icon, label) = if now.playing {
        (Icon::PauseFilled, "Pause")
    } else {
        (Icon::PlayFilled, "Play")
    };
    if button_in(
        ui,
        play,
        icon,
        26.0,
        Color32::WHITE,
        &gettext(app.locale, label),
    )
    .clicked()
    {
        app.actions.push(Action::TogglePlay);
    }
    let line = Rect::from_min_size(pos2(bar.left(), bar.bottom() - 2.0), vec2(bar.width(), 2.0));
    ui.painter()
        .rect_filled(line, 0.0, Color32::from_white_alpha(60));
    ui.painter().rect_filled(
        Rect::from_min_size(line.min, vec2(line.width() * progress(now), 2.0)),
        0.0,
        Color32::WHITE,
    );
    response
}

/// What plays next, three songs of it, in a card as Spotify's player ends
/// with, and the way to the whole queue.
fn up_next_card(app: &mut App, ui: &mut egui::Ui) {
    let cover_px = app.art_px(44.0);
    let upcoming: Vec<(String, String, String, Option<String>)> = app
        .queue
        .get()
        .map(|queue| {
            queue
                .queue
                .iter()
                .take(3)
                .map(|item| {
                    (
                        item.uri().to_owned(),
                        item.name().to_owned(),
                        item.subtitle(),
                        item.image(cover_px).map(str::to_owned),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if upcoming.is_empty() {
        return;
    }
    let palette = app.palette;
    ui.add_space(16.0);
    Frame::new()
        .fill(info_card_fill(&palette))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                theme::text(
                    ui,
                    gettext(app.locale, "Up next"),
                    theme::bold(15.0),
                    palette.text,
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::link(
                        ui,
                        gettext(app.locale, "Open queue"),
                        theme::bold(13.0),
                        palette.accent,
                    )
                    .clicked()
                    {
                        app.actions.push(Action::OpenPlayerQueue);
                    }
                });
            });
            ui.add_space(8.0);
            for (index, (uri, name, subtitle, image)) in upcoming.into_iter().enumerate() {
                let (row, response) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &name)
                });
                let cover =
                    Rect::from_min_size(pos2(row.left(), row.center().y - 22.0), vec2(44.0, 44.0));
                widgets::paint_cover(
                    ui,
                    &palette,
                    image.as_deref(),
                    cover,
                    4.0,
                    Icon::Music,
                    Some(app.backend.art()),
                );
                let left = cover.right() + 12.0;
                let painter = ui.painter().with_clip_rect(
                    Rect::from_min_max(pos2(left, row.top()), row.max).intersect(ui.clip_rect()),
                );
                painter.text(
                    pos2(left, row.center().y - 9.0),
                    egui::Align2::LEFT_CENTER,
                    &name,
                    theme::regular(15.0),
                    palette.text,
                );
                painter.text(
                    pos2(left, row.center().y + 11.0),
                    egui::Align2::LEFT_CENTER,
                    &subtitle,
                    theme::regular(13.0),
                    palette.secondary,
                );
                if response.clicked() {
                    app.actions.push(Action::PlayFromRow {
                        context: crate::model::RowContext::Queue,
                        uri,
                        index: index as u32,
                    });
                }
            }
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
            .phone_sheet(&palette)
            .show_sheet(|ui| {
                widgets::item_menu(ui, app, &item, None, None);
                // Spotify's player keeps its sleep timer in this menu too.
                let label = gettext(app.locale, "Sleep timer");
                if widgets::menu_item(ui, &palette, Some(Icon::Moon), &label) {
                    egui::Popup::open_id(ui.ctx(), sleep_sheet_id());
                }
            });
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
    if let Some(page) = from.page {
        let response = ui.interact(middle, Id::new("phone-player-from"), Sense::click());
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, true, &from.name));
        if response.clicked() {
            app.actions.push(Action::Open(page));
        }
    }
}

/// The title and artists, and Spotify's add button.
fn song_row(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let buttons = if now.is_episode { 0.0 } else { 48.0 };
    let width = ui.available_width();
    // Two lines, taller with larger text.
    let height = (58.0 * theme::text_scale()).round();
    let (row, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let text = Rect::from_min_max(row.min, pos2(row.right() - buttons, row.bottom()));
    let mut text_ui = ui.new_child(
        UiBuilder::new()
            .max_rect(text)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    text_ui.set_clip_rect(text.intersect(ui.clip_rect()));
    text_ui.spacing_mut().item_spacing.y = 3.0;
    if theme::link(&mut text_ui, &now.title, theme::bold(24.0), palette.text).clicked() {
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
            theme::text(ui, &now.subtitle, theme::regular(18.0), soft);
        }
        for (index, artist) in now.artists.iter().enumerate() {
            if index > 0 {
                theme::text(ui, ", ", theme::regular(18.0), soft);
            }
            if theme::link(ui, &artist.name, theme::regular(18.0), soft).clicked()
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
    add_button(app, ui, add, 28.0, now);
}

/// Spotify's add button: the first tap saves the song to Liked Songs; once
/// saved, a tap opens the playlists to keep it in, Liked Songs among them.
fn add_button(app: &mut App, ui: &mut egui::Ui, rect: Rect, size: f32, now: &NowPlaying) {
    let palette = app.palette;
    let saved = app.is_saved(&now.uri).unwrap_or(false);
    let label = if saved {
        gettext(app.locale, "Add to playlist")
    } else {
        gettext(app.locale, "Save to Liked Songs")
    };
    let response = saved_button(ui, rect, saved, size, &palette, &label);
    if !response.clicked() {
        return;
    }
    // Once saved, Spotify's phone app opens its "Add to playlist" screen.
    match app.now_playing_item().filter(|_| saved) {
        Some(item) => app
            .actions
            .push(Action::ShowDialog(crate::model::Dialog::AddToPlaylist {
                item: Box::new(item),
            })),
        None => app.actions.push(Action::ToggleSaved(now.uri.clone())),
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
        widgets::SliderEvent::Dragging(value) => {
            app.seek_preview = Some(value);
            // The song the drag began on: a release after the song changed
            // must not move the new one.
            let began = Id::new("phone-seek-song");
            if ui.data(|data| data.get_temp::<String>(began)).is_none() {
                ui.data_mut(|data| data.insert_temp(began, now.uri.clone()));
            }
        }
        widgets::SliderEvent::Committed(value) => {
            app.seek_preview = None;
            let began = ui.data_mut(|data| data.remove_temp::<String>(Id::new("phone-seek-song")));
            let same_song = began.is_none_or(|uri| uri == now.uri);
            if now.duration_ms > 0 && same_song {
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
    // Spotify's play disc is a fifth of the row, its other buttons sized
    // to match.
    let play = (width * 0.21).clamp(66.0, 84.0);
    let (row, _) = ui.allocate_exact_size(vec2(width, play + 12.0), Sense::hover());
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
        cell(0, 48.0),
        Icon::Shuffle,
        30.0,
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
        36.0,
        Color32::WHITE,
        &gettext(app.locale, "Previous"),
    )
    .clicked()
    {
        app.actions.push(Action::Previous);
    }
    let disc = Rect::from_center_size(row.center(), vec2(play, play));
    let mut child = ui.new_child(UiBuilder::new().max_rect(disc).layout(
        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
    ));
    if now.loading || app.any_play_pending() {
        theme::circle_spinner(
            &mut child,
            play,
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
        play,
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
        36.0,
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
        cell(4, 48.0),
        icon,
        30.0,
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
    // Up to Share when there is one to share, else up to the queue.
    let shares = !now.uri.is_empty();
    let room = if shares { width - 92.0 } else { width - 52.0 };
    let device = Rect::from_min_size(
        row.min,
        vec2((galley.size().x + 30.0).min(room.max(0.0)), row.height()),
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
    let share = Rect::from_min_size(pos2(row.right() - 88.0, row.top()), vec2(44.0, 40.0));
    if shares
        && button_in(
            ui,
            share,
            Icon::Share,
            20.0,
            Color32::WHITE,
            &gettext(app.locale, "Share"),
        )
        .clicked()
    {
        app.actions.push(Action::ShareLink(now.uri.clone()));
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
        app.actions.push(Action::OpenPlayerQueue);
    }
}

/// The lyrics in a card of the cover's colour, following the song.
/// How much lighter than the page the lyrics card is, in linear light: twice
/// the deep shade still reads white text at better than 7:1.
const CARD_LIFT: f32 = 2.0;

/// The fill of the cards under the player: its colour a step lighter.
fn card_fill(palette: &theme::Palette, colour: Color32) -> Color32 {
    if colour == palette.surface {
        palette.surface_hover
    } else {
        // The same hue a step lighter, as blending toward white greys it.
        let linear = egui::Rgba::from(colour) * CARD_LIFT;
        Color32::from(egui::Rgba::from_rgb(linear.r(), linear.g(), linear.b()))
    }
}

/// Darkens the top `depth` of a photo with corners `radius` round, fading
/// to nothing, inside its rounded corners.
fn shade_photo_top(painter: &egui::Painter, photo: Rect, radius: f32, depth: f32) {
    let top = Color32::from_black_alpha(120);
    let alpha_at = |y: f32| top.gamma_multiply(1.0 - (y / depth).clamp(0.0, 1.0));
    // Within the corners' height, a line a point tall each, set in to the
    // curve.
    let mut y = 0.0;
    while y < radius {
        let dy = radius - y - 0.5;
        let inset = radius - (radius * radius - dy * dy).max(0.0).sqrt();
        let line = Rect::from_min_max(
            pos2(photo.left() + inset, photo.top() + y),
            pos2(photo.right() - inset, photo.top() + y + 1.0),
        );
        painter.rect_filled(line, 0.0, alpha_at(y + 0.5));
        y += 1.0;
    }
    let rest = Rect::from_min_max(
        pos2(photo.left(), photo.top() + radius),
        pos2(photo.right(), photo.top() + depth),
    );
    painter.add(widgets::vertical_gradient(
        rest,
        alpha_at(radius),
        Color32::TRANSPARENT,
    ));
}

/// The fill of the cards about the song under the player, which Spotify
/// keeps a dark grey on any cover; only the lyrics take its colour.
fn info_card_fill(palette: &theme::Palette) -> Color32 {
    if palette.dark {
        Color32::from_rgb(0x24, 0x24, 0x24)
    } else {
        palette.surface
    }
}

/// "About the artist" under the player, as in Spotify's app: the song's
/// first artist's photo, name and followers, a Follow button, and a tap
/// through to the artist. The artist is fetched once the card comes into
/// view, not for every song that plays.
fn artist_card(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    if now.is_episode {
        return;
    }
    let Some(id) = now.artists.first().and_then(|artist| artist.id.clone()) else {
        return;
    };
    let artist = app
        .artist_pages
        .get(&id)
        .and_then(|page| page.artist.get())
        .or_else(|| app.known_artist(&id))
        .cloned();
    let width = ui.available_width();
    let photo_height = (width * 0.62).round();
    let in_view = ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, vec2(width, 40.0)));
    let Some(artist) = artist else {
        let online = app.network_reachable && app.is_connected();
        let needed = app
            .artist_pages
            .get(&id)
            .is_none_or(|page| page.artist.needs_load());
        if in_view && online && needed {
            app.actions.push(Action::LoadArtistCard(id));
        }
        return;
    };
    let palette = app.palette;
    let fill = info_card_fill(&palette);
    ui.add_space(16.0);
    let (photo, response) = ui.allocate_exact_size(vec2(width, photo_height), Sense::click());
    widgets::paint_cover(
        ui,
        &palette,
        crate::api::models::pick_image(&artist.images, app.art_px(width)),
        photo,
        12.0,
        Icon::User,
        Some(app.backend.art()),
    );
    // The heading reads white over a pale photo on a shade across the
    // photo's top, as Spotify's does, and a soft shadow around it; one
    // hard copy offset under it read as a blurred double.
    shade_photo_top(ui.painter(), photo, 12.0, 72.0);
    let heading = gettext(app.locale, "About the artist");
    let soft = Color32::from_black_alpha(46);
    for (offset, colour) in [
        (vec2(-1.0, 0.0), soft),
        (vec2(1.0, 0.0), soft),
        (vec2(0.0, -1.0), soft),
        (vec2(0.0, 1.0), soft),
        (vec2(1.0, 1.5), soft),
        (vec2(0.0, 2.0), soft),
        (vec2(0.0, 0.0), Color32::WHITE),
    ] {
        ui.painter().text(
            photo.min + vec2(16.0, 16.0) + offset,
            Align2::LEFT_TOP,
            &heading,
            theme::bold(15.0),
            colour,
        );
    }
    if response.clicked() {
        app.actions.push(Action::Open(Page::Artist(id.clone())));
    }
    let saved = app.is_saved(&artist.uri).unwrap_or(false);
    // The text sits right under the photo, one card.
    ui.add_space(-ui.spacing().item_spacing.y);
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius {
            nw: 0,
            ne: 0,
            sw: 12,
            se: 12,
        })
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width((ui.available_width() - 110.0).max(0.0));
                    theme::text(ui, &artist.name, theme::bold(20.0), palette.text);
                    if let Some(followers) = &artist.followers {
                        theme::text(
                            ui,
                            gettext(app.locale, "{count} followers")
                                .replace("{count}", &crate::util::format_count(followers.total)),
                            theme::regular(14.0),
                            palette.secondary,
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if saved {
                        pgettext(app.locale, "artist", "Following")
                    } else {
                        pgettext(app.locale, "artist", "Follow")
                    };
                    if theme::pill_button(ui, &palette, &label, false).clicked() {
                        app.actions.push(Action::ToggleSaved(artist.uri.clone()));
                    }
                });
            });
        });
    // The photo's lower corners square off into the card below it.
    ui.painter().rect_filled(
        Rect::from_min_max(
            pos2(photo.left(), photo.bottom() - 12.0),
            pos2(photo.right(), photo.bottom()),
        ),
        0.0,
        fill,
    );
}

fn lyrics_card(app: &mut App, ui: &mut egui::Ui, colour: Color32) {
    // Spotify shows no card for a song without words, rather than a big
    // empty one saying so. An answer for an earlier song says nothing.
    let current = app
        .now_playing()
        .is_some_and(|now| app.lyrics_uri.as_deref() == Some(now.uri.as_str()));
    let wordless = current
        && match &app.lyrics {
            Loadable::Loaded(None) => true,
            Loadable::Loaded(Some(lyrics)) => lyrics.instrumental,
            _ => false,
        };
    if wordless {
        // No card is shown, so the next song's words wait for one to show.
        if app.phone_lyrics_asked {
            app.actions.push(Action::LyricsCardHidden);
        }
        return;
    }
    let palette = app.palette;
    let fill = card_fill(&palette, colour);
    let card = Frame::new()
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
                // Never another song's words (nor its timings to seek by):
                // until this song's arrive, the card waits.
                if current || app.lyrics_uri.is_none() {
                    super::lyrics::contents(app, ui);
                } else {
                    super::widgets::loading_row(ui, &palette, app.locale);
                }
            })
            .response
            .rect
        });
    // The words are asked for only once a few lines of the card are in
    // view, not its top peeking under the controls on a tall screen, so
    // opening Now Playing tells LRCLIB nothing about the song.
    // Scrolled away again, the next song's words wait until it is back.
    if card.inner.intersect(ui.clip_rect()).height() >= 120.0 {
        app.actions.push(Action::LyricsCardShown);
    } else if app.phone_lyrics_asked {
        app.actions.push(Action::LyricsCardHidden);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lyrics as if they had come back for the playing song.
    #[cfg(feature = "demo")]
    fn lyrics_for_song(app: &mut App, lyrics: Loadable<Option<crate::lyrics::Lyrics>>) {
        app.lyrics_uri = app.now_playing().map(|now| now.uri);
        app.lyrics = lyrics;
    }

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

    #[cfg(feature = "demo")]
    thread_local! {
        /// The test screen's size; 412 by 880 points, a phone's, unless a
        /// test wants a whole page at once.
        static SCREEN: std::cell::Cell<egui::Vec2> =
            const { std::cell::Cell::new(egui::Vec2::new(412.0, 880.0)) };
    }

    #[cfg(feature = "demo")]
    fn test_screen() -> Rect {
        Rect::from_min_size(egui::Pos2::ZERO, SCREEN.with(std::cell::Cell::get))
    }

    #[cfg(feature = "demo")]
    /// Presses and lets go at `at` on the test screen.
    fn tap(app: &mut App, ctx: &egui::Context, at: egui::Pos2) {
        let screen = test_screen();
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
    /// Where each line of text was drawn, by its words, so two frames can be
    /// compared for movement whatever scroll area holds them.
    fn text_positions(output: &egui::FullOutput) -> std::collections::HashMap<String, egui::Pos2> {
        let mut seen = std::collections::HashMap::new();
        for clipped in &output.shapes {
            let mut stack = vec![&clipped.shape];
            while let Some(shape) = stack.pop() {
                match shape {
                    egui::Shape::Text(text) => {
                        let words = text.galley.text().to_owned();
                        if !words.trim().is_empty() {
                            seen.entry(words).or_insert(text.pos);
                        }
                    }
                    egui::Shape::Vec(shapes) => stack.extend(shapes.iter()),
                    _ => {}
                }
            }
        }
        seen
    }

    #[cfg(feature = "demo")]
    /// Runs one frame of the phone on a 412 by 880 screen.
    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(test_screen()),
                events,
                ..Default::default()
            },
            |ui| show(app, ui),
        );
        output.textures_delta.clear();
        output
    }

    #[cfg(feature = "demo")]
    /// A finger put down at `from`, moved up by `distance` over several
    /// frames and lifted, with the touch and pointer events Android's
    /// winit sends for it.
    fn swipe(app: &mut App, ctx: &egui::Context, from: egui::Pos2, distance: f32) {
        drag(app, ctx, from, vec2(0.0, -distance));
    }

    #[cfg(feature = "demo")]
    /// A finger put down at `from`, moved by `by` over eight frames and
    /// lifted.
    fn drag(app: &mut App, ctx: &egui::Context, from: egui::Pos2, by: egui::Vec2) {
        drag_lifting(app, ctx, from, by, by);
    }

    #[cfg(feature = "demo")]
    /// A drag `by` that lifts at `lift`, moving there in the lifting frame.
    fn drag_lifting(
        app: &mut App,
        ctx: &egui::Context,
        from: egui::Pos2,
        by: egui::Vec2,
        lift: egui::Vec2,
    ) {
        let touch = |phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(0),
            phase,
            pos,
            force: None,
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            app,
            ctx,
            vec![
                touch(egui::TouchPhase::Start, from),
                egui::Event::PointerMoved(from),
                button(from, true),
            ],
        );
        let steps = 8;
        let mut at = from;
        for step in 1..=steps {
            at = from + by * step as f32 / steps as f32;
            frame(
                app,
                ctx,
                vec![
                    touch(egui::TouchPhase::Move, at),
                    egui::Event::PointerMoved(at),
                ],
            );
        }
        let lifted = from + lift;
        let mut last = Vec::new();
        if lifted != at {
            last.push(touch(egui::TouchPhase::Move, lifted));
            last.push(egui::Event::PointerMoved(lifted));
        }
        last.extend([
            touch(egui::TouchPhase::End, lifted),
            button(lifted, false),
            egui::Event::PointerGone,
        ]);
        frame(app, ctx, last);
    }

    /// A sideways swipe on a shelf moves the shelf's cards and leaves the
    /// page where it was; the up-and-down test below covers the other way.
    /// Also after the page has scrolled: a shelf once kept the box it had
    /// on the first screen and missed every finger once the page moved.
    #[cfg(feature = "demo")]
    #[test]
    fn a_sideways_swipe_moves_a_shelf_and_not_the_page() {
        for scrolled in [0.0, 100.0] {
            let (mut app, ctx, root) = demo_phone(&format!("phone-shelf-swipe-{scrolled}"));
            for _ in 0..3 {
                frame(&mut app, &ctx, Vec::new());
            }
            if scrolled > 0.0 {
                swipe(&mut app, &ctx, egui::pos2(206.0, 600.0), scrolled);
                // Lets the fling come to rest.
                for _ in 0..240 {
                    frame(&mut app, &ctx, Vec::new());
                }
            }
            let before = text_positions(&frame(&mut app, &ctx, Vec::new()));
            // A shelf: a line of titles whose last card starts near the
            // screen's right edge, as cards cut off there do (shortcut
            // tiles and a track's duration stop well inside it).
            let mut rows: std::collections::HashMap<i32, (usize, f32)> =
                std::collections::HashMap::new();
            for at in before.values() {
                let row = rows.entry(at.y.round() as i32).or_default();
                row.0 += 1;
                row.1 = row.1.max(at.x);
            }
            let shelf_y = rows
                .iter()
                .filter(|(y, (count, right))| {
                    *count >= 2 && *right > 350.0 && **y > 200 && **y < 760
                })
                .map(|(y, _)| *y)
                .max()
                .unwrap_or_else(|| panic!("a shelf of cards on Home: {before:?}"))
                as f32;
            // Mostly sideways, a little down, as a thumb goes.
            drag(
                &mut app,
                &ctx,
                egui::pos2(300.0, shelf_y - 40.0),
                vec2(-200.0, 24.0),
            );
            let after = text_positions(&frame(&mut app, &ctx, Vec::new()));
            let page_moved = before
                .iter()
                .filter(|(words, at)| {
                    after
                        .get(*words)
                        .is_some_and(|now| (now.y - at.y).abs() > 6.0)
                })
                .count();
            assert_eq!(
                page_moved, 0,
                "the page moved under a sideways swipe (scrolled {scrolled})"
            );
            // Every title on the shelf's line went left, or off the screen.
            let shelf: Vec<_> = before
                .iter()
                .filter(|(_, at)| (at.y.round() - shelf_y).abs() < 1.0)
                .collect();
            assert!(shelf.len() >= 2, "{shelf:?}");
            let stayed: Vec<_> = shelf
                .iter()
                .filter(|(words, at)| after.get(*words).is_some_and(|now| now.x > at.x - 20.0))
                .map(|(words, _)| words.as_str())
                .collect();
            assert!(
                stayed.is_empty(),
                "the shelf did not move (scrolled {scrolled}): {stayed:?}"
            );
            assert!(
                app.actions
                    .iter()
                    .all(|action| !matches!(action, Action::Open(_)))
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }

    #[cfg(feature = "demo")]
    /// A finger held still at `at` for over a second, then lifted.
    fn long_press(app: &mut App, ctx: &egui::Context, at: egui::Pos2) {
        let touch = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(0),
            phase,
            pos: at,
            force: None,
        };
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            app,
            ctx,
            vec![
                touch(egui::TouchPhase::Start),
                egui::Event::PointerMoved(at),
                button(true),
            ],
        );
        for _ in 0..70 {
            frame(app, ctx, Vec::new());
        }
        frame(
            app,
            ctx,
            vec![
                touch(egui::TouchPhase::End),
                button(false),
                egui::Event::PointerGone,
            ],
        );
        for _ in 0..2 {
            frame(app, ctx, Vec::new());
        }
    }

    /// A finger held on a row of Your Library opens its menu, as in
    /// Spotify, and does not open the playlist.
    #[cfg(feature = "demo")]
    #[test]
    fn a_long_press_on_a_library_row_opens_its_menu() {
        let (mut app, ctx, root) = demo_phone("phone-library-long-press");
        app.open(Page::Library);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let row = shown
            .iter()
            .find(|(words, at)| words.as_str() == "Running 2026" && at.y > 100.0)
            .map(|(_, at)| *at)
            .unwrap_or_else(|| panic!("no Running 2026 row: {shown:?}"));
        app.actions.clear();
        long_press(&mut app, &ctx, row + vec2(4.0, 6.0));
        assert!(
            app.actions
                .iter()
                .all(|action| !matches!(action, Action::Open(_))),
            "the long press opened the playlist: {:?}",
            app.actions
        );
        let open = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(
            open.contains_key("Shuffle play"),
            "no menu after a long press: {open:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A finger held on a card opens its menu as a sheet across the foot
    /// of the screen, as Spotify's app does; a tap above the sheet closes
    /// it and opens nothing under it.
    #[cfg(feature = "demo")]
    #[test]
    fn a_long_press_opens_a_sheet_that_a_tap_beside_closes() {
        let (mut app, ctx, root) = demo_phone("phone-sheet");
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let before = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let at = before["Late night focus"];
        let touch = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(0),
            phase,
            pos: at,
            force: None,
        };
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(
            &mut app,
            &ctx,
            vec![
                touch(egui::TouchPhase::Start),
                egui::Event::PointerMoved(at),
                button(true),
            ],
        );
        // Held a second and more, at sixty frames a second.
        for _ in 0..70 {
            frame(&mut app, &ctx, Vec::new());
        }
        frame(
            &mut app,
            &ctx,
            vec![
                touch(egui::TouchPhase::End),
                button(false),
                egui::Event::PointerGone,
            ],
        );
        for _ in 0..2 {
            frame(&mut app, &ctx, Vec::new());
        }
        let open = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let shuffle = open
            .get("Shuffle play")
            .unwrap_or_else(|| panic!("no menu after a long press: {open:?}"));
        assert!(
            shuffle.y > 440.0,
            "the menu is not at the foot: {shuffle:?}"
        );
        assert!(
            shuffle.x < 80.0,
            "the menu does not span the screen: {shuffle:?}"
        );
        assert!(
            app.actions
                .iter()
                .all(|action| !matches!(action, Action::Open(_))),
            "the long press also opened the card: {:?}",
            app.actions
        );
        // A tap on a shortcut tile above the sheet only closes it.
        let tile = before["Sapien"];
        tap(&mut app, &ctx, tile);
        let closed = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(!closed.contains_key("Shuffle play"), "the menu stayed open");
        assert!(
            app.actions
                .iter()
                .all(|action| !matches!(action, Action::Open(_))),
            "a tap beside the menu opened what was under it: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A sideways swipe on the mini player changes the song, left for the
    /// next and right for the one before, as in Spotify; a swipe up opens
    /// the player and a short wobble does nothing.
    #[cfg(feature = "demo")]
    #[test]
    fn a_swipe_on_the_mini_player_changes_the_song() {
        let (mut app, ctx, root) = demo_phone("phone-mini-swipe");
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let card = *shown
            .get("Playing on Kitchen speaker")
            .unwrap_or_else(|| panic!("no mini player: {shown:?}"));
        // The demo's "Your top mixes" shelf runs under the mini player: a
        // swipe on the player must not move it.
        let shelf = shown["Downtempo Mix"];
        assert!(
            shelf.y > card.y,
            "no shelf under the mini player: {shelf:?} {card:?}"
        );
        let from = egui::pos2(160.0, card.y);
        type Wanted = fn(&Action) -> bool;
        let cases: [(egui::Vec2, Wanted, &str); 4] = [
            (vec2(-140.0, 6.0), |a| matches!(a, Action::Next), "left"),
            (
                vec2(140.0, -6.0),
                |a| matches!(a, Action::Previous),
                "right",
            ),
            (
                vec2(4.0, -120.0),
                |a| matches!(a, Action::SetPhonePlayer(true)),
                "up",
            ),
            (vec2(20.0, 0.0), |_| false, "a wobble"),
        ];
        for (by, wanted, name) in cases {
            app.actions.clear();
            drag(&mut app, &ctx, from, by);
            frame(&mut app, &ctx, Vec::new());
            let skips = app
                .actions
                .iter()
                .filter(|a| matches!(a, Action::Next | Action::Previous))
                .count();
            for _ in 0..30 {
                frame(&mut app, &ctx, Vec::new());
            }
            let after = text_positions(&frame(&mut app, &ctx, Vec::new()))["Downtempo Mix"];
            assert!(
                (after.x - shelf.x).abs() < 1.0,
                "a swipe {name} on the mini player moved the shelf under it: {shelf:?} to {after:?}"
            );
            if name == "a wobble" {
                assert_eq!(skips, 0, "a wobble changed the song: {:?}", app.actions);
            } else {
                assert!(
                    app.actions.iter().any(wanted),
                    "a swipe {name} did nothing: {:?}",
                    app.actions
                );
                assert!(skips <= 1, "one swipe, two skips: {:?}", app.actions);
            }
        }
        // Taken back to where it began before lifting: nothing happens,
        // however far it went on the way.
        app.actions.clear();
        drag_lifting(&mut app, &ctx, from, vec2(-140.0, 6.0), vec2(0.0, 0.0));
        frame(&mut app, &ctx, Vec::new());
        assert!(
            !app.actions.iter().any(|a| matches!(
                a,
                Action::Next | Action::Previous | Action::SetPhonePlayer(_)
            )),
            "a swipe let go where it began did something: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// On the phone a tap on a song plays it, as in Spotify's app; on a
    /// computer a click only picks the row. Its list has no column
    /// headings or dates, which Spotify's phone lists leave out.
    #[cfg(feature = "demo")]
    #[test]
    fn a_tap_on_a_song_plays_it() {
        let (mut app, ctx, root) = demo_phone("phone-song-tap");
        app.open(Page::Playlist("pl1".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(!shown.contains_key("Title"), "a column heading: {shown:?}");
        // The playlist's first song.
        let song = "Rosewood";
        let at = *shown
            .get(song)
            .unwrap_or_else(|| panic!("no song on the playlist: {shown:?}"));
        tap(&mut app, &ctx, at + vec2(4.0, 4.0));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::PlayFromRow { .. } | Action::TogglePlay)),
            "a tap on {song} did not play it: {:?}",
            app.actions
        );
        // The artist's name under a song is part of the row, as in
        // Spotify's phone app: a tap there plays the song too.
        app.actions.clear();
        let artist = *shown
            .get("Khruangbin")
            .unwrap_or_else(|| panic!("no Khruangbin row: {shown:?}"));
        tap(&mut app, &ctx, artist + vec2(4.0, 4.0));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::PlayFromRow { .. }))
                && !app
                    .actions
                    .iter()
                    .any(|action| matches!(action, Action::Open(Page::Artist(_)))),
            "a tap on an artist's name did not play the song: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// The status bar takes the player's colour while it is open, as
    /// Spotify's does, and the page's own once it closes.
    #[cfg(feature = "demo")]
    #[test]
    fn the_status_bar_takes_the_players_colour() {
        let (mut app, ctx, root) = demo_phone("phone-top-colour");
        frame(&mut app, &ctx, Vec::new());
        assert_eq!(top_colour(&ctx), Some(app.palette.window));
        app.set_phone_player(true);
        let now = app.now_playing().expect("the demo plays a song");
        let colour = cover_colour(&mut app, &now);
        frame(&mut app, &ctx, Vec::new());
        assert_eq!(top_colour(&ctx), Some(colour));
        app.set_phone_player(false);
        frame(&mut app, &ctx, Vec::new());
        assert_eq!(top_colour(&ctx), Some(app.palette.window));
        let _ = std::fs::remove_dir_all(root);
    }

    /// Your Library opens on everything, as Spotify's does: playlists,
    /// albums and artists in one list with no chip chosen. A chip narrows
    /// it to one kind; tapping it again, or the cross, shows all again.
    #[cfg(feature = "demo")]
    #[test]
    fn the_library_opens_on_everything_and_a_chip_narrows_it() {
        let (mut app, ctx, root) = demo_phone("phone-library-all");
        app.open(Page::Library);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let everything = drawn(&mut app, &ctx);
        let has = |texts: &[String], words: &str| texts.iter().any(|text| text == words);
        let has_prefix =
            |texts: &[String], words: &str| texts.iter().any(|text| text.starts_with(words));
        assert!(has(&everything, "Liked Songs"), "{everything:?}");
        assert!(has(&everything, "Artist"), "no artist rows: {everything:?}");
        assert!(
            has_prefix(&everything, "Album •"),
            "no album rows: {everything:?}"
        );

        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let chip = shown["Artists"];
        tap(&mut app, &ctx, chip + vec2(4.0, 6.0));
        let artists = drawn(&mut app, &ctx);
        assert!(!has(&artists, "Liked Songs"), "{artists:?}");
        assert!(!has_prefix(&artists, "Album •"), "{artists:?}");
        assert!(has(&artists, "Artist"), "{artists:?}");

        // The chosen chip again: everything is back.
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        tap(&mut app, &ctx, shown["Artists"] + vec2(4.0, 6.0));
        assert!(has(&drawn(&mut app, &ctx), "Liked Songs"));

        // Or the cross left of the chips.
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        tap(&mut app, &ctx, shown["Albums"] + vec2(4.0, 6.0));
        let albums = drawn(&mut app, &ctx);
        assert!(!has(&albums, "Liked Songs"), "{albums:?}");
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let left = shown["Albums"];
        tap(
            &mut app,
            &ctx,
            egui::pos2(left.x - 8.0 - 16.0 - 14.0, left.y + 6.0),
        );
        assert!(has(&drawn(&mut app, &ctx), "Liked Songs"));
        let _ = std::fs::remove_dir_all(root);
    }

    /// Android's back closes a sheet open over the page and nothing more:
    /// with the sort sheet open over Your Library, back used to close it
    /// and leave the Library for the page before as well.
    #[cfg(feature = "demo")]
    #[test]
    fn back_closes_an_open_sheet_and_stays_on_the_page() {
        let (mut app, ctx, root) = demo_phone("phone-back-sheet");
        app.open(Page::Search);
        app.open(Page::Library);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        tap(&mut app, &ctx, shown["Recently played"] + vec2(4.0, 6.0));
        let open = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(open.contains_key("Sort by"), "no sort sheet: {open:?}");
        // The status bar dims with the page under the sheet.
        let bar = status_bar_colour(&ctx).expect("a status bar colour");
        assert!(
            bar.r() < app.palette.window.r() / 2 + 1 && bar != app.palette.window,
            "the status bar stayed bright over a dimmed page: {bar:?}"
        );
        app.actions.clear();
        assert!(app.back_pressed(&ctx));
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::Back)),
            "back left the page: {:?}",
            app.actions
        );
        let closed = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(!closed.contains_key("Sort by"), "the sheet stayed open");
        assert_eq!(status_bar_colour(&ctx), Some(app.palette.window));
        assert_eq!(app.page(), &Page::Library);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Back while typing in Search lets go of the box and stays on Search,
    /// where the tiles come back, as in Spotify; the next Back leaves.
    #[cfg(feature = "demo")]
    #[test]
    fn back_while_typing_a_search_stays_on_search() {
        let (mut app, ctx, root) = demo_phone("phone-back-search");
        app.apply(Action::LeaveSearch, &ctx);
        app.open(Page::Search);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        ctx.memory_mut(|memory| memory.request_focus(Id::new("global-search")));
        frame(&mut app, &ctx, Vec::new());
        assert!(ctx.memory(|memory| memory.has_focus(Id::new("global-search"))));
        app.actions.clear();
        assert!(app.back_pressed(&ctx));
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::Back)),
            "back left Search while typing: {:?}",
            app.actions
        );
        frame(&mut app, &ctx, Vec::new());
        assert!(
            !ctx.memory(|memory| memory.has_focus(Id::new("global-search"))),
            "the box kept the focus"
        );
        assert_eq!(app.page(), &Page::Search);
        // The recent searches give way to the tiles, then Search is left.
        assert!(app.back_pressed(&ctx));
        frame(&mut app, &ctx, Vec::new());
        assert!(app.actions.is_empty(), "{:?}", app.actions);
        assert!(app.back_pressed(&ctx));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::Back)),
            "the third back stayed: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Under way, a search swaps Search's heading for a back arrow beside
    /// the field, as Spotify's does; the arrow and Back both return to the
    /// tiles, and only the next Back leaves Search.
    #[cfg(feature = "demo")]
    #[test]
    fn a_search_under_way_has_a_back_arrow_to_the_tiles() {
        let (mut app, ctx, root) = demo_phone("phone-search-arrow");
        ctx.enable_accesskit();
        app.open(Page::Search);
        app.apply(Action::Search("bonobo".into()), &ctx);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        let back_arrow = |app: &mut App| {
            let output = frame(app, &ctx, Vec::new());
            let tree = output.platform_output.accesskit_update.expect("a tree");
            tree.nodes
                .iter()
                .find(|(_, node)| node.label() == Some("Back"))
                .and_then(|(_, node)| node.bounds())
                .map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
        };
        frame(&mut app, &ctx, Vec::new());
        let arrow = back_arrow(&mut app).expect("no back arrow while searching");
        assert!(arrow.y < 80.0, "the arrow is not at the top: {arrow:?}");
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(
            !shown.contains_key("Search") || shown["Search"].y > 800.0,
            "the heading stayed over a search: {shown:?}"
        );
        tap(&mut app, &ctx, arrow);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        frame(&mut app, &ctx, Vec::new());
        assert!(app.search.committed.is_empty() && app.search.query.is_empty());
        assert_eq!(app.page(), &Page::Search);
        assert!(
            back_arrow(&mut app).is_none(),
            "the arrow stayed on the tiles"
        );
        // Back from results does the same.
        app.apply(Action::Search("bonobo".into()), &ctx);
        frame(&mut app, &ctx, Vec::new());
        app.actions.clear();
        assert!(app.back_pressed(&ctx));
        assert!(
            app.actions.iter().any(|a| matches!(a, Action::LeaveSearch))
                && !app.actions.iter().any(|a| matches!(a, Action::Back)),
            "back from results did not return to the tiles: {:?}",
            app.actions
        );
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        frame(&mut app, &ctx, Vec::new());
        assert!(app.back_pressed(&ctx));
        assert!(app.actions.iter().any(|a| matches!(a, Action::Back)));
        let _ = std::fs::remove_dir_all(root);
    }

    /// While the search box is focused, past searches are rows, as in
    /// Spotify's app: a tap searches again, the cross forgets one, and a
    /// button under them forgets them all.
    #[cfg(feature = "demo")]
    #[test]
    fn recent_searches_are_rows_while_typing() {
        let (mut app, ctx, root) = demo_phone("phone-recent-searches");
        ctx.enable_accesskit();
        app.settings.search_history = vec!["massive attack".into(), "bonobo".into()];
        app.search.committed.clear();
        app.search.typed_at = None;
        app.open(Page::Search);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let locate = |app: &mut App, label: &str| {
            ctx.memory_mut(|memory| memory.request_focus(Id::new("global-search")));
            let output = frame(app, &ctx, Vec::new());
            let tree = output.platform_output.accesskit_update.expect("a tree");
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap_or_else(|| panic!("no {label}"));
            let b = node.bounds().expect("a place");
            egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
        };
        let row = locate(&mut app, "bonobo");
        let other = locate(&mut app, "massive attack");
        assert!(other.y < row.y, "the rows are not a list");
        assert!((row.x - other.x).abs() < 1.0, "the rows are not a list");
        let picked = |app: &mut App, at, wanted: fn(&Action) -> bool| {
            app.actions.clear();
            tap(app, &ctx, at);
            assert!(app.actions.iter().any(wanted), "{:?}", app.actions);
        };
        picked(
            &mut app,
            row,
            |action| matches!(action, Action::Search(query) if query == "bonobo"),
        );
        let cross = locate(&mut app, "Remove “bonobo”");
        picked(
            &mut app,
            cross,
            |action| matches!(action, Action::ForgetSearch(query) if query == "bonobo"),
        );
        let clear = locate(&mut app, "Clear recent searches");
        picked(&mut app, clear, |action| {
            matches!(action, Action::ClearSearchHistory)
        });
        // With the keyboard down the recents stay; Back goes to the tiles,
        // then leaves Search.
        app.actions.clear();
        ctx.memory_mut(|memory| memory.surrender_focus(Id::new("global-search")));
        frame(&mut app, &ctx, Vec::new());
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(shown.contains_key("Recent searches"), "{shown:?}");
        assert!(app.back_pressed(&ctx));
        frame(&mut app, &ctx, Vec::new());
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(!shown.contains_key("Recent searches"), "{shown:?}");
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::Back)),
            "{:?}",
            app.actions
        );
        assert!(app.back_pressed(&ctx));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::Back)),
            "{:?}",
            app.actions
        );
        app.apply(Action::ClearSearchHistory, &ctx);
        assert!(app.settings.search_history.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    /// The device list is a sheet across the foot of the screen over a
    /// dimmed page, as Spotify's is: this phone named as such, a tap to
    /// connect, speakers named "Spotify Connect", and no computer's audio
    /// output picker.
    #[cfg(feature = "demo")]
    #[test]
    fn the_device_list_is_a_sheet_at_the_foot() {
        let (mut app, ctx, root) = demo_phone("phone-devices");
        app.local_ready = true;
        app.local_device_id = Some("local-demo".into());
        app.apply(Action::ToggleDevicesPopup, &ctx);
        assert!(app.show_devices);
        // The list is drawn with the app's other popups, after the page.
        let with_popup = |app: &mut App| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 880.0))),
                    ..Default::default()
                },
                |ui| {
                    show(app, ui);
                    super::super::devices::popup(app, ui.ctx());
                },
            );
            output.textures_delta.clear();
            output
        };
        for _ in 0..3 {
            with_popup(&mut app);
        }
        let shown = text_positions(&with_popup(&mut app));
        let title = shown
            .get("Connect to a device")
            .unwrap_or_else(|| panic!("no device sheet: {shown:?}"));
        assert!(
            title.x < 40.0,
            "the sheet does not span the screen: {title:?}"
        );
        assert!(title.y > 300.0, "the sheet is not at the foot: {title:?}");
        assert!(shown.contains_key("This phone"), "{shown:?}");
        assert!(
            !shown.keys().any(|words| words.contains("this computer")),
            "{shown:?}"
        );
        // Android plays through the system's output; phone mode on a
        // computer still has the computer's outputs to choose from.
        assert_eq!(
            shown.contains_key("Audio output"),
            !cfg!(target_os = "android"),
            "{shown:?}"
        );
        assert!(
            shown.contains_key("On your network, tap to connect"),
            "{shown:?}"
        );
        // A speaker is named by how it is reached, as Spotify's sheet
        // names it, not by the Web API's word for its kind.
        assert!(shown.contains_key("Spotify Connect"), "{shown:?}");
        assert!(!shown.contains_key("smartphone"), "{shown:?}");
        // The demo has no server to ask for more devices; its sheet
        // spun for ever.
        assert!(!app.devices_loading);
        assert_ne!(
            status_bar_colour(&ctx),
            Some(app.palette.window),
            "no dimming"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Every menu on the phone is a sheet across the whole screen, as
    /// Spotify's are: a menu that sets its own width opened as a narrow
    /// box in a corner. The sort sheet is titled and marks its choice.
    #[cfg(feature = "demo")]
    #[test]
    fn the_sort_sheet_and_the_account_drawer_open_as_spotify_s() {
        let (mut app, ctx, root) = demo_phone("phone-full-sheets");
        app.open(Page::Library);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let sort = shown
            .iter()
            .find(|(words, _)| words.as_str() == "Recently played")
            .map(|(_, at)| *at)
            .unwrap_or_else(|| panic!("no sort label: {shown:?}"));
        tap(&mut app, &ctx, sort + vec2(4.0, 6.0));
        let open = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let title = open
            .get("Sort by")
            .unwrap_or_else(|| panic!("no sort sheet: {open:?}"));
        assert!(
            title.y > 440.0,
            "the sort sheet is not at the foot: {title:?}"
        );
        assert_sheet_spans(&ctx, "sort");
        // Closed by a tap above it, then the account menu from the avatar
        // left of the page's title.
        tap(&mut app, &ctx, egui::pos2(206.0, 200.0));
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(!shown.contains_key("Sort by"), "the sort sheet stayed open");
        let heading = shown["Your Library"];
        tap(&mut app, &ctx, egui::pos2(24.0, heading.y + 12.0));
        let open = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(
            open.contains_key("Settings"),
            "no account menu from the avatar: {open:?}"
        );
        assert!(
            !open.contains_key("Keyboard shortcuts"),
            "a phone has no keyboard shortcuts"
        );
        // A drawer from the left edge, top to foot, with the page beside it.
        let drawers: Vec<egui::Rect> = ctx.memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .into_iter()
                .filter(|layer| layer.order == egui::Order::Foreground)
                .filter_map(|layer| memory.area_rect(layer.id))
                .collect()
        });
        assert!(
            drawers.iter().any(|rect| rect.left() <= 0.5
                && rect.top() <= 0.5
                && rect.bottom() >= screen(&ctx).bottom() - 0.5
                && (300.0..380.0).contains(&rect.width())),
            "the account menu is not a drawer at the left: {drawers:?}"
        );
        // A tap on the page beside it closes it, and does not reach the page.
        let before = app.page().clone();
        tap(&mut app, &ctx, egui::pos2(390.0, 500.0));
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(!shown.contains_key("Sign out"), "the drawer stayed open");
        assert_eq!(app.page(), &before, "the tap went through to the page");
        let _ = std::fs::remove_dir_all(root);
    }

    /// A sheet taller than the screen stays on it and scrolls: a song's
    /// menu with its playlist list opened ran off the top, its header and
    /// first rows out of reach. "Add to playlist" now opens a screen of its
    /// own, as Spotify's does, and raises no keyboard.
    #[cfg(feature = "demo")]
    #[test]
    fn a_long_sheet_stays_on_the_screen_and_scrolls() {
        let (mut app, ctx, root) = demo_phone("phone-long-sheet");
        app.open(Page::Playlist("pl1".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        // The playlist's first song.
        let song = *shown
            .get("Rosewood")
            .unwrap_or_else(|| panic!("no song on the playlist: {shown:?}"));
        // The row's three dots, at its right end.
        tap(&mut app, &ctx, egui::pos2(366.0, song.y + 10.0));
        // The screen shrinks to split screen: the song's menu is now taller
        // than it.
        let height = 560.0;
        SCREEN.with(|screen| screen.set(vec2(412.0, height)));
        for _ in 0..4 {
            frame(&mut app, &ctx, Vec::new());
        }
        let open = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let add = *open.get("Add to playlist").unwrap_or_else(|| {
            panic!(
                "no song menu: open {} actions {:?}",
                egui::Popup::is_any_open(&ctx),
                app.actions
            )
        });
        let rects: Vec<Rect> = ctx.memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .into_iter()
                .filter(|layer| layer.order == egui::Order::Foreground)
                .filter_map(|layer| memory.area_rect(layer.id))
                .collect()
        });
        let sheet = rects
            .iter()
            .max_by(|a, b| a.height().total_cmp(&b.height()))
            .unwrap_or_else(|| panic!("no sheet open"));
        assert!(
            sheet.top() >= 0.0 && sheet.bottom() <= height + 1.0,
            "the sheet runs off the screen: {sheet:?}"
        );
        let before = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let open_in = before
            .get("Open in Spotify")
            .copied()
            .unwrap_or(egui::pos2(0.0, 2000.0));
        eprintln!(
            "before: play next {:?} open in {:?}",
            before.get("Play next"),
            open_in
        );
        swipe(&mut app, &ctx, egui::pos2(206.0, height - 120.0), 300.0);
        for _ in 0..30 {
            frame(&mut app, &ctx, Vec::new());
        }
        let after = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let now = after
            .get("Open in Spotify")
            .copied()
            .unwrap_or_else(|| panic!("the sheet closed under a swipe: {after:?}"));
        assert!(
            now.y < open_in.y - 100.0 && now.y < height,
            "a swipe did not scroll the sheet: {open_in:?} then {now:?}"
        );
        // Back to the top of the sheet, where "Add to playlist" is.
        swipe(&mut app, &ctx, egui::pos2(206.0, 150.0), -600.0);
        for _ in 0..30 {
            frame(&mut app, &ctx, Vec::new());
        }
        let add = text_positions(&frame(&mut app, &ctx, Vec::new()))
            .get("Add to playlist")
            .copied()
            .unwrap_or(add);
        tap(&mut app, &ctx, add + vec2(4.0, 6.0));
        assert!(
            app.actions.iter().any(|action| matches!(
                action,
                Action::ShowDialog(crate::model::Dialog::AddToPlaylist { .. })
            )),
            "Add to playlist did not open its screen: {:?}",
            app.actions
        );
        assert!(
            !ctx.memory(|memory| memory.focused().is_some()),
            "Add to playlist focused a field, raising the keyboard"
        );
        SCREEN.with(|screen| screen.set(vec2(412.0, 880.0)));
        let _ = std::fs::remove_dir_all(root);
    }

    /// Spotify's playlist keeps its green play button on screen: once its
    /// place scrolls under the top bar, it stays astride the bar's foot,
    /// and still plays.
    #[cfg(feature = "demo")]
    #[test]
    fn a_scrolled_playlist_keeps_its_play_button_under_the_bar() {
        let (mut app, ctx, root) = demo_phone("phone-pinned-play");
        ctx.enable_accesskit();
        app.open(Page::Playlist("pl1".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let play = |app: &mut App| {
            let output = frame(app, &ctx, Vec::new());
            let tree = output.platform_output.accesskit_update.expect("a tree");
            // The page's big button, not the mini player's small one.
            tree.nodes.iter().find_map(|(_, node)| {
                let label = node.label()?;
                (node.supports_action(egui::accesskit::Action::Click)
                    && (label == "Play" || label == "Pause"))
                    .then(|| node.bounds())
                    .flatten()
                    .map(|b| {
                        Rect::from_min_max(
                            pos2(b.x0 as f32, b.y0 as f32),
                            pos2(b.x1 as f32, b.y1 as f32),
                        )
                    })
                    .filter(|rect| rect.width() > 50.0)
            })
        };
        let before = play(&mut app).expect("no play button on the page");
        for _ in 0..3 {
            swipe(&mut app, &ctx, pos2(206.0, 700.0), 500.0);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let pinned = play(&mut app).expect("the play button scrolled away");
        assert!(
            (pinned.center().y - TOP_BAR_HEIGHT).abs() < 8.0,
            "not at the bar's foot: {pinned:?} (was {before:?})"
        );
        assert!(
            (pinned.center().x - before.center().x).abs() < 1.0,
            "moved sideways: {pinned:?}"
        );
        tap(&mut app, &ctx, pinned.center());
        assert!(
            app.actions.iter().any(|action| matches!(
                action,
                Action::TogglePlay | Action::PlayFromRow { .. } | Action::PlayContext { .. }
            )),
            "a tap on the pinned button did nothing: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Spotify's artist page, like its playlists: shuffle beside the big
    /// button, Pause while this artist plays (a tap pauses, not restarts),
    /// and the button stays astride the bar's foot once scrolled.
    #[cfg(feature = "demo")]
    #[test]
    fn an_artist_page_has_shuffle_pause_and_a_pinned_play_button() {
        let (mut app, ctx, root) = demo_phone("phone-artist-play");
        ctx.enable_accesskit();
        app.open(Page::Artist("art0".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        if let Some(remote) = app.remote.as_mut() {
            remote.state.context = Some(crate::api::models::Context {
                uri: "spotify:artist:art0".into(),
                kind: "artist".into(),
            });
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        // The big button's label and place, and whether Shuffle is drawn.
        let look = |app: &mut App| {
            let output = frame(app, &ctx, Vec::new());
            let tree = output.platform_output.accesskit_update.expect("a tree");
            let mut big = None;
            let mut shuffle = false;
            for (_, node) in &tree.nodes {
                let Some(label) = node.label() else { continue };
                if label.starts_with("Shuffle") {
                    shuffle = true;
                }
                if let Some(b) = node.bounds()
                    && (label == "Play" || label == "Pause")
                    && b.x1 - b.x0 > 50.0
                {
                    big = Some((
                        label.to_string(),
                        Rect::from_min_max(
                            pos2(b.x0 as f32, b.y0 as f32),
                            pos2(b.x1 as f32, b.y1 as f32),
                        ),
                    ));
                }
            }
            (big, shuffle)
        };
        let (big, shuffle) = look(&mut app);
        let (label, before) = big.expect("no play button on the artist page");
        assert!(shuffle, "no Shuffle beside the play button");
        assert_eq!(label, "Pause", "the playing artist offers Play");
        for _ in 0..3 {
            swipe(&mut app, &ctx, pos2(206.0, 700.0), 500.0);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let (big, _) = look(&mut app);
        let (_, pinned) = big.expect("the play button scrolled away");
        assert!(
            (pinned.center().y - TOP_BAR_HEIGHT).abs() < 8.0,
            "not at the bar's foot: {pinned:?} (was {before:?})"
        );
        app.actions.clear();
        tap(&mut app, &ctx, pinned.center());
        let plays: Vec<_> = app
            .actions
            .iter()
            .filter(|action| matches!(action, Action::TogglePlay | Action::PlayContext { .. }))
            .collect();
        assert!(
            matches!(plays.as_slice(), [Action::TogglePlay]),
            "a tap on Pause restarted the artist: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Spotify's phone album header: the artist on a line of their own,
    /// then "Album • 2022"; the song count and length wait at the foot of
    /// the list, under the release date.
    #[cfg(feature = "demo")]
    #[test]
    fn an_album_names_its_artist_then_its_kind_and_year() {
        SCREEN.with(|screen| screen.set(vec2(412.0, 4000.0)));
        let (mut app, ctx, root) = demo_phone("phone-album-byline");
        app.open(Page::Album("alb0".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let find = |part: &str| {
            shown
                .iter()
                .filter(|(text, _)| text.contains(part))
                .map(|(text, pos)| (text.clone(), *pos))
                .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
        };
        let (_, artist) = find("Bonobo").expect("no artist in the header");
        let (kind_text, kind) = find("Album").expect("no kind in the header");
        let (_, year) = find("2022").expect("no year in the header");
        assert!(
            kind.y > artist.y + 10.0 && (year.y - kind.y).abs() < 4.0,
            "artist {artist:?}, then {kind_text:?} at {kind:?} with the year at {year:?}"
        );
        let (_, first_song) = find("Rosewood").expect("no songs");
        let (count_text, count) = find(" songs").expect("no song count");
        assert!(
            count.y > first_song.y,
            "{count_text:?} sits in the header at {count:?}, above the songs"
        );
        SCREEN.with(|screen| screen.set(vec2(412.0, 880.0)));
        let _ = std::fs::remove_dir_all(root);
    }

    /// The demo has no server, so it makes a new playlist itself: Create
    /// opens the new, empty playlist rather than spinning for ever.
    #[cfg(feature = "demo")]
    #[test]
    fn a_demo_playlist_is_made_and_opened() {
        let (mut app, ctx, root) = demo_phone("phone-demo-create");
        app.actions.push(Action::CreatePlaylist {
            name: "Road tunes".into(),
            public: false,
            add_uris: Vec::new(),
        });
        let whole = |app: &mut App| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(test_screen()),
                    ..Default::default()
                },
                |ui| app.frame_ui(ui),
            );
            output.textures_delta.clear();
            output
        };
        whole(&mut app);
        whole(&mut app);
        assert!(
            app.dialog.is_none(),
            "still on the name screen: {:?}",
            app.dialog
        );
        let Page::Playlist(id) = app.page().clone() else {
            panic!("the new playlist did not open: {:?}", app.page());
        };
        let page = app.playlist_pages.get(&id).expect("no page for it");
        assert!(
            matches!(&page.playlist, Loadable::Loaded(list) if list.name == "Road tunes"),
            "the new playlist's page is not ready"
        );
        assert!(page.items.is_complete(), "its empty list still loads");
        assert!(
            app.library
                .playlists
                .get()
                .is_some_and(|lists| lists.iter().any(|list| list.id == id)),
            "Your Library lacks the new playlist"
        );
        // Like Spotify's, the empty playlist invites songs, with no count
        // of none and no play button with nothing to play.
        ctx.enable_accesskit();
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let output = frame(&mut app, &ctx, Vec::new());
        let labels: Vec<String> = output
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("a tree")
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(str::to_owned))
            .collect();
        assert!(
            !labels
                .iter()
                .any(|label| label == "Play" || label == "Shuffle"),
            "an empty playlist offers Play: {labels:?}"
        );
        let shown = text_positions(&output);
        assert!(
            !shown.keys().any(|text| text.contains("0 songs")),
            "it counts no songs: {shown:?}"
        );
        let add = *shown
            .get("Find songs to add")
            .unwrap_or_else(|| panic!("no way to add songs: {shown:?}"));
        app.actions.clear();
        tap(&mut app, &ctx, add + vec2(6.0, 6.0));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::FocusSearch)),
            "Find songs to add did not open Search: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Spotify's phone toasts run the width of the screen, just above the
    /// mini player, not in a corner as on a computer.
    #[cfg(feature = "demo")]
    #[test]
    fn a_toast_spans_the_phone_above_the_mini_player() {
        let (mut app, ctx, root) = demo_phone("phone-toast");
        app.toast("Created Road tunes".to_string());
        let whole = |app: &mut App| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(test_screen()),
                    ..Default::default()
                },
                |ui| app.frame_ui(ui),
            );
            output.textures_delta.clear();
            output
        };
        whole(&mut app);
        let shown = text_positions(&whole(&mut app));
        let at = *shown
            .get("Created Road tunes")
            .unwrap_or_else(|| panic!("no toast: {shown:?}"));
        let mini_top = 880.0 - TABS_HEIGHT - MINI_GAP - MINI_HEIGHT;
        assert!(at.x < 60.0, "the toast sits off to the side: {at:?}");
        assert!(
            at.y < mini_top && at.y > mini_top - 70.0,
            "the toast is not just above the mini player ({mini_top}): {at:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Spotify's sleep timer: set from the queue's foot, it pauses the music
    /// when its time is up, or when the song ends.
    #[cfg(feature = "demo")]
    #[test]
    fn the_sleep_timer_pauses_the_music() {
        use crate::model::{SleepChoice, SleepDeadline};
        let (mut app, ctx, root) = demo_phone("phone-sleep-timer");
        let whole = |app: &mut App| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(test_screen()),
                    ..Default::default()
                },
                |ui| app.frame_ui(ui),
            );
            output.textures_delta.clear();
            output
        };
        // The queue's foot offers it.
        app.open(Page::Queue);
        whole(&mut app);
        let shown = text_positions(&whole(&mut app));
        let timer = *shown
            .get("Timer")
            .unwrap_or_else(|| panic!("no Timer at the queue's foot: {shown:?}"));
        tap(&mut app, &ctx, timer + vec2(4.0, -20.0));
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(
            shown.contains_key("Sleep timer"),
            "no sleep timer sheet: {shown:?}"
        );
        let fifteen = *shown.get("15 minutes").expect("no 15 minutes");
        app.actions.clear();
        tap(&mut app, &ctx, fifteen + vec2(4.0, 6.0));
        assert!(
            app.actions.iter().any(|action| matches!(
                action,
                Action::SetSleepTimer(Some(SleepChoice::Minutes(15)))
            )),
            "{:?}",
            app.actions
        );
        whole(&mut app);
        match app.sleep_timer {
            Some(SleepDeadline::At(at)) => {
                let left = at.saturating_duration_since(std::time::Instant::now());
                assert!(left.as_secs() > 890 && left.as_secs() <= 900, "{left:?}");
            }
            ref other => panic!("no deadline set: {other:?}"),
        }
        // The background step wakes for it, as a hidden app draws nothing.
        assert!(
            app.next_pass()
                .is_some_and(|due| due <= std::time::Duration::from_secs(900)),
            "nothing wakes the app for the timer"
        );
        // Its time is up: the music pauses and the timer goes, with no
        // frame drawn, as on a phone in a pocket.
        assert!(app.believed_playing(), "the demo plays");
        app.sleep_timer = Some(SleepDeadline::At(
            std::time::Instant::now() - std::time::Duration::from_secs(1),
        ));
        app.background_frame(&ctx);
        assert!(app.sleep_timer.is_none(), "the timer stayed");
        assert!(!app.believed_playing(), "the music plays on");

        // End of the song: the next one starting pauses it too.
        app.apply(Action::TogglePlay, &ctx);
        assert!(app.believed_playing());
        app.apply(Action::SetSleepTimer(Some(SleepChoice::EndOfTrack)), &ctx);
        let uri = app.now_playing().expect("a song").uri;
        assert!(
            matches!(&app.sleep_timer, Some(SleepDeadline::EndOf { uri: held, .. }) if *held == uri)
        );
        app.sleep_timer = Some(SleepDeadline::EndOf {
            uri: "spotify:track:before".into(),
            before: None,
            started: true,
        });
        app.background_frame(&ctx);
        assert!(app.sleep_timer.is_none() && !app.believed_playing());

        // After Next the coming song shows before the device plays it: the
        // timer waits for that song instead of ending on the old one.
        app.sleep_pause_check = None;
        app.apply(Action::TogglePlay, &ctx);
        let live = app.now_playing().expect("a song").uri;
        app.sleep_timer = Some(SleepDeadline::EndOf {
            uri: "spotify:track:coming".into(),
            before: Some(live),
            started: false,
        });
        app.background_frame(&ctx);
        assert!(app.sleep_timer.is_some(), "the timer ended before its song");
        assert!(app.believed_playing());

        // A restored song not yet started, with nothing playing: the timer
        // waits for it rather than ending at once.
        app.apply(Action::TogglePlay, &ctx);
        app.sleep_timer = Some(SleepDeadline::EndOf {
            uri: "spotify:track:restored".into(),
            before: None,
            started: false,
        });
        let saved = app.local.track.take();
        let saved_remote = app.remote.take();
        assert!(app.now_playing_live().is_none(), "something still plays");
        app.background_frame(&ctx);
        assert!(app.sleep_timer.is_some(), "the timer ended before its song");
        app.local.track = saved;
        app.remote = saved_remote;
        app.sleep_timer = None;
        app.apply(Action::TogglePlay, &ctx);
        assert!(app.believed_playing());

        // Paused in its song's last moments, the end-of-song timer waits
        // for the song to be resumed instead of ending unseen.
        let uri = app.now_playing().expect("a song").uri;
        app.apply(Action::TogglePlay, &ctx);
        app.background_frame(&ctx);
        assert!(!app.believed_playing());
        let remote = app.remote.as_mut().expect("the demo speaker");
        let duration = remote
            .state
            .item
            .as_ref()
            .map_or(0, crate::api::models::PlayableItem::duration_ms);
        remote.state.progress_ms = Some(duration - 200);
        remote.received_at = std::time::Instant::now();
        app.sleep_timer = Some(SleepDeadline::EndOf {
            uri,
            before: None,
            started: true,
        });
        app.background_frame(&ctx);
        assert!(
            app.sleep_timer.is_some(),
            "a pause near the end ended the timer"
        );
        app.sleep_timer = None;
        app.apply(Action::TogglePlay, &ctx);
        assert!(app.believed_playing());

        // A Pause from the lock screen that lands with the timer's end
        // leaves the music paused, not toggled back on.
        app.sleep_timer = Some(SleepDeadline::At(
            std::time::Instant::now() - std::time::Duration::from_secs(1),
        ));
        app.actions.push(Action::TogglePlay);
        app.background_frame(&ctx);
        assert!(app.sleep_timer.is_none());
        assert!(!app.believed_playing(), "the timer played the music again");

        // A device that refused the pause is paused again a little later.
        app.sleep_timer = None;
        app.apply(Action::TogglePlay, &ctx);
        app.sleep_timer = Some(SleepDeadline::At(
            std::time::Instant::now() - std::time::Duration::from_secs(1),
        ));
        app.background_frame(&ctx);
        assert!(app.sleep_pause_check.is_some(), "no check that it paused");
        assert_eq!(
            app.sleep_pause_check
                .as_ref()
                .and_then(|(_, _, song)| song.clone()),
            app.now_playing_live().map(|now| now.uri),
            "the check does not know the song it paused"
        );
        app.apply(Action::TogglePlay, &ctx);
        assert!(app.believed_playing());
        let song = app.now_playing_live().map(|now| now.uri);
        // Another song playing by then was started after the pause: the
        // listener's, left alone.
        app.sleep_pause_check = Some((
            std::time::Instant::now() - std::time::Duration::from_secs(1),
            app.target(),
            Some("spotify:track:another".into()),
        ));
        app.background_frame(&ctx);
        assert!(app.believed_playing(), "the check paused a newer song");
        assert!(app.sleep_pause_check.is_none());
        app.sleep_pause_check = Some((
            std::time::Instant::now() - std::time::Duration::from_secs(1),
            app.target(),
            song,
        ));
        app.background_frame(&ctx);
        assert!(
            !app.believed_playing(),
            "the refused pause was not tried again"
        );
        assert!(app.sleep_pause_check.is_none());

        // Music by then on another device than the one the timer paused is
        // the listener's: the check leaves it playing.
        app.apply(Action::TogglePlay, &ctx);
        assert!(app.believed_playing());
        app.sleep_pause_check = Some((
            std::time::Instant::now() - std::time::Duration::from_secs(1),
            crate::app::Target::Remote(Some("another-device".into())),
            app.now_playing_live().map(|now| now.uri),
        ));
        app.background_frame(&ctx);
        assert!(app.believed_playing(), "the check paused another device");
        assert!(app.sleep_pause_check.is_none());
        app.apply(Action::TogglePlay, &ctx);

        // Played again by the listener after the timer's pause: the check
        // does not pause it a second time.
        app.apply(Action::TogglePlay, &ctx);
        app.sleep_timer = Some(SleepDeadline::At(
            std::time::Instant::now() - std::time::Duration::from_secs(1),
        ));
        app.background_frame(&ctx);
        assert!(app.sleep_pause_check.is_some());
        app.apply(Action::TogglePlay, &ctx);
        assert!(app.sleep_pause_check.is_none(), "the resume kept the check");
        // So does a list started on shuffle, or a skip.
        app.sleep_pause_check = Some((std::time::Instant::now(), app.target(), None));
        app.apply(Action::ShufflePlay("spotify:playlist:pl1".into()), &ctx);
        assert!(
            app.sleep_pause_check.is_none(),
            "a shuffle play kept the check"
        );
        app.sleep_pause_check = Some((std::time::Instant::now(), app.target(), None));
        app.apply(Action::Next, &ctx);
        assert!(app.sleep_pause_check.is_none(), "a skip kept the check");
        assert!(app.believed_playing());

        // A device named without an id cannot be told from the next one,
        // so the timer pauses it without arming a second look.
        let selected = app.selected_device.take();
        let device = app
            .remote
            .as_mut()
            .and_then(|remote| remote.state.device.as_mut())
            .expect("the demo speaker");
        let id = device.id.take();
        assert_eq!(app.target(), crate::app::Target::Remote(None));
        app.sleep_timer = Some(SleepDeadline::At(
            std::time::Instant::now() - std::time::Duration::from_secs(1),
        ));
        app.background_frame(&ctx);
        assert!(!app.believed_playing(), "the timer did not pause");
        assert!(
            app.sleep_pause_check.is_none(),
            "a check was armed for a device without an id"
        );
        app.remote
            .as_mut()
            .and_then(|remote| remote.state.device.as_mut())
            .expect("the demo speaker")
            .id = id;
        app.selected_device = selected;

        // An hour reads as one, and turning the timer off says so.
        let said = |app: &App| app.toasts.last().map(|toast| toast.message.clone());
        app.apply(Action::SetSleepTimer(Some(SleepChoice::Minutes(60))), &ctx);
        assert_eq!(said(&app).as_deref(), Some("Sleep timer set: 1 hour"));
        app.apply(Action::SetSleepTimer(None), &ctx);
        assert!(app.sleep_timer.is_none());
        assert_eq!(said(&app).as_deref(), Some("Sleep timer turned off"));
        let _ = std::fs::remove_dir_all(root);
    }

    /// A seek dragged on one song and let go after the next one began does
    /// not move the new song; the same drag on one song seeks it.
    #[cfg(feature = "demo")]
    #[test]
    fn a_seek_let_go_on_another_song_is_dropped() {
        let (mut app, ctx, root) = demo_phone("phone-seek-song-change");
        ctx.enable_accesskit();
        app.apply(Action::SetPhonePlayer(true), &ctx);
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let output = frame(&mut app, &ctx, Vec::new());
        let tree = output.platform_output.accesskit_update.expect("a tree");
        let bar = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Playback position (%)"))
            .and_then(|(_, node)| node.bounds())
            .expect("no seek bar");
        let y = ((bar.y0 + bar.y1) / 2.0) as f32;
        let from = egui::pos2((bar.x0 + (bar.x1 - bar.x0) * 0.2) as f32, y);
        let to = egui::pos2((bar.x0 + (bar.x1 - bar.x0) * 0.7) as f32, y);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for change_song in [true, false] {
            app.actions.clear();
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(from), button(from, true)],
            );
            for step in 1..=4 {
                let at = from + (to - from) * step as f32 / 4.0;
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(at)]);
            }
            if change_song {
                let before = app.now_playing().map(|now| now.uri);
                app.apply(Action::Next, &ctx);
                frame(&mut app, &ctx, Vec::new());
                assert_ne!(app.now_playing().map(|now| now.uri), before);
            }
            frame(
                &mut app,
                &ctx,
                vec![button(to, false), egui::Event::PointerGone],
            );
            let seeks = app
                .actions
                .iter()
                .filter(|a| matches!(a, Action::Seek(_)))
                .count();
            if change_song {
                assert_eq!(seeks, 0, "the new song was seeked: {:?}", app.actions);
            } else {
                assert_eq!(seeks, 1, "no seek: {:?}", app.actions);
            }
            for _ in 0..3 {
                frame(&mut app, &ctx, Vec::new());
            }
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// A playlist's search icon opens "Find in playlist", which filters
    /// its songs as on Spotify's phone app; the field is not there before.
    #[cfg(feature = "demo")]
    #[test]
    fn a_playlist_can_be_searched_on_the_phone() {
        let (mut app, ctx, root) = demo_phone("phone-find-in-playlist");
        ctx.enable_accesskit();
        app.open(Page::Playlist("pl1".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let output = frame(&mut app, &ctx, Vec::new());
        assert!(!text_positions(&output).contains_key("Find in playlist"));
        let tree = output.platform_output.accesskit_update.expect("a tree");
        let find = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Find in list"))
            .and_then(|(_, node)| node.bounds())
            .map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
            .expect("no search icon on the playlist");
        tap(&mut app, &ctx, find);
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(shown.contains_key("Find in playlist"), "{shown:?}");
        frame(&mut app, &ctx, Vec::new());
        frame(&mut app, &ctx, vec![egui::Event::Text("rose".into())]);
        frame(&mut app, &ctx, Vec::new());
        assert_eq!(app.playlist_pages["pl1"].filter, "rose");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Your Library keeps its place when Android makes the window afresh,
    /// as the other pages do.
    #[cfg(feature = "demo")]
    #[test]
    fn your_library_keeps_its_place_through_a_new_window() {
        let (mut app, ctx, root) = demo_phone("phone-library-scroll");
        app.open(Page::Library);
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        // Scrolled down in Albums.
        ctx.data_mut(|data| {
            data.insert_temp(
                Id::new("sidebar-filter"),
                crate::settings::LibraryShelf::Albums,
            );
            data.insert_temp(Id::new("sidebar-filter-all"), false);
        });
        frame(&mut app, &ctx, Vec::new());
        let key = app.page_scroll.as_ref().expect("no place kept").0.clone();
        // The demo's Albums shelf scrolls a little way only.
        app.restore_scroll = Some((key.clone(), 24.0));
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let place = |app: &App| {
            app.page_scroll
                .as_ref()
                .filter(|(at, _)| *at == key)
                .map(|at| at.1)
        };
        assert_eq!(place(&app), Some(24.0));
        let ctx = egui::Context::default();
        app.attach(&ctx);
        crate::theme::apply(&ctx, &app.palette);
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        assert_eq!(place(&app), Some(24.0), "the new window lost the place");
        assert_eq!(
            ctx.data(
                |data| data.get_temp::<crate::settings::LibraryShelf>(Id::new("sidebar-filter"))
            ),
            Some(crate::settings::LibraryShelf::Albums),
            "the new window lost the shelf"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Home's Podcasts view with nothing to show says so and offers a way
    /// to find some, rather than an empty page.
    #[cfg(feature = "demo")]
    #[test]
    fn an_empty_podcasts_view_says_so() {
        let (mut app, ctx, root) = demo_phone("phone-podcasts-empty");
        app.home.podcasts.clear();
        app.home.podcasts_answered = true;
        app.home_shelves = crate::model::HomeShelves::Podcasts;
        app.open(Page::Home);
        frame(&mut app, &ctx, Vec::new());
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(shown.contains_key("No podcasts yet"), "{shown:?}");
        let find = *shown.get("Find podcasts").expect("no way to find podcasts");
        app.actions.clear();
        tap(&mut app, &ctx, find + vec2(4.0, 6.0));
        assert!(
            app.actions.iter().any(|a| matches!(a, Action::FocusSearch)),
            "{:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A playlist made in the demo with songs (a saved queue) holds them
    /// at once, as there is no server to add them.
    #[cfg(feature = "demo")]
    #[test]
    fn a_demo_playlist_keeps_the_songs_it_was_made_with() {
        let (mut app, ctx, root) = demo_phone("phone-demo-made-songs");
        let uri = app.now_playing().expect("a song").uri;
        app.apply(
            Action::CreatePlaylist {
                name: "Saved queue".into(),
                public: false,
                add_uris: vec![uri.clone()],
            },
            &ctx,
        );
        let Page::Playlist(id) = app.page().clone() else {
            panic!("the new playlist did not open: {:?}", app.page());
        };
        let page = &app.playlist_pages[&id];
        let rows: Vec<&str> = page
            .items
            .items
            .iter()
            .filter_map(|row| row.item.as_ref().map(|item| item.uri()))
            .collect();
        assert_eq!(rows, [uri.as_str()]);
        assert_eq!(
            page.playlist
                .get()
                .and_then(|p| p.tracks.as_ref())
                .map(|t| t.total),
            Some(1)
        );
        assert!(app.new_playlist_songs.is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    /// "Add to playlist" opens Spotify's screen of its own on the phone:
    /// Cancel, the playlists to tick with Liked Songs first, and Done,
    /// which alone changes anything.
    #[cfg(feature = "demo")]
    #[test]
    fn add_to_playlist_is_a_screen_with_ticks_and_done() {
        let (mut app, ctx, root) = demo_phone("phone-add-to-playlist");
        let track = app
            .offline_catalogue
            .as_ref()
            .and_then(|catalogue| catalogue.tracks.as_ref())
            .expect("demo songs")
            .items
            .iter()
            .find(|track| app.is_saved(&track.uri) == Some(false))
            .expect("a song not in Liked Songs")
            .clone();
        let uri = track.uri.clone();
        let open = |app: &mut App| {
            app.dialog = Some(crate::model::Dialog::AddToPlaylist {
                item: Box::new(crate::api::models::PlayableItem::Track(track.clone())),
            });
        };
        let run = |app: &mut App, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(test_screen()),
                    events,
                    ..Default::default()
                },
                // The screen alone: the page under it has its own Liked
                // Songs.
                |ui| super::super::dialogs::show(app, ui.ctx()),
            );
            output.textures_delta.clear();
            text_positions(&output)
        };
        let tap_at = |app: &mut App, at: egui::Pos2| {
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            run(app, vec![egui::Event::PointerMoved(at), press(true)]);
            run(app, vec![press(false)]);
        };
        open(&mut app);
        run(&mut app, Vec::new());
        let shown = run(&mut app, Vec::new());
        for words in ["Add to playlist", "Cancel", "Liked Songs", "Done"] {
            assert!(shown.contains_key(words), "no {words}: {shown:?}");
        }
        // Ticking Liked Songs changes nothing until Done.
        tap_at(&mut app, shown["Liked Songs"] + vec2(4.0, 6.0));
        assert!(
            app.actions.is_empty(),
            "a tick acted at once: {:?}",
            app.actions
        );
        let shown = run(&mut app, Vec::new());
        tap_at(&mut app, shown["Done"] + vec2(4.0, 6.0));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::ToggleSaved(saved) if *saved == uri)),
            "Done did not save the song: {:?}",
            app.actions
        );
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::CloseDialog))
        );
        // Cancel drops the ticks.
        app.actions.clear();
        app.dialog = None;
        run(&mut app, Vec::new());
        open(&mut app);
        let shown = run(&mut app, Vec::new());
        tap_at(&mut app, shown["Liked Songs"] + vec2(4.0, 6.0));
        let shown = run(&mut app, Vec::new());
        tap_at(&mut app, shown["Cancel"] + vec2(4.0, 6.0));
        assert!(
            matches!(app.actions.as_slice(), [Action::CloseDialog]),
            "Cancel did more than close: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A search typed in the demo was sent to a Spotify that never
    /// answers, so it sat on "Loading..." for ever. It looks through the
    /// sample catalogue instead: a name finds its song, a word nothing
    /// has says so.
    #[cfg(feature = "demo")]
    #[test]
    fn a_demo_search_finds_what_the_demo_holds() {
        let (mut app, ctx, root) = demo_phone("phone-demo-search");
        app.open(Page::Search);
        let search = |app: &mut App, query: &str| {
            app.search.query = query.into();
            app.actions.push(Action::Search(query.into()));
            // The whole app's frame, which carries out the search.
            let whole = |app: &mut App| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(test_screen()),
                        ..Default::default()
                    },
                    |ui| app.frame_ui(ui),
                );
                output.textures_delta.clear();
                output
            };
            whole(app);
            text_positions(&whole(app))
        };
        let song = app
            .offline_catalogue
            .as_ref()
            .unwrap()
            .tracks
            .as_ref()
            .unwrap()
            .items[3]
            .name
            .clone();
        let shown = search(&mut app, &song.to_uppercase());
        let Loadable::Loaded(results) = &app.search.results else {
            panic!("the search never finished");
        };
        assert!(
            results
                .tracks
                .as_ref()
                .is_some_and(|page| page.items.iter().any(|track| track.name == song)),
            "{song} not found"
        );
        assert!(
            shown.contains_key(song.as_str()),
            "{song} not shown: {shown:?}"
        );
        // A Browse tile searches its category's name and finds playlists.
        let tile = app.search.categories.get().expect("demo tiles")[5]
            .name
            .clone();
        search(&mut app, &tile);
        assert!(
            app.search.results.get().is_some_and(|results| results
                .playlists
                .as_ref()
                .is_some_and(|page| !page.items.is_empty())),
            "the {tile} tile found no playlists"
        );
        let shown = search(&mut app, "zzqx nothing");
        assert!(
            matches!(&app.search.results, Loadable::Loaded(results) if results.is_empty()),
            "an unknown word left the search loading"
        );
        assert!(
            shown.keys().any(|text| text.starts_with("No results")),
            "no empty note: {shown:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// No demo page is left saying "Loading…": the sample data has no
    /// server to wait for, so anything still loading once the page settles
    /// is waiting for ever (Liked Songs ended in such a row).
    #[cfg(feature = "demo")]
    #[test]
    fn no_demo_page_is_left_loading() {
        fn texts(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
            match shape {
                egui::epaint::Shape::Text(text) => out.push(text.galley.job.text.clone()),
                egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
                _ => {}
            }
        }
        SCREEN.with(|screen| screen.set(vec2(412.0, 4000.0)));
        let (mut app, ctx, root) = demo_phone("phone-none-loading");
        let views = [
            (Page::Home, false),
            (Page::Search, false),
            (Page::Library, false),
            (Page::LikedSongs, false),
            (Page::Playlist("pl1".into()), false),
            (Page::Playlist("pl3".into()), false),
            (Page::Album("alb0".into()), false),
            (Page::Album("alb3".into()), false),
            (Page::Artist("art0".into()), false),
            (Page::Artist("art2".into()), false),
            (Page::Show("sh0".into()), false),
            (Page::Queue, false),
            (Page::Settings, false),
            (Page::Home, true),
        ];
        let mut stuck = Vec::new();
        for (page, player) in views {
            app.open(page.clone());
            for action in std::mem::take(&mut app.actions) {
                app.apply(action, &ctx);
            }
            app.set_phone_player(player);
            for _ in 0..6 {
                frame(&mut app, &ctx, Vec::new());
                for action in std::mem::take(&mut app.actions) {
                    app.apply(action, &ctx);
                }
            }
            let output = frame(&mut app, &ctx, Vec::new());
            let mut painted = Vec::new();
            for clipped in &output.shapes {
                texts(&clipped.shape, &mut painted);
            }
            if painted.iter().any(|text| text == "Loading…") {
                stuck.push(if player {
                    "player".to_owned()
                } else {
                    format!("{page:?}")
                });
            }
        }
        SCREEN.with(|screen| screen.set(vec2(412.0, 880.0)));
        assert!(stuck.is_empty(), "still loading: {stuck:?}");
        assert!(!app.library.liked.loading);
        let _ = std::fs::remove_dir_all(root);
    }

    /// No text on a demo page is cut off by the edge of what holds it
    /// (long names end in an ellipsis instead), and no two texts are drawn
    /// over each other. An episode's title stopped mid-word at its row's
    /// edge, and its "Played" ran under the row's menu button.
    #[cfg(feature = "demo")]
    #[test]
    fn no_demo_text_is_cut_off_or_drawn_over_another() {
        fn texts(shape: &egui::epaint::Shape, clip: Rect, out: &mut Vec<(String, Rect, Rect)>) {
            match shape {
                egui::epaint::Shape::Text(text) if !text.galley.job.text.trim().is_empty() => {
                    out.push((
                        text.galley.job.text.clone(),
                        text.galley.rect.translate(text.pos.to_vec2()),
                        clip,
                    ));
                }
                egui::epaint::Shape::Vec(shapes) => {
                    shapes.iter().for_each(|shape| texts(shape, clip, out));
                }
                _ => {}
            }
        }
        SCREEN.with(|screen| screen.set(vec2(412.0, 4000.0)));
        let (mut app, ctx, root) = demo_phone("phone-text-cut");
        let screen = test_screen();
        let views = [
            (Page::Home, false),
            (Page::Search, false),
            (Page::Library, false),
            (Page::LikedSongs, false),
            (Page::Playlist("pl1".into()), false),
            (Page::Album("alb0".into()), false),
            (Page::Artist("art0".into()), false),
            (Page::Show("sh0".into()), false),
            (Page::Queue, false),
            (Page::Settings, false),
            (Page::Home, true),
        ];
        let mut faults = Vec::new();
        for (page, player) in views {
            let name = if player {
                "player".to_owned()
            } else {
                format!("{page:?}")
            };
            app.open(page.clone());
            for action in std::mem::take(&mut app.actions) {
                app.apply(action, &ctx);
            }
            app.set_phone_player(player);
            for _ in 0..6 {
                frame(&mut app, &ctx, Vec::new());
            }
            let output = frame(&mut app, &ctx, Vec::new());
            let mut found = Vec::new();
            for clipped in &output.shapes {
                texts(&clipped.shape, clipped.clip_rect, &mut found);
            }
            // What shows of each text: shelves that run on past the
            // screen's edge are cut there on purpose.
            let shown: Vec<(String, Rect, Rect)> = found
                .into_iter()
                .filter(|(_, rect, clip)| clip.intersects(*rect))
                .collect();
            for (text, rect, clip) in &shown {
                let cut = rect.right() > clip.right() + 1.0 && clip.right() < screen.right() - 1.0;
                if cut && rect.left() >= clip.left() - 1.0 {
                    faults.push(format!(
                        "{name}: {text:?} at {rect:?} cut at {:.0}",
                        clip.right()
                    ));
                }
            }
            // A page longer than the screen runs on under the floating
            // mini player and tabs, and scrolls clear of them at its end;
            // only overlaps above them count. (Windows' Settings is long
            // enough to reach them even here.)
            let chrome_top = screen.bottom() - bottom_height(&app, &ctx);
            for (index, (text, rect, clip)) in shown.iter().enumerate() {
                let visible = rect.intersect(*clip);
                for (other, other_rect, other_clip) in &shown[index + 1..] {
                    // A text drawn again a step off is its own shadow.
                    if other == text {
                        continue;
                    }
                    let other_visible = other_rect.intersect(*other_clip);
                    let overlap = visible.intersect(other_visible);
                    if overlap.is_positive()
                        && overlap.top() < chrome_top
                        && overlap.width() > 2.0
                        && overlap.height() > visible.height().min(other_visible.height()) * 0.4
                    {
                        faults.push(format!(
                            "{name}: {text:?} at {visible:?} over {other:?} at {other_visible:?}"
                        ));
                    }
                }
            }
        }
        SCREEN.with(|screen| screen.set(vec2(412.0, 880.0)));
        assert!(faults.is_empty(), "{}", faults.join("\n"));
        let _ = std::fs::remove_dir_all(root);
    }

    /// A page opened from a tab keeps that tab lit, as Spotify does: a
    /// playlist opened from Your Library lights Your Library, and one
    /// opened from Home lights Home.
    #[cfg(feature = "demo")]
    #[test]
    fn a_page_keeps_the_tab_it_was_opened_from_lit() {
        let (mut app, _ctx, root) = demo_phone("phone-lit-tab");
        app.open(Page::Library);
        app.open(Page::Playlist("pl1".into()));
        assert!(lit_tab(&app) == Some(Tab::Library));
        app.open(Page::Artist("art0".into()));
        assert!(lit_tab(&app) == Some(Tab::Library));
        app.open(Page::Home);
        app.open(Page::Album("alb0".into()));
        assert!(lit_tab(&app) == Some(Tab::Home));
        let _ = std::fs::remove_dir_all(root);
    }

    /// Every button on every demo page and the player, tapped, and every
    /// row held: whatever opens is a phone sheet across the screen's width
    /// or the account drawer, never a desktop popup beside what opened it.
    /// The theme pickers' small popups stayed put as the page scrolled. The
    /// screen is made tall enough to show each page whole, so nothing needs
    /// scrolling to.
    #[cfg(feature = "demo")]
    #[test]
    fn everything_a_tap_opens_is_a_phone_sheet() {
        SCREEN.with(|screen| screen.set(vec2(412.0, 4000.0)));
        let (mut app, ctx, root) = demo_phone("phone-every-popup");
        let screen = test_screen();
        let views = [
            Page::Home,
            Page::Search,
            Page::Library,
            Page::LikedSongs,
            Page::Playlist("pl1".into()),
            Page::Album("alb0".into()),
            Page::Artist("art0".into()),
            Page::Show("sh0".into()),
            Page::Queue,
            Page::Settings,
        ]
        .into_iter()
        .map(|page| (page, false))
        .chain([(Page::Home, true)]);
        let mut faults = Vec::new();
        let mut opened = 0;
        let mut taps = 0;
        for (page, player) in views {
            let name = if player {
                "player".to_owned()
            } else {
                format!("{page:?}")
            };
            // What took a click last pass, in reading order (the layers
            // come in no fixed order), one per place.
            let clickable = || {
                let mut found = ctx.viewport(|viewport| {
                    viewport
                        .prev_pass
                        .widgets
                        .layers()
                        .flat_map(|(_, rects)| rects.iter())
                        .filter(|widget| widget.sense.senses_click() && widget.enabled)
                        .filter(|widget| screen.contains_rect(widget.rect))
                        .map(|widget| widget.rect)
                        .collect::<Vec<_>>()
                });
                found.sort_by(|a, b| {
                    (a.min.y, a.min.x)
                        .partial_cmp(&(b.min.y, b.min.x))
                        .expect("finite")
                });
                found.dedup_by(|a, b| (a.min - b.min).length() < 1.0);
                found
            };
            let show = |app: &mut App| {
                egui::Popup::close_all(&ctx);
                ctx.memory_mut(|memory| memory.stop_text_input());
                app.dialog = None;
                app.show_devices = false;
                app.actions.clear();
                app.open(page.clone());
                for action in std::mem::take(&mut app.actions) {
                    app.apply(action, &ctx);
                }
                app.set_phone_player(player);
                lyrics_for_song(app, Loadable::Loaded(None));
                for _ in 0..4 {
                    frame(app, &ctx, Vec::new());
                }
                clickable()
            };
            let buttons = show(&mut app);
            let mut fresh = true;
            for (index, rect) in buttons.iter().enumerate() {
                for held in [false, true] {
                    // Rows are what a finger holds for a menu.
                    if held && (rect.width() < 300.0 || rect.height() < 44.0) {
                        continue;
                    }
                    if !fresh {
                        show(&mut app);
                    }
                    taps += 1;
                    if held {
                        long_press(&mut app, &ctx, rect.center());
                    } else {
                        tap(&mut app, &ctx, rect.center());
                    }
                    // Menus the app opens itself, rather than egui.
                    for action in std::mem::take(&mut app.actions) {
                        if matches!(action, Action::ToggleDevicesPopup) {
                            app.apply(action, &ctx);
                        }
                    }
                    frame(&mut app, &ctx, Vec::new());
                    frame(&mut app, &ctx, Vec::new());
                    let areas: Vec<Rect> = ctx.memory(|memory| {
                        memory
                            .areas()
                            .visible_layer_ids()
                            .into_iter()
                            .filter(|layer| layer.order == egui::Order::Foreground)
                            .filter_map(|layer| memory.area_rect(layer.id))
                            .collect()
                    });
                    if !areas.is_empty() {
                        opened += 1;
                    }
                    for area in areas {
                        let sheet = area.width() >= screen.width() - 1.0
                            && area.bottom() >= screen.bottom() - 1.0;
                        let drawer = area.left() <= 0.5
                            && area.top() <= 0.5
                            && area.bottom() >= screen.bottom() - 1.0;
                        if !sheet && !drawer {
                            faults.push(format!(
                                "{name}: {} #{index} at {rect:?} opened {area:?}",
                                if held { "holding" } else { "tapping" }
                            ));
                        }
                    }
                    // Put away; the page is laid out afresh only if the
                    // tap moved what was on it.
                    egui::Popup::close_all(&ctx);
                    ctx.memory_mut(|memory| memory.stop_text_input());
                    app.dialog = None;
                    app.show_devices = false;
                    app.actions.clear();
                    frame(&mut app, &ctx, Vec::new());
                    frame(&mut app, &ctx, Vec::new());
                    fresh = clickable() == buttons;
                }
            }
        }
        SCREEN.with(|screen| screen.set(vec2(412.0, 880.0)));
        eprintln!("{taps} taps and holds, {opened} opened something");
        assert!(opened > 10, "hardly anything opened: {opened}");
        assert!(
            faults.is_empty(),
            "not phone sheets:\n{}",
            faults.join("\n")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A setting's drop-down opens its choices in a sheet at the foot, as
    /// Spotify's settings do, and a tap on one picks it and closes it: a
    /// desktop combo box's popup stayed put while the page scrolled.
    #[cfg(feature = "demo")]
    #[test]
    fn a_settings_choice_opens_as_a_sheet() {
        let (mut app, ctx, root) = demo_phone("phone-settings-choice");
        ctx.enable_accesskit();
        app.open(Page::Settings);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        let find = |app: &mut App, role: egui::accesskit::Role, label: &str| {
            let output = frame(app, &ctx, Vec::new());
            let tree = output.platform_output.accesskit_update.expect("a tree");
            tree.nodes
                .iter()
                .find(|(_, node)| node.role() == role && node.label() == Some(label))
                .and_then(|(_, node)| node.bounds())
                .map(|b| egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))
        };
        let mut field = None;
        for _ in 0..40 {
            frame(&mut app, &ctx, Vec::new());
            if let Some(at) = find(&mut app, egui::accesskit::Role::ComboBox, "Theme")
                && (150.0..650.0).contains(&at.y)
            {
                field = Some(at);
                break;
            }
            swipe(&mut app, &ctx, egui::pos2(206.0, 650.0), 40.0);
            // Still gliding, the page takes a tap as a stop.
            for _ in 0..60 {
                frame(&mut app, &ctx, Vec::new());
            }
        }
        let field = field.expect("never found the Theme choice");
        tap(&mut app, &ctx, field);
        frame(&mut app, &ctx, Vec::new());
        assert_sheet_spans(&ctx, "theme");
        let light = find(&mut app, egui::accesskit::Role::Button, "Light")
            .expect("no Light choice in the sheet");
        assert!(
            light.y > 500.0,
            "the choices are not at the foot: {light:?}"
        );
        tap(&mut app, &ctx, light);
        assert!(
            app.actions.iter().any(|action| matches!(
                action,
                Action::SetTheme(crate::settings::ThemeChoice::Light)
            )),
            "picking Light did nothing: {:?}",
            app.actions
        );
        frame(&mut app, &ctx, Vec::new());
        frame(&mut app, &ctx, Vec::new());
        assert!(!egui::Popup::is_any_open(&ctx), "the sheet stayed open");
        let _ = std::fs::remove_dir_all(root);
    }

    /// A setting's switch sits beside its title at the right edge, as in
    /// Spotify's settings, not on a line of its own under the words.
    #[cfg(feature = "demo")]
    #[test]
    fn settings_switches_sit_beside_their_titles() {
        let (mut app, ctx, root) = demo_phone("phone-settings-switches");
        ctx.enable_accesskit();
        app.open(Page::Settings);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        let mut checked = Vec::new();
        for _ in 0..30 {
            frame(&mut app, &ctx, Vec::new());
            let output = frame(&mut app, &ctx, Vec::new());
            let titles = text_positions(&output);
            let tree = output.platform_output.accesskit_update.expect("a tree");
            for (_, node) in &tree.nodes {
                if node.role() != egui::accesskit::Role::CheckBox {
                    continue;
                }
                let (Some(label), Some(b)) = (node.label(), node.bounds()) else {
                    continue;
                };
                // Audio cache's switch shares its line with the cache sizes.
                if label == "Audio cache" {
                    continue;
                }
                let Some(title) = titles.get(label) else {
                    continue;
                };
                let middle = ((b.y0 + b.y1) / 2.0) as f32;
                // A section heading of the same name sits at the page's edge,
                // outside the card.
                if title.x < 30.0 || !(120.0..700.0).contains(&title.y) {
                    continue;
                }
                assert!(
                    (-4.0..45.0).contains(&(middle - title.y)) && b.x0 > 300.0,
                    "the switch for {label} is not beside its title: {b:?} vs {title:?}"
                );
                checked.push(label.to_string());
            }
            swipe(&mut app, &ctx, egui::pos2(206.0, 650.0), 300.0);
        }
        for label in ["Gapless playback", "Colour from album art"] {
            assert!(
                checked.iter().any(|seen| seen == label),
                "never checked {label}: {checked:?}"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Settings fits the phone's width from top to bottom: the equalizer's
    /// sliders ran past the edge and widened every section below them, and
    /// settings only a desktop has (tray, mini player window, MilkDrop,
    /// updates, keyboard shortcuts) are not offered.
    #[cfg(feature = "demo")]
    #[test]
    fn settings_fit_the_phone_and_offer_nothing_desktop_only() {
        let (mut app, ctx, root) = demo_phone("phone-settings-fit");
        app.open(Page::Settings);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut wide = Vec::new();
        let mut last = Vec::new();
        for _ in 0..40 {
            for _ in 0..2 {
                frame(&mut app, &ctx, Vec::new());
            }
            let output = frame(&mut app, &ctx, Vec::new());
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                let mut stack = vec![&clipped.shape];
                while let Some(shape) = stack.pop() {
                    match shape {
                        egui::Shape::Text(text) => {
                            let words = text.galley.text().to_owned();
                            let right = text.pos.x + text.galley.size().x;
                            // Below the tabs is off the page.
                            if text.pos.y < 780.0 && right > 413.0 && !words.trim().is_empty() {
                                wide.push((words.clone(), right));
                            }
                            texts.push(words);
                        }
                        egui::Shape::Vec(shapes) => stack.extend(shapes.iter()),
                        _ => {}
                    }
                }
            }
            texts.sort();
            if texts == last {
                break;
            }
            seen.extend(texts.iter().cloned());
            last = texts;
            swipe(&mut app, &ctx, egui::pos2(206.0, 650.0), 400.0);
        }
        assert!(seen.contains("About"), "never reached the end: {seen:?}");
        assert!(wide.is_empty(), "past the right edge: {wide:?}");
        let paths: Vec<_> = seen
            .iter()
            .filter(|words| words.contains(root.to_str().expect("a path")))
            .collect();
        assert!(paths.is_empty(), "app folders shown on a phone: {paths:?}");
        let computer_words: Vec<_> = seen
            .iter()
            // Phone mode on a computer still uses the computer's proxy
            // settings, so the proxy note keeps their words there.
            .filter(|words| {
                cfg!(target_os = "android") || !words.starts_with("Off ignores environment")
            })
            .filter(|words| {
                ["macOS", "Windows", "Linux", "environment variable"]
                    .iter()
                    .any(|computer| words.contains(computer))
            })
            .collect();
        assert!(
            computer_words.is_empty(),
            "a computer's words on a phone: {computer_words:?}"
        );
        for desktop_only in [
            "Spotify Soloist",
            "Tray icon",
            "Custom title bar",
            "Middle-click autoscroll",
            "Mini player",
            "MilkDrop",
            "Keyboard shortcuts",
            "Open themes folder",
            "Compact library sidebar",
            "Start with your computer",
            "Choose folder",
            "Playback on this computer",
        ] {
            assert!(
                !seen.contains(desktop_only),
                "{desktop_only} is offered on a phone"
            );
        }
        // A computer in the phone layout keeps its own updater's choices.
        assert_eq!(
            seen.contains("Updates"),
            !cfg!(target_os = "android"),
            "{seen:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(feature = "demo")]
    /// An artist's page on the phone is Spotify's: the name over a photo
    /// across the screen, no "Artist" label, and the popular songs ranked.
    #[cfg(feature = "demo")]
    #[test]
    fn an_artist_page_ranks_popular_songs_under_a_full_width_photo() {
        let (mut app, ctx, root) = demo_phone("phone-artist");
        app.open(Page::Artist("art0".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(!shown.contains_key("Artist"), "an Artist label: {shown:?}");
        let popular = shown
            .get("Popular")
            .unwrap_or_else(|| panic!("no Popular: {shown:?}"));
        // The name sits low in the photo, well above Popular.
        let name = shown
            .get("Bonobo")
            .filter(|at| at.y < popular.y - 60.0)
            .unwrap_or_else(|| panic!("no name over the photo: {shown:?}"));
        assert!(name.x < 24.0, "the name is not at the margin: {name:?}");
        for rank in ["2", "3"] {
            let at = shown
                .get(rank)
                .unwrap_or_else(|| panic!("no rank {rank}: {shown:?}"));
            assert!(at.x < 30.0 && at.y > popular.y, "rank {rank} at {at:?}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// An artist's photo runs up behind the back button, which still takes
    /// a tap; scrolled past the photo, the bar shows the artist's name.
    #[cfg(feature = "demo")]
    #[test]
    fn the_artist_photo_runs_behind_the_back_button() {
        let (mut app, ctx, root) = demo_phone("phone-artist-bar");
        app.open(Page::Home);
        app.open(Page::Artist("art0".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let name = shown["Bonobo"];
        // Without a bar above it the photo, and the name at its foot, sit
        // a bar's height higher than on other pages.
        assert!(name.y < 300.0, "the photo starts under a bar: {name:?}");
        swipe(&mut app, &ctx, egui::pos2(200.0, 600.0), 500.0);
        for _ in 0..30 {
            frame(&mut app, &ctx, Vec::new());
        }
        // Centred in the bar, unlike the song rows' artist names under it.
        let output = frame(&mut app, &ctx, Vec::new());
        let titled = output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
                text.galley.text() == "Bonobo" && text.pos.y < TOP_BAR_HEIGHT && text.pos.x > 150.0
            }
            _ => false,
        });
        assert!(titled, "no name in the bar after scrolling");
        tap(&mut app, &ctx, egui::pos2(26.0, 24.0));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::Back)),
            "the back button took no tap: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Once a playlist's name has scrolled away the bar fills and shows it,
    /// as Spotify's does; the back button stays over it, and the bar is
    /// plain while the name is still in view.
    #[cfg(feature = "demo")]
    #[test]
    fn a_playlist_names_itself_in_the_bar_once_scrolled() {
        // Liked Songs has a cover hero too and names itself the same way.
        for (page, name) in [
            (Page::Playlist("pl1".into()), "Late night focus"),
            (Page::LikedSongs, "Liked Songs"),
        ] {
            let (mut app, ctx, root) = demo_phone(&format!("phone-bar-{name}"));
            app.open(Page::Home);
            app.open(page);
            for action in std::mem::take(&mut app.actions) {
                app.apply(action, &ctx);
            }
            for _ in 0..3 {
                frame(&mut app, &ctx, Vec::new());
            }
            let in_bar = |output: &egui::FullOutput| {
                output.shapes.iter().any(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => {
                        text.galley.text() == name
                            && text.pos.y < TOP_BAR_HEIGHT
                            && text.pos.x > 100.0
                    }
                    _ => false,
                })
            };
            assert!(
                !in_bar(&frame(&mut app, &ctx, Vec::new())),
                "{name} named before scrolling"
            );
            swipe(&mut app, &ctx, egui::pos2(200.0, 700.0), 500.0);
            for _ in 0..30 {
                frame(&mut app, &ctx, Vec::new());
            }
            assert!(
                in_bar(&frame(&mut app, &ctx, Vec::new())),
                "no {name} in the bar"
            );
            tap(&mut app, &ctx, egui::pos2(20.0, 24.0));
            assert!(
                app.actions
                    .iter()
                    .any(|action| matches!(action, Action::Back)),
                "the back button took no tap: {:?}",
                app.actions
            );
            let _ = std::fs::remove_dir_all(root);
        }
    }

    /// An artist's releases are listed one to a row, as in Spotify's phone
    /// app, not as a two-column grid of cards.
    #[cfg(feature = "demo")]
    #[test]
    fn an_artist_lists_releases_one_to_a_row() {
        let (mut app, ctx, root) = demo_phone("phone-artist-releases");
        app.open(Page::Artist("art0".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        swipe(&mut app, &ctx, egui::pos2(200.0, 700.0), 500.0);
        for _ in 0..30 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let releases: Vec<egui::Pos2> = shown
            .iter()
            .filter(|(text, _)| text.ends_with("• Album") || text.ends_with("• Single"))
            .map(|(_, at)| *at)
            .collect();
        assert!(releases.len() >= 2, "too few releases: {shown:?}");
        let left = releases[0].x;
        assert!(
            releases.iter().all(|at| (at.x - left).abs() < 1.0),
            "releases side by side: {releases:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// The sign-in screen, the first a new phone shows, keeps every word on
    /// the screen, with the steps for registering and without.
    #[cfg(feature = "demo")]
    #[test]
    fn the_sign_in_screen_fits_the_phone() {
        for client_id in [None, Some("0123456789abcdef0123456789abcdef")] {
            let (mut app, ctx, root) = demo_phone("phone-sign-in");
            app.auth = crate::backend::AuthStatus::SignedOut;
            app.user = None;
            app.settings.web_client_id = client_id.map(str::to_owned);
            let mut words = Vec::new();
            for _ in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(412.0, 880.0),
                        )),
                        ..Default::default()
                    },
                    |ui| super::super::show(&mut app, ui),
                );
                output.textures_delta.clear();
                words = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        egui::Shape::Text(text) if !text.galley.text().trim().is_empty() => {
                            Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
                        }
                        _ => None,
                    })
                    .collect();
            }
            assert!(
                words.iter().any(|(text, _)| text == "Spotifast"),
                "no sign-in screen: {words:?}"
            );
            for (text, rect) in words {
                assert!(
                    rect.left() >= 0.0 && rect.right() <= 412.0,
                    "{text:?} runs off the screen at {rect:?} ({client_id:?})"
                );
            }
            let _ = std::fs::remove_dir_all(root);
        }
    }

    /// Every screen the demo can show, on a phone: no words start left of
    /// the screen or end past its right edge. A horizontal shelf may cut
    /// its last card at the edge, so its words are let off on the right.
    #[cfg(feature = "demo")]
    #[test]
    fn every_demo_screen_keeps_its_words_on_the_phone() {
        // A common phone, a narrow one, and the largest text Android's font
        // size setting is followed to.
        for (width, scale) in [(412.0, 1.0), (360.0, 1.0), (412.0, 1.3)] {
            crate::theme::set_text_scale(scale);
            words_stay_on(width);
        }
        crate::theme::set_text_scale(1.0);
    }

    #[cfg(feature = "demo")]
    fn words_stay_on(width: f32) {
        #[allow(non_snake_case)]
        let WIDTH = width;
        let pages = [
            "home",
            "search",
            "library",
            "playlist:pl1",
            "album:alb0",
            "artist:art0",
            "show:sh0",
            "liked",
            "settings",
            "queue",
        ];
        let surfaces = [
            "artist-upcoming",
            "spotify-access-missing",
            "spotify-access-authorizing",
            "soloist-audio",
            "soloist-welcome",
            "soloist-onboarding",
            "soloist-settled",
            "soloist-optional",
            "soloist-home",
            "soloist-slow",
            "prerelease-light-artwork",
            "presaved",
            "library-by-you",
            "library-by-you-empty",
            "queue",
            "friends",
            "playing-next",
            "player-bar-spectrum",
            "player-bar-waveform",
            "signed-out",
            "connecting",
            "sign-in-returning",
            "sign-in-malformed",
            "sign-in-shared-retired",
            "sign-in-unknown-client",
            "sign-in-not-allowed",
            "shared-grant",
            "own-app",
            "waiting-for-browser",
            "recents",
            "queue-empty",
            "queue-loading",
            "queue-error",
            "recents-empty",
            "recents-loading",
            "recents-error",
            "collection-loading",
            "devices",
            "home-loading",
            "audio-outputs",
            "sonos-idle",
            "sonos-active",
            "phone-playing",
            "cast-idle",
            "cast-connecting",
            "shuffle-selected",
            "shuffle-started",
            "local-rows",
            "local-files",
            "rtl",
            "update",
            "update-ready",
            "settings-updates",
            "personal-app",
            "slow-banner",
            "audio-key-banner",
            "many-devices",
            "shortcuts",
            "premium",
            "edit",
            "create",
            "duplicate",
            "undated-mix",
            "light",
            "dark",
            "settings-skins",
            "settings-player-skins",
            "system-light",
            "system-dark",
            "song-top-result",
            "finite-playlist",
            "focus",
        ];
        let mut cases: Vec<(Option<&str>, Option<&str>)> =
            pages.iter().map(|page| (Some(*page), None)).collect();
        cases.extend(surfaces.iter().map(|surface| (None, Some(*surface))));
        let mut off = Vec::new();
        for (page, surface) in cases {
            let (mut app, ctx, root) = demo_phone("phone-every-screen");
            crate::demo::apply_flags(&mut app, page, surface);
            let mut words = Vec::new();
            let mut shelves: Vec<Rect> = Vec::new();
            for _ in 0..4 {
                for action in std::mem::take(&mut app.actions) {
                    app.apply(action, &ctx);
                }
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(WIDTH, 880.0),
                        )),
                        ..Default::default()
                    },
                    |ui| super::super::show(&mut app, ui),
                );
                output.textures_delta.clear();
                shelves = ctx
                    .data(|data| {
                        data.get_temp::<Vec<Rect>>(Id::new(super::super::touch::SIDEWAYS_DRAWN))
                    })
                    .unwrap_or_default();
                words = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        egui::Shape::Text(text) if !text.galley.text().trim().is_empty() => {
                            let shown = text.visual_bounding_rect().intersect(clipped.clip_rect);
                            (shown.is_positive() && shown.min.y < 880.0).then(|| {
                                (
                                    text.galley.text().to_owned(),
                                    text.visual_bounding_rect(),
                                    clipped.clip_rect,
                                )
                            })
                        }
                        _ => None,
                    })
                    .collect();
            }
            for (text, rect, clip) in words {
                // A sideways shelf may cut its last card's words at the
                // screen's edge; any other words must stay on the screen.
                let shelf = clip.right() <= WIDTH + 0.5
                    && clip.left() >= -0.5
                    && rect.right() > clip.right()
                    && shelves.iter().any(|shelf| {
                        shelf.y_range().contains(rect.center().y)
                            && shelf.x_range().contains(rect.left())
                    });
                if rect.left() < -0.5 || (rect.right() > WIDTH + 0.5 && !shelf) {
                    off.push(format!("{page:?} {surface:?}: {text:?} at {rect:?}"));
                }
            }
            let _ = std::fs::remove_dir_all(root);
        }
        assert!(
            off.is_empty(),
            "words off a {width}-wide screen with text at {}:\n{}",
            crate::theme::text_scale(),
            off.join("\n")
        );
    }

    /// The Search box takes a tap anywhere in it, not only on the line of
    /// text in its middle: a thumb lands high or low.
    #[cfg(feature = "demo")]
    #[test]
    fn the_whole_search_box_takes_a_tap() {
        let (mut app, ctx, root) = demo_phone("phone-search-box");
        app.apply(Action::LeaveSearch, &ctx);
        app.open(Page::Search);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let boxes: Vec<Rect> = ctx.viewport(|viewport| {
            viewport
                .prev_pass
                .widgets
                .layers()
                .flat_map(|(_, rects)| rects.iter())
                .filter(|widget| {
                    widget.rect.width() > 300.0 && (widget.rect.height() - 48.0).abs() < 1.0
                })
                .map(|widget| widget.rect)
                .collect()
        });
        let search_box = *boxes.first().expect("no 48-point search box");
        tap(&mut app, &ctx, search_box.left_top() + vec2(120.0, 4.0));
        frame(&mut app, &ctx, Vec::new());
        assert!(
            ctx.memory(|memory| memory.focused().is_some()),
            "a tap at the top of the search box {search_box:?} did not focus it"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Everything a finger can tap on the phone's pages is at least 30
    /// points each way: a link one line of text tall is missed, or the row
    /// around it gets the tap.
    #[cfg(feature = "demo")]
    #[test]
    fn phone_tap_targets_are_finger_sized() {
        const SMALLEST: f32 = 30.0;
        let mut small = Vec::new();
        for page in [
            "home",
            "search",
            "library",
            "playlist:pl1",
            "album:alb0",
            "artist:art0",
            "show:sh0",
            "liked",
            "settings",
            "queue",
        ] {
            let (mut app, ctx, root) = demo_phone("phone-tap-targets");
            crate::demo::apply_flags(&mut app, Some(page), None);
            let mut output = None;
            for _ in 0..4 {
                for action in std::mem::take(&mut app.actions) {
                    app.apply(action, &ctx);
                }
                output = Some(frame(&mut app, &ctx, Vec::new()));
            }
            let words: Vec<(String, egui::Pos2)> = output
                .map(|output| text_positions(&output).into_iter().collect())
                .unwrap_or_default();
            let named = |rect: Rect| {
                words
                    .iter()
                    .filter(|(_, at)| rect.expand(2.0).contains(*at))
                    .map(|(text, _)| text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            ctx.viewport(|viewport| {
                for widget in viewport
                    .prev_pass
                    .widgets
                    .layers()
                    .flat_map(|(_, rects)| rects.iter())
                {
                    let whole = widget.rect;
                    // Cut by the screen or a scrolled list's edge, or a
                    // scroll bar's strip: not what a finger aims at.
                    let cut = widget.interact_rect != whole;
                    let bar = whole.width().min(whole.height()) <= 12.0
                        && whole.width().max(whole.height()) > 100.0;
                    if widget.sense.senses_click()
                        && widget.enabled
                        && !cut
                        && !bar
                        && (whole.width() < SMALLEST || whole.height() < SMALLEST)
                    {
                        small.push(format!("{page}: {whole:?} {:?}", named(whole)));
                    }
                }
            });
            let _ = std::fs::remove_dir_all(root);
        }
        assert!(
            small.is_empty(),
            "tap targets too small:\n{}",
            small.join("\n")
        );
    }

    /// No phone page is wider than the screen: one wide control hides the
    /// right edge of everything laid out after it.
    #[cfg(feature = "demo")]
    #[test]
    fn no_phone_page_is_wider_than_the_screen() {
        let (mut app, ctx, root) = demo_phone("phone-page-width");
        let mut wide = Vec::new();
        for page in [
            Page::Home,
            Page::Search,
            Page::LikedSongs,
            Page::TopSongs,
            Page::NewReleases,
            Page::Albums,
            Page::Artists,
            Page::Podcasts,
            Page::Episodes,
            Page::Playlist("pl1".into()),
            Page::Album("alb0".into()),
            Page::Artist("art0".into()),
            Page::Show("sh0".into()),
            Page::Queue,
            Page::Settings,
        ] {
            app.open(page.clone());
            for action in std::mem::take(&mut app.actions) {
                app.apply(action, &ctx);
            }
            for _ in 0..4 {
                frame(&mut app, &ctx, Vec::new());
            }
            let (key, over) = ctx
                .data(|data| {
                    data.get_temp::<(String, bool)>(egui::Id::new(super::super::PAGE_OVERFLOW_ID))
                })
                .unwrap_or_else(|| panic!("{page:?} recorded no width"));
            assert_eq!(key, page.encode());
            if over {
                wide.push(page);
            }
        }
        assert!(wide.is_empty(), "wider than the screen: {wide:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Every button on every phone page is big enough for a thumb and none
    /// half covers another, the faults a finger finds first and a mouse
    /// never does. A row may hold buttons; two buttons may not overlap in
    /// part, as a tap there would land on whichever egui drew last.
    #[cfg(feature = "demo")]
    #[test]
    fn every_phone_button_is_a_fair_target() {
        // At the drawn size and the largest text Android's setting is
        // followed to.
        for scale in [1.0, 1.3] {
            crate::theme::set_text_scale(scale);
            buttons_are_fair_targets(scale);
        }
        crate::theme::set_text_scale(1.0);
    }

    #[cfg(feature = "demo")]
    fn buttons_are_fair_targets(scale: f32) {
        let (mut app, ctx, root) = demo_phone("phone-targets");
        ctx.enable_accesskit();
        let mut faults = Vec::new();
        let pages = [
            Page::Home,
            Page::Search,
            Page::Library,
            Page::LikedSongs,
            Page::Playlist("pl1".into()),
            Page::Album("alb0".into()),
            Page::Artist("art0".into()),
            Page::Show("sh0".into()),
            Page::Queue,
            Page::Settings,
        ];
        let views = pages
            .iter()
            .map(|page| (page.clone(), false))
            .chain([(Page::Home, true)]);
        for (page, player) in views {
            app.open(page.clone());
            for action in std::mem::take(&mut app.actions) {
                app.apply(action, &ctx);
            }
            app.set_phone_player(player);
            lyrics_for_song(&mut app, Loadable::Loaded(None));
            for _ in 0..4 {
                frame(&mut app, &ctx, Vec::new());
            }
            let output = frame(&mut app, &ctx, Vec::new());
            let tree = output.platform_output.accesskit_update.expect("a tree");
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 880.0));
            let nodes: std::collections::HashMap<_, _> = tree.nodes.iter().cloned().collect();
            // A button's name, or the words inside it, as a screen reader
            // would read them.
            let spoken = |node: &egui::accesskit::Node| {
                let mut stack = vec![node];
                while let Some(node) = stack.pop() {
                    let words = [node.label(), node.value(), node.placeholder()]
                        .into_iter()
                        .flatten()
                        .find(|words| !words.trim().is_empty())
                        .unwrap_or_default();
                    if !words.trim().is_empty() {
                        return words.to_owned();
                    }
                    stack.extend(node.children().iter().filter_map(|id| nodes.get(id)));
                }
                String::new()
            };
            let buttons: Vec<(String, Rect)> = tree
                .nodes
                .iter()
                .filter(|(_, node)| node.supports_action(egui::accesskit::Action::Click))
                .filter_map(|(_, node)| {
                    let b = node.bounds()?;
                    let rect = Rect::from_min_max(
                        egui::pos2(b.x0 as f32, b.y0 as f32),
                        egui::pos2(b.x1 as f32, b.y1 as f32),
                    );
                    // Only what is on the screen, where a finger can reach.
                    screen.contains_rect(rect).then(|| (spoken(node), rect))
                })
                .collect();
            let name = if player {
                "player".to_owned()
            } else {
                format!("{page:?}")
            };
            // The mini player and the tabs, or the queue's foot, float over
            // the page; what lies under them is out of a finger's reach, not
            // in its way.
            let floating: &[&str] = if page == Page::Queue {
                &["Shuffle", "Repeat", "Timer"]
            } else {
                &["Now playing", "Home", "Search", "Your Library", "Create"]
            };
            let chrome: Vec<Rect> = buttons
                .iter()
                .filter(|(label, rect)| {
                    !player
                        && rect.top() > screen.bottom() - 200.0
                        && floating.contains(&label.as_str())
                })
                .map(|(_, rect)| *rect)
                .collect();
            let buttons: Vec<&(String, Rect)> = buttons
                .iter()
                .filter(|(_, rect)| {
                    // The scroll bar's strip is a drag handle, not a button.
                    let scroll_bar = (rect.width() < 12.0 && rect.height() > 200.0)
                        || (rect.height() < 12.0 && rect.width() > 200.0);
                    let under =
                        !chrome.contains(rect) && chrome.iter().any(|bar| bar.intersects(*rect));
                    !scroll_bar && !under
                })
                .collect();
            for (label, rect) in &buttons {
                // A small button may take taps in a band around it.
                let banded = buttons.iter().any(|(other, band)| {
                    other == label
                        && band.contains_rect(*rect)
                        && band.width() >= 32.0
                        && band.height() >= 32.0
                });
                if (rect.width() < 32.0 || rect.height() < 32.0) && !banded {
                    faults.push(format!("{name}: {label:?} is {:?}", rect.size()));
                }
                if label.trim().is_empty() {
                    faults.push(format!("{name}: a button at {rect:?} has no name"));
                }
            }
            for (i, (a, ra)) in buttons.iter().copied().enumerate() {
                for (b, rb) in buttons[i + 1..].iter().copied() {
                    let shared = ra.intersect(*rb);
                    let nested = ra.contains_rect(*rb) || rb.contains_rect(*ra);
                    if shared.width() > 2.0 && shared.height() > 2.0 && !nested {
                        faults.push(format!("{name}: {a:?} {ra:?} overlaps {b:?} {rb:?}"));
                    }
                }
            }
            // No words drawn over other words, above the floating bars.
            let floor = chrome
                .iter()
                .map(|bar| bar.top())
                .fold(screen.bottom(), f32::min);
            let mut words = Vec::new();
            for clipped in &output.shapes {
                let mut stack = vec![&clipped.shape];
                while let Some(shape) = stack.pop() {
                    match shape {
                        egui::Shape::Text(text) => {
                            let rect = text
                                .galley
                                .rect
                                .translate(text.pos.to_vec2())
                                .intersect(clipped.clip_rect)
                                .intersect(screen);
                            let shown = text.galley.text().trim().to_owned();
                            if rect.is_positive() && rect.bottom() <= floor && !shown.is_empty() {
                                words.push((shown, rect));
                            }
                        }
                        egui::Shape::Vec(shapes) => stack.extend(shapes.iter()),
                        _ => {}
                    }
                }
            }
            assert!(words.len() > 3, "{name}: no words read");
            for (i, (a, ra)) in words.iter().enumerate() {
                for (b, rb) in &words[i + 1..] {
                    let shared = ra.intersect(*rb);
                    // A shadow is the same words drawn twice.
                    if a != b && shared.width() > 3.0 && shared.height() > 3.0 {
                        faults.push(format!("{name}: {a:?} {ra:?} is drawn over {b:?} {rb:?}"));
                    }
                }
            }
        }
        app.set_phone_player(false);
        assert!(
            faults.is_empty(),
            "with text at {scale}:\n{}",
            faults.join("\n")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A dialog on the phone stays inside the screen: the 420-wide one
    /// Create opened ran off both edges, cutting its title and buttons.
    #[cfg(feature = "demo")]
    #[test]
    fn dialogs_fit_inside_the_phone_screen() {
        let (mut app, ctx, root) = demo_phone("phone-dialogs");
        for dialog in [
            crate::model::Dialog::CreatePlaylist {
                name: String::new(),
                public: false,
                add_uris: Vec::new(),
            },
            crate::model::Dialog::ConfirmDeletePlaylist {
                id: "pl1".into(),
                name: "Late night focus".into(),
                owned: true,
            },
            crate::model::Dialog::EditPlaylist {
                cover: Default::default(),
                id: "pl1".into(),
                name: "Late night focus".into(),
                description: "Slow songs for working after dark".into(),
                public: Some(true),
            },
            crate::model::Dialog::ConfirmPlaylistDuplicates {
                playlist_id: "pl1".into(),
                playlist_name: "Late night focus".into(),
                items: Vec::new(),
                position: None,
                duplicate_uris: vec!["spotify:track:t1".into()],
            },
            crate::model::Dialog::PremiumNeeded,
            crate::model::Dialog::PersonalAppIntro,
            crate::model::Dialog::CoverArt {
                url: String::new(),
                shown: None,
                title: "Late night focus".into(),
            },
        ] {
            app.dialog = Some(dialog.clone());
            for _ in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            egui::Pos2::ZERO,
                            vec2(412.0, 880.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        show(&mut app, ui);
                        super::super::dialogs::show(&mut app, ui.ctx());
                    },
                );
                output.textures_delta.clear();
            }
            let rects: Vec<Rect> = ctx.memory(|memory| {
                memory
                    .areas()
                    .visible_layer_ids()
                    .into_iter()
                    .filter(|layer| layer.order == egui::Order::Foreground)
                    .filter_map(|layer| memory.area_rect(layer.id))
                    .collect()
            });
            assert!(!rects.is_empty(), "{dialog:?} drew nothing");
            for rect in rects {
                assert!(
                    rect.left() >= 0.0
                        && rect.right() <= 412.0
                        && rect.top() >= 0.0
                        && rect.bottom() <= 880.0,
                    "{dialog:?} runs off the screen: {rect:?}"
                );
            }
            app.dialog = None;
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(feature = "demo")]
    /// The open popup's area is as wide as the 412-point test screen.
    fn assert_sheet_spans(ctx: &egui::Context, which: &str) {
        let widths: Vec<f32> = ctx.memory(|memory| {
            memory
                .areas()
                .visible_layer_ids()
                .into_iter()
                .filter(|layer| layer.order == egui::Order::Foreground)
                .filter_map(|layer| memory.area_rect(layer.id))
                .map(|rect| rect.width())
                .collect()
        });
        assert!(
            widths.iter().any(|width| *width > 400.0),
            "the {which} menu is not a full-width sheet: widths {widths:?}"
        );
        assert!(
            widths.iter().all(|width| *width > 400.0),
            "a narrow popup beside the {which} sheet: widths {widths:?}"
        );
    }

    /// The full-screen player scrolls under a finger down to its lyrics
    /// and credits, from the cover and from below it.
    #[cfg(feature = "demo")]
    #[test]
    fn the_player_scrolls_under_a_finger() {
        let (mut app, ctx, root) = demo_phone("phone-player-swipe");
        app.set_phone_player(true);
        // The words make the player longer than the screen.
        lyrics_for_song(
            &mut app,
            Loadable::Loaded(Some(crate::demo::sample_lyrics())),
        );
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        for (x, y) in [(206.0, 300.0), (206.0, 700.0), (40.0, 500.0)] {
            let before = text_positions(&frame(&mut app, &ctx, Vec::new()));
            swipe(&mut app, &ctx, egui::pos2(x, y), 200.0);
            let after = text_positions(&frame(&mut app, &ctx, Vec::new()));
            let moved = before
                .iter()
                .filter(|(words, at)| {
                    after
                        .get(*words)
                        .is_some_and(|now| (now.y - at.y).abs() > 20.0)
                })
                .count();
            assert!(moved > 0, "a swipe from ({x}, {y}) did not move the player");
            assert!(app.phone_player_open, "a swipe up closed the player");
            swipe(&mut app, &ctx, egui::pos2(x, 300.0), -200.0);
            app.actions.clear();
        }
        let _ = std::fs::remove_dir_all(root);
    }

    /// Beside the queue under the player, as in Spotify's app, a share
    /// button hands the song's link on.
    #[cfg(feature = "demo")]
    #[test]
    fn the_player_shares_the_song() {
        let (mut app, ctx, root) = demo_phone("phone-player-share");
        ctx.enable_accesskit();
        app.set_phone_player(true);
        lyrics_for_song(&mut app, Loadable::Loaded(None));
        let now = app.now_playing().expect("the demo plays a song");
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let output = frame(&mut app, &ctx, Vec::new());
        let tree = output.platform_output.accesskit_update.expect("a tree");
        let centre = |label: &str| {
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap_or_else(|| panic!("no {label} button"));
            let b = node.bounds().expect("a place");
            egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
        };
        let (share, queue) = (centre("Share"), centre("Queue"));
        assert!((share.y - queue.y).abs() < 1.0, "{share:?} {queue:?}");
        assert!(share.x < queue.x, "{share:?} {queue:?}");
        app.actions.clear();
        tap(&mut app, &ctx, share);
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::ShareLink(uri) if *uri == now.uri)),
            "{:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// The player's menu offers the sleep timer, as Spotify's does, and
    /// opens the same sheet the queue's Timer button does.
    #[cfg(feature = "demo")]
    #[test]
    fn the_player_menu_opens_the_sleep_timer() {
        let (mut app, ctx, root) = demo_phone("phone-player-sleep");
        ctx.enable_accesskit();
        // Tall enough for the whole menu, which otherwise scrolls.
        SCREEN.with(|screen| screen.set(vec2(412.0, 1600.0)));
        app.set_phone_player(true);
        lyrics_for_song(&mut app, Loadable::Loaded(None));
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let output = frame(&mut app, &ctx, Vec::new());
        let tree = output.platform_output.accesskit_update.expect("a tree");
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("More options"))
            .expect("no More options in the player");
        let b = node.bounds().expect("a place");
        let more = egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32);
        tap(&mut app, &ctx, more);
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let entry = *shown
            .get("Sleep timer")
            .unwrap_or_else(|| panic!("no Sleep timer in the player's menu: {shown:?}"));
        tap(&mut app, &ctx, entry + vec2(4.0, 6.0));
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(
            shown.contains_key("End of song"),
            "the timer's sheet did not open: {shown:?}"
        );
        assert!(
            !shown.contains_key("Share"),
            "the player's menu stayed open under the timer's sheet: {shown:?}"
        );
        assert!(app.phone_player_open, "the player closed");
        SCREEN.with(|screen| screen.set(vec2(412.0, 880.0)));
        let _ = std::fs::remove_dir_all(root);
    }

    /// A tap on a Library row's cover opens it, as the rest of the row
    /// does in Spotify's app; the desktop's hover-to-play cover has no
    /// hover to show it on a phone.
    #[cfg(feature = "demo")]
    #[test]
    fn a_library_cover_opens_its_row() {
        let (mut app, ctx, root) = demo_phone("phone-library-cover");
        app.open(Page::Library);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..4 {
            frame(&mut app, &ctx, Vec::new());
        }
        app.actions.clear();
        tap(&mut app, &ctx, egui::pos2(44.0, 194.0));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::Open(_))),
            "{:?}",
            app.actions
        );
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::PlayContext { .. } | Action::TogglePlay)),
            "{:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A sideways swipe on the player's cover changes the song, as in
    /// Spotify; a short one or an up-and-down one does not.
    #[cfg(feature = "demo")]
    #[test]
    fn a_swipe_on_the_players_cover_changes_the_song() {
        let (mut app, ctx, root) = demo_phone("phone-cover-swipe");
        app.set_phone_player(true);
        lyrics_for_song(&mut app, Loadable::Loaded(None));
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let from = egui::pos2(206.0, 250.0);
        type Wanted = fn(&Action) -> bool;
        let cases: [(egui::Vec2, Wanted, &str); 4] = [
            (vec2(-160.0, 8.0), |a| matches!(a, Action::Next), "left"),
            (
                vec2(160.0, -8.0),
                |a| matches!(a, Action::Previous),
                "right",
            ),
            (vec2(24.0, 0.0), |_| false, "a wobble"),
            (vec2(0.0, -200.0), |_| false, "up"),
        ];
        for (by, wanted, name) in cases {
            app.set_phone_player(true);
            app.actions.clear();
            drag(&mut app, &ctx, from, by);
            frame(&mut app, &ctx, Vec::new());
            let skips = app
                .actions
                .iter()
                .filter(|a| matches!(a, Action::Next | Action::Previous))
                .count();
            if matches!(name, "a wobble" | "up") {
                assert_eq!(skips, 0, "{name} changed the song: {:?}", app.actions);
            } else {
                assert!(
                    app.actions.iter().any(wanted),
                    "a swipe {name} did nothing: {:?}",
                    app.actions
                );
                assert_eq!(skips, 1, "one swipe, {skips} skips: {:?}", app.actions);
            }
            // Back to the top for the next swipe.
            ctx.data_mut(|data| data.insert_temp(Id::new("phone-player-to-top"), true));
            for _ in 0..3 {
                frame(&mut app, &ctx, Vec::new());
            }
        }
        // Taken back to the start before lifting, fast: the song stays.
        app.set_phone_player(true);
        app.actions.clear();
        drag_lifting(&mut app, &ctx, from, vec2(-160.0, 8.0), vec2(0.0, 0.0));
        frame(&mut app, &ctx, Vec::new());
        assert!(
            !app.actions
                .iter()
                .any(|a| matches!(a, Action::Next | Action::Previous)),
            "a cover let go where it began changed the song: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A song's menu sheet grows to show its items, up to near the top of
    /// the screen, as Spotify's does, rather than stopping halfway and
    /// scrolling inside.
    #[cfg(feature = "demo")]
    #[test]
    fn a_song_menu_sheet_grows_to_fit() {
        let (mut app, ctx, root) = demo_phone("phone-sheet-grows");
        app.open(Page::Playlist("pl1".into()));
        for _ in 0..4 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let song = *shown.get("Rosewood").expect("a song");
        tap(&mut app, &ctx, egui::pos2(366.0, song.y + 10.0));
        let mut sheet = Rect::NOTHING;
        for _ in 0..6 {
            frame(&mut app, &ctx, Vec::new());
            sheet = ctx.memory(|memory| {
                memory
                    .areas()
                    .visible_layer_ids()
                    .into_iter()
                    .filter(|layer| layer.order == egui::Order::Foreground)
                    .filter_map(|layer| memory.area_rect(layer.id))
                    .max_by(|a, b| a.height().total_cmp(&b.height()))
                    .unwrap_or(Rect::NOTHING)
            });
        }
        assert!(sheet.is_positive(), "no sheet opened");
        assert!(
            sheet.bottom() <= 881.0,
            "the sheet runs off the screen: {sheet:?}"
        );
        assert!(
            sheet.top() < 300.0,
            "the sheet stopped at {sheet:?}, with room above for its items"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A song's menu leaves out what cannot be done (Play next while
    /// another speaker plays) instead of a grey row that does nothing.
    #[cfg(feature = "demo")]
    #[test]
    fn a_song_menu_leaves_out_what_cannot_be_done() {
        let (mut app, ctx, root) = demo_phone("phone-menu-no-grey");
        assert!(!app.queue_locally_reorderable(), "the demo plays elsewhere");
        app.open(Page::Playlist("pl1".into()));
        for _ in 0..4 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let song = *shown.get("Rosewood").expect("a song");
        tap(&mut app, &ctx, egui::pos2(366.0, song.y + 10.0));
        for _ in 0..6 {
            frame(&mut app, &ctx, Vec::new());
        }
        let menu = text_positions(&frame(&mut app, &ctx, Vec::new()));
        assert!(menu.contains_key("Add to queue"), "{menu:?}");
        assert!(!menu.contains_key("Play next"), "{menu:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    /// The queue is the player's screen: no tabs or mini player, and
    /// shuffle and repeat at its foot.
    #[cfg(feature = "demo")]
    #[test]
    fn the_queue_has_shuffle_and_repeat_at_its_foot() {
        let (mut app, ctx, root) = demo_phone("phone-queue-foot");
        ctx.enable_accesskit();
        app.open(Page::Queue);
        let mut output = frame(&mut app, &ctx, Vec::new());
        for _ in 0..3 {
            output = frame(&mut app, &ctx, Vec::new());
        }
        let update = output.platform_output.accesskit_update.expect("accesskit");
        let names: Vec<String> = update
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().map(str::to_string))
            .collect();
        for gone in ["Home", "Your Library", "Create"] {
            assert!(
                !names.iter().any(|name| name == gone),
                "{gone} shows on the queue: {names:?}"
            );
        }
        for wanted in ["Shuffle", "Repeat", "Timer"] {
            assert!(
                names.iter().any(|name| name == wanted),
                "no {wanted} on the queue: {names:?}"
            );
        }
        // A tap on Shuffle toggles it.
        app.actions.clear();
        let at = egui::pos2(412.0 / 6.0, 880.0 - QUEUE_FOOT / 2.0);
        tap(&mut app, &ctx, at);
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::ToggleShuffle)),
            "Shuffle did nothing: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A page opened again from elsewhere starts at its top, as Spotify's
    /// do, while Back returns to where it was left.
    #[cfg(feature = "demo")]
    #[test]
    fn a_page_opened_again_starts_at_its_top() {
        let (mut app, ctx, root) = demo_phone("phone-fresh-top");
        let settle = |app: &mut App| {
            for _ in 0..40 {
                frame(app, &ctx, Vec::new());
            }
        };
        let offset = |app: &App| app.page_scroll.as_ref().map(|at| at.1).unwrap_or(0.0);
        app.open(Page::Playlist("pl1".into()));
        settle(&mut app);
        drag(&mut app, &ctx, egui::pos2(180.0, 520.0), vec2(0.0, -360.0));
        settle(&mut app);
        let left_at = offset(&app);
        assert!(left_at > 100.0, "the drag did not scroll: {left_at}");
        app.open(Page::Album("alb0".into()));
        settle(&mut app);
        app.apply(Action::Back, &ctx);
        settle(&mut app);
        // A fling may still be coasting, so only "not at the top" is sure.
        assert!(
            offset(&app) > 100.0,
            "Back lost the place: {} vs {left_at}",
            offset(&app)
        );
        app.open(Page::Home);
        settle(&mut app);
        app.open(Page::Playlist("pl1".into()));
        settle(&mut app);
        assert_eq!(offset(&app), 0.0, "the page opened where it was left");
        let _ = std::fs::remove_dir_all(root);
    }

    /// A swipe to the right on a song queues it, as in Spotify's app; a
    /// swipe left, a short one or a scroll does not.
    #[cfg(feature = "demo")]
    #[test]
    fn a_swipe_right_on_a_song_queues_it() {
        let (mut app, ctx, root) = demo_phone("phone-row-swipe");
        ctx.enable_accesskit();
        app.open(Page::Playlist("pl1".into()));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..4 {
            frame(&mut app, &ctx, Vec::new());
        }
        let output = frame(&mut app, &ctx, Vec::new());
        let tree = output.platform_output.accesskit_update.expect("a tree");
        let (song, row) = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| {
                let label = node.label()?;
                let b = node.bounds()?;
                (label.starts_with("Play ") && b.x1 - b.x0 > 300.0 && b.y0 > 300.0 && b.y1 < 700.0)
                    .then(|| {
                        (
                            label.to_owned(),
                            egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32),
                        )
                    })
            })
            .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
            .expect("a song row");
        let from = egui::pos2(60.0, row.y);
        type Wanted = fn(&Action) -> bool;
        let cases: [(egui::Vec2, Wanted, &str); 4] = [
            (
                vec2(180.0, 4.0),
                |a| matches!(a, Action::AddToQueue { .. }),
                "right",
            ),
            (vec2(-180.0, 0.0), |_| false, "left"),
            (vec2(40.0, 0.0), |_| false, "a short one"),
            (vec2(0.0, -160.0), |_| false, "a scroll"),
        ];
        for (by, wanted, name) in cases {
            app.actions.clear();
            drag(&mut app, &ctx, from, by);
            frame(&mut app, &ctx, Vec::new());
            let queued = app
                .actions
                .iter()
                .filter(|a| matches!(a, Action::AddToQueue { .. }))
                .count();
            if name == "right" {
                assert!(app.actions.iter().any(wanted), "{song}: {:?}", app.actions);
                assert_eq!(queued, 1, "{:?}", app.actions);
            } else {
                assert_eq!(queued, 0, "{name} queued {song}: {:?}", app.actions);
            }
            for _ in 0..30 {
                frame(&mut app, &ctx, Vec::new());
            }
        }
        // Past the mark, then back under it as the finger lifts: the lift
        // decides, so nothing is queued.
        app.actions.clear();
        drag_lifting(&mut app, &ctx, from, vec2(140.0, 0.0), vec2(60.0, 0.0));
        frame(&mut app, &ctx, Vec::new());
        assert!(
            !app.actions
                .iter()
                .any(|a| matches!(a, Action::AddToQueue { .. })),
            "a swipe taken back was queued: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// While the keyboard is up the tabs and the mini player step aside,
    /// as in Spotify's app, and come back when it goes.
    #[cfg(feature = "demo")]
    #[test]
    fn the_bars_step_aside_for_the_keyboard() {
        let (mut app, ctx, root) = demo_phone("phone-typing-bars");
        app.open(Page::Search);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let bars = |app: &mut App| {
            let shown = text_positions(&frame(app, &ctx, Vec::new()));
            shown.contains_key("Your Library") && shown.contains_key("Playing on Kitchen speaker")
        };
        assert!(bars(&mut app), "no bars before typing");
        ctx.memory_mut(|memory| memory.request_focus(Id::new("global-search")));
        frame(&mut app, &ctx, Vec::new());
        assert!(!bars(&mut app), "the bars stayed over the keyboard");
        ctx.memory_mut(|memory| memory.surrender_focus(Id::new("global-search")));
        frame(&mut app, &ctx, Vec::new());
        assert!(bars(&mut app), "the bars did not come back");
        // A hardware keyboard: the field has focus, Android shows none.
        let shown = Id::new(super::super::KEYBOARD_SHOWN_ID);
        ctx.data_mut(|data| data.insert_temp(shown, false));
        ctx.memory_mut(|memory| memory.request_focus(Id::new("global-search")));
        frame(&mut app, &ctx, Vec::new());
        assert!(bars(&mut app), "the bars hid with no keyboard on screen");
        let _ = std::fs::remove_dir_all(root);
    }

    /// The queue opened from the player goes back to the player, as
    /// Spotify's does; opened another way, back is the page before.
    #[cfg(feature = "demo")]
    #[test]
    fn back_from_the_players_queue_returns_to_the_player() {
        let (mut app, ctx, root) = demo_phone("phone-player-queue");
        app.set_phone_player(true);
        app.apply(Action::OpenPlayerQueue, &ctx);
        assert_eq!(app.page(), &Page::Queue);
        assert!(!app.phone_player_open);
        frame(&mut app, &ctx, Vec::new());
        app.actions.clear();
        assert!(app.back_pressed(&ctx));
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        assert!(app.phone_player_open, "back did not return to the player");
        assert_ne!(app.page(), &Page::Queue);
        // Opened from a page, the queue goes back to that page.
        app.set_phone_player(false);
        app.open(Page::Queue);
        app.apply(Action::Back, &ctx);
        assert!(!app.phone_player_open);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Under the player, as in Spotify's app, a card about the song's
    /// artist, which opens the artist's page.
    #[cfg(feature = "demo")]
    #[test]
    fn the_player_has_a_card_about_the_artist() {
        let (mut app, ctx, root) = demo_phone("phone-player-artist");
        app.set_phone_player(true);
        lyrics_for_song(&mut app, Loadable::Loaded(None));
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let shown = text_positions(&frame(&mut app, &ctx, Vec::new()));
        let heading = *shown
            .get("About the artist")
            .unwrap_or_else(|| panic!("no artist card: {shown:?}"));
        assert!(
            heading.y < 880.0,
            "the card is off the screen at {heading:?}"
        );
        tap(&mut app, &ctx, heading + vec2(40.0, 40.0));
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::Open(Page::Artist(_)))),
            "a tap on the card did not open the artist: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// Scrolled down, the player ends with what plays next, as Spotify's
    /// does, and keeps the song in a bar at the top; a tap on the bar goes
    /// back up, and a tap on a song up next plays it from the queue.
    #[cfg(feature = "demo")]
    #[test]
    fn the_player_ends_with_up_next_under_a_sticky_bar() {
        let (mut app, ctx, root) = demo_phone("phone-player-up-next");
        app.set_phone_player(true);
        lyrics_for_song(&mut app, Loadable::Loaded(None));
        let now = app.now_playing().expect("the demo plays a song");
        let next = app
            .queue
            .get()
            .and_then(|queue| queue.queue.first())
            .map(|item| item.name().to_owned())
            .expect("the demo has a queue");
        for _ in 0..3 {
            frame(&mut app, &ctx, Vec::new());
        }
        let sticky = |output: &egui::FullOutput| {
            output.shapes.iter().any(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => text.galley.text() == now.title && text.pos.y < 40.0,
                _ => false,
            })
        };
        assert!(
            !sticky(&frame(&mut app, &ctx, Vec::new())),
            "a bar before scrolling"
        );
        for _ in 0..4 {
            swipe(&mut app, &ctx, egui::pos2(200.0, 800.0), 600.0);
            for _ in 0..20 {
                frame(&mut app, &ctx, Vec::new());
            }
        }
        let output = frame(&mut app, &ctx, Vec::new());
        assert!(sticky(&output), "no song in a bar at the top");
        let shown = text_positions(&output);
        assert!(shown.contains_key("Up next"), "no Up next card: {shown:?}");
        assert!(shown.contains_key("Open queue"), "{shown:?}");
        // The cards rose to the bar: the controls went away under it
        // instead of stopping half under it.
        assert!(
            shown["Up next"].y < 450.0,
            "the page stopped before the controls left: {shown:?}"
        );
        let row = shown[&next];
        tap(&mut app, &ctx, row + vec2(4.0, 6.0));
        assert!(
            app.actions.iter().any(|action| matches!(
                action,
                Action::PlayFromRow {
                    context: crate::model::RowContext::Queue,
                    index: 0,
                    ..
                }
            )),
            "the next song did not play from the queue: {:?}",
            app.actions
        );
        app.actions.clear();
        tap(&mut app, &ctx, egui::pos2(120.0, 30.0));
        for _ in 0..30 {
            frame(&mut app, &ctx, Vec::new());
        }
        assert!(
            !sticky(&frame(&mut app, &ctx, Vec::new())),
            "a tap on the bar did not go back up"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// A new playlist is named on a screen of its own, as in Spotify's
    /// phone app: the question, "My playlist #N" filled in and chosen, so
    /// Create makes it as is and a word typed replaces it.
    #[cfg(feature = "demo")]
    #[test]
    fn a_new_playlist_is_named_on_its_own_screen() {
        let (mut app, ctx, root) = demo_phone("phone-create-playlist");
        app.apply(
            Action::ShowDialog(crate::model::Dialog::CreatePlaylist {
                name: String::new(),
                public: false,
                add_uris: Vec::new(),
            }),
            &ctx,
        );
        let run = |app: &mut App, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 880.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    show(app, ui);
                    super::super::dialogs::show(app, ui.ctx());
                },
            );
            output.textures_delta.clear();
            // As the app does after drawing: the draft's edits come back as
            // actions. The rest stay for the checks below.
            for action in std::mem::take(&mut app.actions) {
                if matches!(action, Action::PlaylistDraft { .. }) {
                    app.apply(action, &ctx);
                } else {
                    app.actions.push(action);
                }
            }
            output
        };
        for _ in 0..3 {
            run(&mut app, Vec::new());
        }
        let output = run(&mut app, Vec::new());
        let shown = text_positions(&output);
        assert!(shown.contains_key("Give your playlist a name"), "{shown:?}");
        // The button, not the tab of the same name under the screen.
        let create = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text() == "Create" && text.pos.y < 700.0 => {
                    Some(text.pos)
                }
                _ => None,
            })
            .expect("no Create button");
        let press = |at: egui::Pos2, pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let tap_at = |app: &mut App, at: egui::Pos2| {
            run(app, vec![egui::Event::PointerMoved(at), press(at, true)]);
            run(app, vec![press(at, false)]);
        };
        let Some(crate::model::Dialog::CreatePlaylist { name, .. }) = &app.dialog else {
            panic!("the dialog closed");
        };
        assert!(
            name.starts_with("My playlist #"),
            "no name filled in: {name:?}"
        );
        let suggested = name.clone();
        // Drawing leaves the app's dialog alone; the typed name reaches it
        // as an action.
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 880.0))),
                events: vec![egui::Event::Text("Road songs".into())],
                ..Default::default()
            },
            |ui| {
                show(&mut app, ui);
                super::super::dialogs::show(&mut app, ui.ctx());
            },
        );
        output.textures_delta.clear();
        assert!(
            matches!(&app.dialog, Some(crate::model::Dialog::CreatePlaylist { name, .. }) if *name == suggested),
            "the view wrote into the dialog"
        );
        let draft = app
            .actions
            .iter()
            .position(|action| matches!(action, Action::PlaylistDraft { name, .. } if name == "Road songs"))
            .expect("no draft sent");
        let action = app.actions.remove(draft);
        app.apply(action, &ctx);
        assert!(
            matches!(&app.dialog, Some(crate::model::Dialog::CreatePlaylist { name, .. }) if name == "Road songs"),
            "the draft did not reach the dialog"
        );
        // Back puts the keyboard away (the field lets go); the field must
        // not take it straight back, or the keyboard never goes.
        assert!(ctx.text_edit_focused(), "the name field is not focused");
        ctx.memory_mut(|memory| memory.stop_text_input());
        for _ in 0..3 {
            run(&mut app, Vec::new());
        }
        assert!(
            !ctx.text_edit_focused(),
            "the name field took the keyboard back"
        );
        tap_at(&mut app, create + vec2(4.0, 6.0));
        assert!(
            app.actions.iter().any(
                |action| matches!(action, Action::CreatePlaylist { name, .. } if name == "Road songs")
            ),
            "no playlist made: {:?}",
            app.actions
        );
        let _ = std::fs::remove_dir_all(root);
    }

    /// With the keyboard up the screen is short; Create must still be in
    /// reach, by a swipe if not at once, and work when tapped.
    #[cfg(feature = "demo")]
    #[test]
    fn a_new_playlist_can_be_made_on_a_short_screen() {
        let (mut app, ctx, root) = demo_phone("phone-create-short");
        app.apply(
            Action::ShowDialog(crate::model::Dialog::CreatePlaylist {
                name: String::new(),
                public: false,
                add_uris: Vec::new(),
            }),
            &ctx,
        );
        let height = 300.0;
        let run = |app: &mut App, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, height))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    show(app, ui);
                    super::super::dialogs::show(app, ui.ctx());
                },
            );
            output.textures_delta.clear();
            output
        };
        let touch = |phase, pos| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(0),
            phase,
            pos,
            force: None,
        };
        let press = |at: egui::Pos2, pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        for _ in 0..3 {
            run(&mut app, Vec::new());
        }
        let mut made = false;
        for _ in 0..4 {
            let output = run(&mut app, Vec::new());
            let buttons: Vec<egui::Pos2> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text)
                        if text.galley.text() == "Create"
                            && clipped.clip_rect.contains(text.pos + vec2(4.0, 6.0))
                            && text.pos.y + 6.0 < height =>
                    {
                        Some(text.pos + vec2(4.0, 6.0))
                    }
                    _ => None,
                })
                .collect();
            for at in buttons {
                run(
                    &mut app,
                    vec![
                        touch(egui::TouchPhase::Start, at),
                        egui::Event::PointerMoved(at),
                        press(at, true),
                    ],
                );
                run(
                    &mut app,
                    vec![
                        touch(egui::TouchPhase::End, at),
                        press(at, false),
                        egui::Event::PointerGone,
                    ],
                );
            }
            if app
                .actions
                .iter()
                .any(|action| matches!(action, Action::CreatePlaylist { .. }))
            {
                made = true;
                break;
            }
            // Swipe the form up by most of a screen.
            let from = egui::pos2(206.0, height - 40.0);
            run(
                &mut app,
                vec![
                    touch(egui::TouchPhase::Start, from),
                    egui::Event::PointerMoved(from),
                    press(from, true),
                ],
            );
            let mut at = from;
            for step in 1..=8 {
                at = from - vec2(0.0, 200.0 * step as f32 / 8.0);
                run(
                    &mut app,
                    vec![
                        touch(egui::TouchPhase::Move, at),
                        egui::Event::PointerMoved(at),
                    ],
                );
            }
            run(
                &mut app,
                vec![
                    touch(egui::TouchPhase::End, at),
                    press(at, false),
                    egui::Event::PointerGone,
                ],
            );
            for _ in 0..30 {
                run(&mut app, Vec::new());
            }
        }
        assert!(made, "Create was out of reach on a {height} point screen");
        let _ = std::fs::remove_dir_all(root);
    }

    /// The bug that shipped: a finger swiping up the phone's pages moved
    /// nothing, because rows took the drag for drag and drop. Every page
    /// with more than a screenful must move under a swipe, from wherever
    /// the finger lands, and a swipe must not count as a tap on a row.
    #[cfg(feature = "demo")]
    #[test]
    fn every_long_phone_page_scrolls_under_a_finger() {
        // Home first: the page the app opens on, where the first swipe
        // after launch must already work.
        let pages = [
            Page::Home,
            Page::Library,
            Page::Search,
            Page::LikedSongs,
            Page::TopSongs,
            Page::Playlist("pl1".into()),
            Page::Album("alb0".into()),
            Page::Artist("art0".into()),
            Page::Show("sh0".into()),
            Page::Settings,
            Page::Queue,
        ];
        let (mut app, ctx, root) = demo_phone("phone-swipe");
        let mut stuck = Vec::new();
        for page in pages {
            // Each page from its top, with a fresh touch history.
            app.open(page.clone());
            for action in std::mem::take(&mut app.actions) {
                app.apply(action, &ctx);
            }
            for _ in 0..3 {
                frame(&mut app, &ctx, Vec::new());
            }
            // Down the middle of the page and down its left edge, where
            // rows and cards start.
            for x in [206.0, 40.0] {
                let before = text_positions(&frame(&mut app, &ctx, Vec::new()));
                swipe(&mut app, &ctx, egui::pos2(x, 600.0), 240.0);
                let after = text_positions(&frame(&mut app, &ctx, Vec::new()));
                let moved = before
                    .iter()
                    .filter(|(words, at)| {
                        after
                            .get(*words)
                            .is_some_and(|now| (now.y - at.y).abs() > 20.0)
                    })
                    .count();
                let tapped: Vec<_> = app
                    .actions
                    .iter()
                    .filter(|action| {
                        matches!(
                            action,
                            Action::Open(_)
                                | Action::PlayContext { .. }
                                | Action::PlayFromRow { .. }
                                | Action::PlayUris { .. }
                                | Action::PlayEpisode { .. }
                        )
                    })
                    .map(|action| format!("{action:?}"))
                    .collect();
                if moved == 0 || !tapped.is_empty() {
                    stuck.push(format!(
                        "{page:?} at x {x}: {moved} lines moved, taps {tapped:?}"
                    ));
                }
                app.actions.clear();
                // Back up for the next swipe.
                swipe(&mut app, &ctx, egui::pos2(x, 300.0), -240.0);
                app.actions.clear();
            }
        }
        let _ = std::fs::remove_dir_all(root);
        assert!(
            stuck.is_empty(),
            "pages a finger could not scroll:\n{}",
            stuck.join("\n")
        );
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

    #[cfg(feature = "demo")]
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

    #[cfg(feature = "demo")]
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
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::ShowDialog(_))),
            "an unsaved song's button only saves it: {:?}",
            app.actions
        );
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
        assert!(
            app.actions.iter().any(|action| matches!(
                action,
                Action::ShowDialog(crate::model::Dialog::AddToPlaylist { item })
                    if item.uri() == uri
            )),
            "a saved song's button opens the Add to playlist screen: {:?}",
            app.actions
        );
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
        force_for_test(true);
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
        // The app's style, as its update applies before the first frame:
        // without it labels are selectable and catch taps.
        crate::theme::apply(&ctx, &app.palette);
        // As Android's input hook does on the first frame.
        let mut input = egui::RawInput::default();
        super::super::touch::prime(&mut input, &mut false);
        ctx.run_ui(input, |ui| show(&mut app, ui))
            .textures_delta
            .clear();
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
        // A song without words has no lyrics card, as in Spotify.
        lyrics_for_song(&mut app, Loadable::Loaded(None));
        let player = drawn(&mut app, &ctx);
        assert!(player.contains(&title));
        assert!(!player.iter().any(|text| text == "Lyrics"), "{player:?}");
        lyrics_for_song(
            &mut app,
            Loadable::Loaded(Some(crate::demo::sample_lyrics())),
        );
        let player = drawn(&mut app, &ctx);
        assert!(player.iter().any(|text| text == "Lyrics"), "{player:?}");
        assert!(
            !player.iter().any(|text| text == "Your Library"),
            "Now Playing covers the tabs: {player:?}"
        );
        assert!(app.back_pressed(&ctx));
        assert!(!app.phone_player_open);
        let _ = std::fs::remove_dir_all(root);
    }

    /// Opening Now Playing tells the lyrics service nothing; the card asks
    /// for the words only once it is scrolled into view.
    #[cfg(feature = "demo")]
    #[test]
    fn lyrics_are_asked_for_only_when_their_card_shows() {
        let (mut app, ctx, root) = demo_phone("phone-lyrics-ask");
        app.lyrics_uri = None;
        app.lyrics = Loadable::NotLoaded;
        app.actions.clear();
        app.set_phone_player(true);
        let _ = drawn(&mut app, &ctx);
        assert!(
            !app.actions
                .iter()
                .any(|action| matches!(action, Action::LyricsCardShown)),
            "the card is below the fold"
        );
        app.actions.clear();
        let tall = Rect::from_min_size(egui::Pos2::ZERO, vec2(412.0, 4000.0));
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(tall),
                    ..Default::default()
                },
                |ui| show(&mut app, ui),
            );
            output.textures_delta.clear();
        }
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::LyricsCardShown))
        );
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        assert!(app.phone_lyrics_asked);
        // Words that came back for another song are never shown here.
        let other = crate::demo::sample_lyrics();
        let words: Vec<String> = other.lines.iter().map(|line| line.text.clone()).collect();
        app.lyrics_uri = Some("spotify:track:another".into());
        app.lyrics = Loadable::Loaded(Some(other));
        let mut seen = Vec::new();
        for _ in 0..2 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(tall),
                    ..Default::default()
                },
                |ui| show(&mut app, ui),
            );
            output.textures_delta.clear();
            seen = text_positions(&output).into_keys().collect();
        }
        assert!(
            !seen.iter().any(|text| words.contains(text)),
            "another song's words: {seen:?}"
        );
        // A song with no words shows no card, which also stops the next
        // song's lookup until a card shows.
        app.phone_lyrics_asked = true;
        app.lyrics_uri = app.now_playing().map(|now| now.uri);
        app.lyrics = Loadable::Loaded(None);
        app.actions.clear();
        let _ = drawn(&mut app, &ctx);
        assert!(
            app.actions
                .iter()
                .any(|action| matches!(action, Action::LyricsCardHidden)),
            "a wordless song kept the next lookup armed: {:?}",
            app.actions
        );
        app.lyrics_uri = Some("spotify:track:another".into());
        app.lyrics = Loadable::Loaded(Some(crate::demo::sample_lyrics()));
        app.phone_lyrics_asked = true;

        // Back under the fold, later songs are not looked up.
        app.actions.clear();
        let _ = drawn(&mut app, &ctx);
        for action in std::mem::take(&mut app.actions) {
            app.apply(action, &ctx);
        }
        assert!(!app.phone_lyrics_asked, "the card left view and still asks");
        let _ = std::fs::remove_dir_all(root);
    }

    /// After a scroll, the lyrics card's Follow button takes untimed lyrics
    /// back to following the song.
    #[cfg(feature = "demo")]
    #[test]
    fn the_lyrics_cards_follow_button_resumes_following() {
        let (mut app, ctx, root) = demo_phone("phone-follow");
        app.set_phone_player(true);
        app.lyrics_uri = app.now_playing().map(|now| now.uri);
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
