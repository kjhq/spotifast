//! One finger, one direction: how the phone's nested scrolling behaves.
//!
//! The phone's pages scroll up and down while shelves and chip rows inside
//! them scroll sideways. egui hands a drag to the innermost scroll area under
//! the finger whatever way the finger moves, so a page could not be scrolled
//! from a shelf. Here the finger's first clear movement picks the direction
//! and keeps it until it lifts, as Spotify's app does: sideways moves the
//! shelf it landed on, up and down moves the page.

use egui::{Context, Id, Pos2, Rect};

/// How far a finger travels before its direction counts: egui's own
/// distance before a press becomes a drag, so the direction is known by
/// the first frame anything drags, and a sideways swipe never moves the
/// page a little first.
fn slop(ctx: &Context) -> f32 {
    ctx.options(|options| options.input_options.max_click_dist)
}

/// Kinetic scrolling's slowdown, in points per second squared, as egui's own
/// scroll areas use.
const FRICTION: f32 = 1000.0;

/// Below this speed, in points per second, a fling stops.
const STOP_SPEED: f32 = 20.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// The current gesture: where it went down and, once decided, its direction.
#[derive(Clone, Copy, Debug, Default)]
struct Gesture {
    origin: Option<Pos2>,
    axis: Option<Axis>,
    /// The finger has lifted this frame: the gesture is kept one frame
    /// more, so a shelf can fling with the release's speed.
    lifted: bool,
}

fn gesture_id() -> Id {
    Id::new("touch-gesture")
}

/// Marks the screen as a touch screen from the very first frame.
///
/// egui turns drag scrolling on only once it has seen a touch, and it finds
/// what a press lands on from the frame before, so without this the first
/// swipe after launch scrolled nothing. A cancelled touch of its own device
/// sets that up and touches nothing.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn prime(raw_input: &mut egui::RawInput, primed: &mut bool) {
    if *primed {
        return;
    }
    *primed = true;
    raw_input.events.insert(
        0,
        egui::Event::Touch {
            device_id: egui::TouchDeviceId(u64::MAX),
            id: egui::TouchId(0),
            phase: egui::TouchPhase::Cancel,
            pos: Pos2::ZERO,
            force: None,
        },
    );
}

/// Where the primary pointer lifted in this frame, or `None` with no lift
/// or a cancelled touch. Swipes decide from this point, not from the last
/// frame's position, which can be short of or past where the finger left.
pub fn lifted_at(ctx: &Context) -> Option<Pos2> {
    ctx.input(|input| {
        let mut lifted = None;
        let mut cancelled = false;
        for event in &input.events {
            match event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                } => lifted = Some(*pos),
                egui::Event::Touch {
                    phase: egui::TouchPhase::Cancel,
                    ..
                } => cancelled = true,
                _ => {}
            }
        }
        lifted.filter(|_| !cancelled)
    })
}

/// How long a finger rests before it counts as a long press, in seconds:
/// Android's own 400 to 500 ms, not egui's 0.8 s, which felt like a tap
/// that never came.
const LONG_PRESS: f64 = 0.5;

/// Follows the finger for this frame. Call once per frame before anything
/// asks [`axis`].
pub fn update(ctx: &Context) {
    if ctx.options(|options| options.input_options.max_click_duration) != LONG_PRESS {
        ctx.options_mut(|options| options.input_options.max_click_duration = LONG_PRESS);
    }
    follow(ctx);
}

/// Follows the finger's gesture for this frame, without the phone's
/// shorter long press: a desktop's touch screen calls this, so its shelves
/// and chip rows know a sideways swipe too.
pub fn follow(ctx: &Context) {
    note_source(ctx);
    #[cfg(test)]
    ctx.data_mut(|data| data.remove_temp::<Vec<Rect>>(Id::new(SIDEWAYS_DRAWN)));
    // A resting finger sends no events, so without a frame now and then
    // egui never sees it held long enough and the lift reads as a tap.
    if ctx.input(|input| input.any_touches() && input.pointer.primary_down()) {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    let (down, origin, at) = ctx.input(|input| {
        (
            input.pointer.primary_down(),
            input.pointer.press_origin(),
            input.pointer.interact_pos(),
        )
    });
    let slop = slop(ctx);
    ctx.data_mut(|data| {
        let gesture = data.get_temp_mut_or_default::<Gesture>(gesture_id());
        if !down {
            // Kept for the frame the finger lifts, so a fling knows its way;
            // egui has forgotten where the press began by then.
            if gesture.lifted || origin.is_some() {
                *gesture = Gesture::default();
            } else if gesture.origin.is_some() {
                gesture.lifted = true;
            }
            return;
        }
        if gesture.origin != origin || gesture.lifted {
            *gesture = Gesture {
                origin,
                ..Gesture::default()
            };
        }
        if gesture.axis.is_none()
            && let (Some(origin), Some(at)) = (origin, at)
        {
            let moved = at - origin;
            if moved.length() >= slop {
                gesture.axis = Some(if moved.x.abs() > moved.y.abs() {
                    Axis::Horizontal
                } else {
                    Axis::Vertical
                });
            }
        }
    });
}

/// Where the sideways scrollers drawn this frame are, for tests.
#[cfg(test)]
pub const SIDEWAYS_DRAWN: &str = "touch-sideways-drawn";

fn source_id() -> Id {
    Id::new("touch-last-source")
}

/// Records whether this frame's pointer input came from a finger or a
/// mouse; a frame with neither keeps the last.
fn note_source(ctx: &Context) {
    let source = ctx.input(|input| {
        let mut source = None;
        for event in &input.events {
            match event {
                egui::Event::Touch { .. } => source = Some(true),
                egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
                    if source.is_none() && !input.any_touches() =>
                {
                    source = Some(false);
                }
                _ => {}
            }
        }
        source
    });
    if let Some(touch) = source {
        ctx.data_mut(|data| data.insert_temp(source_id(), touch));
    }
}

/// Whether the pointer is a finger now: the last pointer input came from
/// the touch screen. A desktop with one keeps the mouse's drag and drop,
/// which a finger's drag would turn into a stuck list.
pub fn finger(ctx: &Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(source_id()))
        .unwrap_or(false)
}

fn held_id() -> Id {
    Id::new("touch-held-press")
}

/// Holds a press back one frame when it is the first input from the other
/// pointer, a mouse after a finger or a finger after the mouse. egui hands
/// a press to the widgets as the last frame sensed them, and rows sense
/// drags only for the mouse; one frame of hover first lets them follow the
/// new pointer, so a mouse drag straight after a touch still drags its row.
/// Call from the raw input hook, before egui sees the frame.
pub fn hold_switching_press(ctx: &Context, raw: &mut egui::RawInput) {
    let held = ctx
        .data_mut(|data| data.remove_temp::<Vec<egui::Event>>(held_id()))
        .unwrap_or_default();
    if !held.is_empty() {
        raw.events.splice(0..0, held);
        return;
    }
    let finger_now = if raw
        .events
        .iter()
        .any(|event| matches!(event, egui::Event::Touch { .. }))
    {
        true
    } else if raw.events.iter().any(|event| {
        matches!(
            event,
            egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }
        )
    }) {
        false
    } else {
        return;
    };
    if finger_now == finger(ctx) {
        return;
    }
    let Some((press, at)) = raw
        .events
        .iter()
        .enumerate()
        .find_map(|(index, event)| match event {
            egui::Event::PointerButton {
                pos, pressed: true, ..
            } => Some((index, *pos)),
            _ => None,
        })
    else {
        return;
    };
    let mut rest = raw.events.split_off(press);
    if finger_now {
        // The finger's own touch events stay, so this frame knows a finger.
        let (touches, others): (Vec<_>, Vec<_>) = rest
            .into_iter()
            .partition(|event| matches!(event, egui::Event::Touch { .. }));
        raw.events.extend(touches);
        rest = others;
    }
    // A hover where the press will land, so this frame is the new
    // pointer's and the rows under it sense for it.
    raw.events.push(egui::Event::PointerMoved(at));
    ctx.data_mut(|data| data.insert_temp(held_id(), rest));
    ctx.request_repaint();
}

/// Where the current gesture went down, still known on the frame the
/// finger lifts.
fn gesture_origin(ctx: &Context) -> Option<Pos2> {
    ctx.data(|data| data.get_temp::<Gesture>(gesture_id()))
        .and_then(|gesture| gesture.origin)
}

/// The direction the finger on the screen has taken, once it has.
pub fn axis(ctx: &Context) -> Option<Axis> {
    ctx.data(|data| data.get_temp::<Gesture>(gesture_id()))
        .and_then(|gesture| gesture.axis)
}

/// Whether a page's up-and-down scrolling may follow the finger now: not
/// while it moves a shelf sideways.
pub fn vertical_allowed(ctx: &Context) -> bool {
    axis(ctx) != Some(Axis::Horizontal)
}

/// A sideways scroller's own state between frames: where it was last
/// drawn, its offset and its fling.
#[derive(Clone, Copy, Debug, Default)]
struct Sideways {
    rect: Option<Rect>,
    offset: f32,
    velocity: f32,
}

/// Shows a sideways scroll area that a finger moves only with a sideways
/// gesture that started on it; an up-and-down one passes to the page.
/// With a mouse it is the plain scroll area.
pub fn horizontal<R>(
    ui: &mut egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    area: egui::ScrollArea,
    touch: bool,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    if !touch {
        return area.show(ui, contents);
    }
    // Its own key: several shelves share one page and one parent id.
    let key = ui.make_persistent_id(("touch-sideways", key));
    let mut state = ui
        .data(|data| data.get_temp::<Sideways>(key))
        .unwrap_or_default();
    let origin = gesture_origin(ui.ctx());
    let (delta, released, velocity, dt) = ui.input(|input| {
        (
            input.pointer.delta(),
            input.pointer.any_released(),
            input.pointer.velocity(),
            input.stable_dt.min(0.1),
        )
    });
    // The finger must have landed on the shelf itself, not on the mini
    // player, tab bar or a sheet drawn over it in a layer above.
    let mine = origin.is_some_and(|origin| {
        state.rect.is_some_and(|rect| rect.contains(origin))
            && ui
                .ctx()
                .layer_id_at(origin)
                .is_none_or(|layer| layer == ui.layer_id())
    });
    let mut moved = false;
    if mine && axis(ui.ctx()) == Some(Axis::Horizontal) {
        state.offset -= delta.x;
        state.velocity = 0.0;
        moved = true;
        if released {
            state.velocity = velocity.x;
        }
    } else if state.velocity.abs() >= STOP_SPEED {
        state.offset -= state.velocity * dt;
        let slower = state.velocity.abs() - FRICTION * dt;
        state.velocity = if slower <= STOP_SPEED {
            0.0
        } else {
            slower * state.velocity.signum()
        };
        moved = true;
        ui.ctx().request_repaint();
    } else {
        state.velocity = 0.0;
    }
    let mut area = area.scroll_source(egui::scroll_area::ScrollSource {
        drag: egui::scroll_area::DragScroll::Never,
        ..Default::default()
    });
    if moved {
        area = area.horizontal_scroll_offset(state.offset.max(0.0));
    }
    let output = area.show(ui, contents);
    // Tests tell a shelf's words, which may run past the screen's edge,
    // from any other words, which must not.
    #[cfg(test)]
    ui.ctx().data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<Rect>>(Id::new(SIDEWAYS_DRAWN))
            .push(Rect::from_min_size(
                output.inner_rect.min,
                egui::vec2(output.inner_rect.width(), output.content_size.y),
            ));
    });
    let most = (output.content_size.x - output.inner_rect.width()).max(0.0);
    state.offset = output.state.offset.x.clamp(0.0, most);
    if state.offset <= 0.0 || state.offset >= most {
        state.velocity = 0.0;
    }
    // The shelf's own box: `inner_rect` reaches only as far down as the
    // page's first screen, so once the page scrolled it missed the finger.
    state.rect = Some(Rect::from_min_size(
        output.inner_rect.min,
        egui::vec2(output.inner_rect.width(), output.content_size.y),
    ));
    ui.data_mut(|data| data.insert_temp(key, state));
    output
}

/// The scroll source of a phone page or list that scrolls up and down: the
/// finger always drags it, from the first touch, except while it moves a
/// shelf sideways.
pub fn vertical_source(ctx: &Context) -> egui::scroll_area::ScrollSource {
    egui::scroll_area::ScrollSource {
        drag: if vertical_allowed(ctx) {
            egui::scroll_area::DragScroll::Always
        } else {
            egui::scroll_area::DragScroll::Never
        },
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Vec2;

    fn run(ctx: &Context, events: Vec<egui::Event>) {
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 800.0))),
                events,
                ..Default::default()
            },
            |ui| update(ui.ctx()),
        )
        .textures_delta
        .clear();
    }

    fn press(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// On a desktop with a touch screen, a mouse press that comes straight
    /// after a tap, with no hover between, still drags the row it lands on:
    /// the press waits one frame for the rows to sense the mouse again.
    #[test]
    fn a_mouse_drag_straight_after_a_touch_drags_its_row() {
        let run_frames = |hold: bool| {
            let ctx = Context::default();
            let row = Rect::from_min_size(Pos2::new(0.0, 100.0), Vec2::new(400.0, 56.0));
            let mut started = false;
            let mut frame = |events: Vec<egui::Event>| {
                let mut raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 800.0))),
                    events,
                    ..Default::default()
                };
                if hold {
                    hold_switching_press(&ctx, &mut raw);
                }
                ctx.run_ui(raw, |ui| {
                    follow(ui.ctx());
                    let sense = crate::ui::widgets::row_sense(ui);
                    let response = ui.interact(row, Id::new("row"), sense);
                    started |= response.drag_started_by(egui::PointerButton::Primary);
                })
                .textures_delta
                .clear();
            };
            let at = Pos2::new(200.0, 128.0);
            let touch = |phase| egui::Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(0),
                phase,
                pos: at,
                force: None,
            };
            frame(Vec::new());
            frame(vec![
                touch(egui::TouchPhase::Start),
                egui::Event::PointerMoved(at),
                press(at, true),
            ]);
            frame(vec![
                touch(egui::TouchPhase::End),
                press(at, false),
                egui::Event::PointerGone,
            ]);
            frame(Vec::new());
            assert!(finger(&ctx), "the tap did not count as a finger");
            // The mouse resting where the finger was: a press, no hover.
            frame(vec![press(at, true)]);
            for step in 1..=8 {
                frame(vec![egui::Event::PointerMoved(
                    at + Vec2::new(0.0, 6.0 * step as f32),
                )]);
            }
            frame(vec![press(at + Vec2::new(0.0, 48.0), false)]);
            started
        };
        assert!(run_frames(true), "the mouse drag did not start");
        // Without the hold the press goes to the finger's click-only row.
        assert!(!run_frames(false));
    }

    /// A finger resting on the screen keeps frames coming, so a long press
    /// is seen while it is held; with nothing down the screen can sleep.
    #[test]
    fn a_resting_finger_keeps_frames_coming() {
        let ctx = Context::default();
        let delay = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 800.0))),
                    events,
                    ..Default::default()
                },
                |ui| update(ui.ctx()),
            );
            output.textures_delta.clear();
            output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
        };
        let at = egui::pos2(200.0, 400.0);
        let touch = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(1),
            id: egui::TouchId(0),
            phase,
            pos: at,
            force: None,
        };
        for _ in 0..4 {
            delay(Vec::new());
        }
        assert!(delay(Vec::new()) > std::time::Duration::from_secs(1));
        delay(vec![
            touch(egui::TouchPhase::Start),
            egui::Event::PointerMoved(at),
            press(at, true),
        ]);
        assert!(
            delay(Vec::new()) <= std::time::Duration::from_millis(50),
            "a held finger let the screen sleep"
        );
        assert_eq!(
            ctx.options(|options| options.input_options.max_click_duration),
            LONG_PRESS
        );
    }

    #[test]
    fn the_first_clear_movement_sets_the_direction_until_the_finger_lifts() {
        let ctx = Context::default();
        let down = egui::pos2(200.0, 400.0);
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down), press(down, true)],
        );
        assert_eq!(axis(&ctx), None);
        // Within the slop nothing is decided.
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down + Vec2::new(3.0, 1.0))],
        );
        assert_eq!(axis(&ctx), None);
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down + Vec2::new(20.0, 4.0))],
        );
        assert_eq!(axis(&ctx), Some(Axis::Horizontal));
        // Turning up later keeps the sideways choice.
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down + Vec2::new(22.0, -90.0))],
        );
        assert_eq!(axis(&ctx), Some(Axis::Horizontal));
        assert!(!vertical_allowed(&ctx));
        let up = down + Vec2::new(22.0, -90.0);
        run(&ctx, vec![press(up, false), egui::Event::PointerGone]);
        // The lifting frame still knows the gesture, for a shelf's fling.
        assert_eq!(axis(&ctx), Some(Axis::Horizontal));
        assert_eq!(gesture_origin(&ctx), Some(down));
        run(&ctx, Vec::new());
        assert_eq!(axis(&ctx), None);
        assert_eq!(gesture_origin(&ctx), None);
        // A new finger going up is vertical.
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down), press(down, true)],
        );
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down - Vec2::new(2.0, 30.0))],
        );
        assert_eq!(axis(&ctx), Some(Axis::Vertical));
        assert!(vertical_allowed(&ctx));
        run(&ctx, vec![press(down, false), egui::Event::PointerGone]);
        run(&ctx, Vec::new());

        // The direction is known once egui would start a drag, not later,
        // so the page never moves a little under a sideways swipe.
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down), press(down, true)],
        );
        run(
            &ctx,
            vec![egui::Event::PointerMoved(down + Vec2::new(6.5, 0.0))],
        );
        assert_eq!(axis(&ctx), Some(Axis::Horizontal));
    }

    #[test]
    fn priming_adds_one_cancelled_touch_once() {
        let mut primed = false;
        let mut input = egui::RawInput::default();
        prime(&mut input, &mut primed);
        prime(&mut input, &mut primed);
        assert_eq!(input.events.len(), 1);
        assert!(matches!(
            input.events[0],
            egui::Event::Touch {
                phase: egui::TouchPhase::Cancel,
                ..
            }
        ));
    }
}
