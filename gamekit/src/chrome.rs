// SPDX-License-Identifier: GPL-2.0-or-later
//! The chrome every game shares: the dark card the pause menu, the
//! game-over card, the settings sheet, and the how-to-play sheet sit on; the menu buttons; the
//! pause button and its glyph; the per-game settings record; and the haptic gate. Composed from
//! Day's core pieces, so it renders the same on every toolkit (docs/compose.md).

use day_localization_ui::LocalizedText;
use day_part_haptics::Haptic;
use day_part_sound::{AssetName, Play};
use day_piece_settings::Pref;
use day_pieces::TextSource;
use day_pieces::prelude::*;
use day_reactive::Scope;
use day_spec::{LineCap, LineJoin, StrokeStyle};
use serde::{Deserialize, Serialize};

/// The card surface the overlays sit on.
pub const CARD: Color = Color::rgb(0.08, 0.08, 0.18);
/// The dimming scrim behind a card.
pub const SCRIM: Color = Color::rgba(0.0, 0.0, 0.0, 0.72);
pub const TEXT: Color = Color::rgba(1.0, 1.0, 1.0, 0.85);
pub const TEXT_DIM: Color = Color::rgba(1.0, 1.0, 1.0, 0.55);

thread_local! {
    /// The surface a game's header and readouts are drawn on, set per open cover by the shell.
    static SURFACE_INK: std::cell::Cell<Option<Color>> = const { std::cell::Cell::new(None) };
}

/// Tell the chrome which surface the header sits on, for as long as the current scope (the
/// shell's game cover) is alive. Nine of the ten games are dark, so white ink went unquestioned
/// until 2048's cream board swallowed its own title and pause button.
pub fn set_surface(surface: Color) {
    SURFACE_INK.with(|s| s.set(Some(surface)));
    Scope::current().on_cleanup(|| {
        SURFACE_INK.with(|s| s.set(None));
    });
}

/// Ink for the current game's surface at `alpha`: white on a dark board, near-black on a light
/// one. [`TEXT`] and [`TEXT_DIM`] stay white: cards and sheets bring their own dark surface with
/// them, whatever the game behind them looks like.
pub fn ink_at(alpha: f64) -> Color {
    // Rec. 709 luma: 2048's cream lands near 0.96, every other game's surface below 0.1.
    let light = SURFACE_INK
        .with(|s| s.get())
        .is_some_and(|c| 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b > 0.5);
    if light {
        Color::rgba(0.0, 0.0, 0.0, alpha)
    } else {
        Color::rgba(1.0, 1.0, 1.0, alpha)
    }
}
pub const GOLD: Color = Color::rgb(1.0, 0.84, 0.25);
// Menu button tints (the pause menu).
pub const GREEN: Color = Color::rgb(0.30, 0.70, 0.40);
pub const BLUE: Color = Color::rgb(0.30, 0.55, 0.95);
pub const SLATE: Color = Color::rgb(0.30, 0.40, 0.60);
pub const INDIGO: Color = Color::rgb(0.40, 0.40, 0.70);
pub const AMBER: Color = Color::rgb(0.70, 0.40, 0.10);
pub const RED: Color = Color::rgb(0.85, 0.30, 0.30);

/// One fixed width for every menu button, so a stack of them lines up.
pub const MENU_W: f64 = 180.0;

/// The width a card's content is laid out at where the screen has room. A narrower screen gets
/// narrower content: give a card's rows `.grow(Dimension::Width).max_width(CARD_W)`, never a fixed width,
/// or a 320-point phone (Display Zoom) clips the card and widens the whole page under it.
pub const CARD_W: f64 = 300.0;

/// The widest share of the readout row a readout gets: on a wide screen they sit this far
/// apart, centre to centre, and on a narrow one they share what there is.
const INFO_SLOT: f64 = 112.0;

/// The side of the close and pause buttons: the minimum comfortable touch target.
pub const BUTTON: f64 = 44.0;
/// The size a game's name is drawn at in its header row.
pub const TITLE: f64 = 22.0;
/// The margin the header and the rows under it keep from the edges of the page.
pub const EDGE: f64 = 8.0;

/// The app-wide Sounds default (the shell's Settings › Sound & haptics): what a game's own
/// Sounds switch starts at the first time that game opens. A game that has saved its settings
/// keeps them, so the shell's switch seeds games and never overrides one; the game's pause-menu
/// settings are where a player sets one game apart.
pub static SOUNDS: Pref<bool> = Pref::new("games.sounds", || true);
/// The app-wide Vibrations default, the same way.
pub static VIBRATIONS: Pref<bool> = Pref::new("games.vibrations", || true);

/// The settings every game keeps: sounds and haptics on or off, and whether the how-to-play sheet
/// has opened by itself yet. Persisted per game under its own key; [`Default`] is what a game
/// without a saved record starts from, seeded from [`SOUNDS`] and [`VIBRATIONS`].
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct GameSettings {
    /// On by default, and on for a record saved before sounds existed.
    #[serde(default = "on")]
    pub sounds: bool,
    pub vibrations: bool,
    pub instructions_shown: bool,
}

/// The default for a switch that starts on.
pub fn on() -> bool {
    true
}

impl Default for GameSettings {
    fn default() -> Self {
        GameSettings {
            sounds: SOUNDS.get_untracked(),
            vibrations: VIBRATIONS.get_untracked(),
            instructions_shown: false,
        }
    }
}

/// A sound clip bundled with the app, named by its path under `resource/assets/`.
pub type Sfx = AssetName;

/// A clip by path, for a `const`: `sfx("sounds/shared/tap.wav")`.
pub const fn sfx(path: &'static str) -> Sfx {
    AssetName::from_static(path)
}

/// What a moment sounds and feels like: a clip, when it starts and how loud, and the haptic phrase
/// it goes with. [`cue`] plays both, each behind its own switch.
pub struct Cue {
    pub sound: Option<Sfx>,
    /// Milliseconds after the phrase's start that the clip starts: 0 for most, later when the
    /// phrase itself waits (a game-over sound timed to a sweep).
    pub sound_at: u32,
    pub volume: f32,
    pub haptic: Pattern,
}

/// A game's two feedback switches, read as a cue fires.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feedback {
    pub sounds: bool,
    pub vibrations: bool,
}

/// Play `c`: its phrase when vibrations are on, its clip when sounds are.
pub fn cue(fb: Feedback, c: &Cue) {
    haptic_pattern(fb.vibrations, c.haptic);
    if let Some(clip) = &c.sound {
        sound_after(fb.sounds, clip, c.volume, c.sound_at);
    }
}

/// Play `clip` at `volume` when sounds are on.
pub fn sound(enabled: bool, clip: &Sfx, volume: f32) {
    if enabled {
        day_part_sound::play_with(clip, Play::at(volume));
    }
}

/// Play `clip` at `volume` after `delay_ms`, when sounds are on.
pub fn sound_after(enabled: bool, clip: &Sfx, volume: f32, delay_ms: u32) {
    if !enabled {
        return;
    }
    if delay_ms == 0 {
        sound(true, clip, volume);
        return;
    }
    let clip = clip.clone();
    day_core::task(async move {
        day_core::sleep(delay_ms).await;
        day_part_sound::play_with(&clip, Play::at(volume));
    });
}

/// The shared cues: the shell's own sounds and the ones several games share. Each game adds its
/// own beside these.
pub mod cues {
    use super::{Cue, Haptic, Pattern, Sfx, sfx};

    pub const TICK_BEAT: Pattern = &[(0, Haptic::Selection)];
    pub const LIGHT_BEAT: Pattern = &[(0, Haptic::Light)];
    pub const MEDIUM_BEAT: Pattern = &[(0, Haptic::Medium)];
    pub const HEAVY_BEAT: Pattern = &[(0, Haptic::Heavy)];
    pub const SUCCESS_BEAT: Pattern = &[(0, Haptic::Success)];
    pub const WARNING_BEAT: Pattern = &[(0, Haptic::Warning)];

    /// The clip at `path` at full volume, starting with `haptic`.
    pub const fn with(path: &'static str, haptic: Pattern) -> Cue {
        Cue {
            sound: Some(sfx(path)),
            sound_at: 0,
            volume: 1.0,
            haptic,
        }
    }

    /// Pause, a menu choice.
    pub static SELECT: Cue = with("sounds/shared/select.wav", TICK_BEAT);
    /// A value passing a detent: a snap, a step, a moved selection.
    pub static TICK: Cue = with("sounds/shared/tick.wav", TICK_BEAT);
    pub static TAP: Cue = with("sounds/shared/tap.wav", LIGHT_BEAT);
    pub static PLUCK: Cue = with("sounds/shared/pluck.wav", LIGHT_BEAT);
    /// A new game or level.
    pub static START: Cue = with("sounds/shared/start.wav", MEDIUM_BEAT);
    pub static SUCCESS: Cue = with("sounds/shared/success.wav", SUCCESS_BEAT);
    /// A refused move.
    pub static WARNING: Cue = with("sounds/shared/warning.wav", WARNING_BEAT);
    pub static HINT: Cue = with("sounds/shared/hint.wav", TICK_BEAT);
    pub static THUD: Cue = with("sounds/shared/thud.wav", super::THUD);
    pub static LETDOWN: Cue = with("sounds/shared/letdown.wav", super::LETDOWN);
    pub static OVER_ARCADE: Cue = with("sounds/shared/over_arcade.wav", super::GAME_OVER);
    pub static OVER_PUZZLE: Cue = with("sounds/shared/over_puzzle.wav", super::GAME_OVER);

    /// Every shared clip, for preloading and for the app's check that each one is bundled.
    pub const SHARED: &[Sfx] = &[
        sfx("sounds/shared/select.wav"),
        sfx("sounds/shared/tick.wav"),
        sfx("sounds/shared/tap.wav"),
        sfx("sounds/shared/pluck.wav"),
        sfx("sounds/shared/start.wav"),
        sfx("sounds/shared/success.wav"),
        sfx("sounds/shared/warning.wav"),
        sfx("sounds/shared/hint.wav"),
        sfx("sounds/shared/thud.wav"),
        sfx("sounds/shared/letdown.wav"),
        sfx("sounds/shared/over_arcade.wav"),
        sfx("sounds/shared/over_puzzle.wav"),
    ];
}

/// Play `h` when the game's Vibrations setting allows it and the platform has an engine.
pub fn haptic(enabled: bool, h: Haptic) {
    if enabled && day_part_haptics::is_supported() {
        day_part_haptics::play(h);
    }
}

/// A haptic phrase: `(delay in ms from the start, style)` beats, played in order. Day's
/// engine plays one style at a time, so a phrase is what turns a single tick into a
/// celebration or a letdown.
pub type Pattern = &'static [(u32, Haptic)];

/// A clean win: a rising three-beat.
pub const CELEBRATE: Pattern = &[
    (0, Haptic::Success),
    (120, Haptic::Light),
    (240, Haptic::Medium),
];
/// The big one: a level cleared, four lines at once, the 2048 tile.
pub const BIG_CELEBRATE: Pattern = &[
    (0, Haptic::Success),
    (100, Haptic::Light),
    (200, Haptic::Medium),
    (300, Haptic::Heavy),
    (460, Haptic::Success),
];
/// A setback that is not the end: a life lost, a checkpoint thrown away.
pub const LETDOWN: Pattern = &[(0, Haptic::Error), (160, Haptic::Heavy)];
/// The game ending: two slow thuds and a final buzz.
pub const GAME_OVER: Pattern = &[
    (0, Haptic::Heavy),
    (150, Haptic::Heavy),
    (320, Haptic::Error),
];
/// A firm double tap: a piece locking, a heavy merge.
pub const THUD: Pattern = &[(0, Haptic::Heavy), (60, Haptic::Medium)];

/// Play `pattern` when the game's Vibrations setting allows it: the first beat now, the rest
/// on the UI thread after their delays.
pub fn haptic_pattern(enabled: bool, pattern: Pattern) {
    if !enabled || !day_part_haptics::is_supported() {
        return;
    }
    let Some((&(first_at, first), rest)) = pattern.split_first() else {
        return;
    };
    if first_at == 0 {
        day_part_haptics::play(first);
    }
    let later: Vec<(u32, Haptic)> = if first_at == 0 {
        rest.to_vec()
    } else {
        pattern.to_vec()
    };
    if later.is_empty() {
        return;
    }
    day_core::task(async move {
        let mut elapsed = 0u32;
        for (at, h) in later {
            if at > elapsed {
                day_core::sleep(at - elapsed).await;
                elapsed = at;
            }
            day_part_haptics::play(h);
        }
    });
}

pub fn canvas_font(weight: FontWeight) -> CanvasFont {
    CanvasFont {
        family: None,
        weight: Some(weight),
        italic: false,
    }
}

/// The largest size, up to `size`, at which `text` drawn in `font` is no wider than `width`: a
/// canvas line's shrink-to-fit, so a long score or a long translation narrows instead of running
/// into its neighbor.
pub fn fit_text(text: &str, size: f64, font: &CanvasFont, width: f64) -> f64 {
    let wide = day_core::measure_text(text, size, font).width;
    if wide <= width || wide <= 0.0 {
        size
    } else {
        (size * width.max(0.0) / wide).max(1.0)
    }
}

/// Below this, a fitted title steps aside rather than draw text too small to read.
const LEGIBLE: f64 = 10.0;

/// A one-line title for a header it shares with scores and buttons: drawn at `size` when the row
/// leaves it room, narrowed to fit when it does not, and left out once that would take it below a
/// legible size. A label in that spot wraps or ellipsizes instead, one letter per line at worst.
/// Give it `.grow(Dimension::Width)` so it takes what the row has left.
pub fn fitted_title(text: LocalizedText, size: f64, weight: FontWeight, color: Color) -> AnyPiece {
    fitted(text, size, weight, color, None)
}

/// A [`fitted_title`] that heads its screen: the game's name in the header row, which a screen
/// reader then offers among the page's headings.
pub(crate) fn fitted_heading(
    text: LocalizedText,
    size: f64,
    weight: FontWeight,
    color: Color,
) -> AnyPiece {
    fitted(text, size, weight, color, Some(Role::Heading(1)))
}

fn fitted(
    text: LocalizedText,
    size: f64,
    weight: FontWeight,
    color: Color,
    role: Option<Role>,
) -> AnyPiece {
    let spoken = text.clone();
    canvas(move |d, sz| {
        let s = text.format();
        let font = canvas_font(weight);
        let fit = fit_text(&s, size, &font, sz.width).min(sz.height * 0.75);
        if fit >= LEGIBLE {
            d.text(
                &s,
                Point::new(sz.width / 2.0, sz.height / 2.0),
                TextStyle {
                    size: fit,
                    color: color.into(),
                    anchor: TextAnchor::CENTERED,
                    font,
                },
            );
        }
    })
    .a11y(move |a| match role {
        Some(role) => a.label(spoken).role(role),
        None => a.label(spoken),
    })
    .height(size * 1.5)
    .any()
}

/// A round stroke style `size` points across.
pub fn stroke_style(size: f64) -> StrokeStyle {
    StrokeStyle {
        width: (size * 0.12).max(1.5),
        cap: LineCap::Round,
        join: LineJoin::Round,
        ..Default::default()
    }
}

/// The pause-circle glyph, centered at `c` in a `size`-point square.
pub fn draw_pause_glyph(d: &mut Draw, c: Point, size: f64, color: Color) {
    let s = size / 2.0;
    let style = stroke_style(size);
    let p = |x: f64, y: f64| Point::new(c.x + x * s, c.y + y * s);
    d.stroke_styled(
        Shape::Ellipse(Rect::new(c.x - s, c.y - s, 2.0 * s, 2.0 * s)),
        color,
        style.clone(),
    );
    d.stroke_styled(
        Shape::Line(p(-0.25, -0.4), p(-0.25, 0.4)),
        color,
        style.clone(),
    );
    d.stroke_styled(Shape::Line(p(0.25, -0.4), p(0.25, 0.4)), color, style);
}

/// A check mark, centered at `c` in a `size`-point square.
pub fn draw_check_glyph(d: &mut Draw, c: Point, size: f64, color: Color) {
    let s = size / 2.0;
    let p = |x: f64, y: f64| Point::new(c.x + x * s, c.y + y * s);
    d.stroke_styled(
        PathBuilder::new()
            .move_to(p(-0.8, 0.05))
            .line_to(p(-0.25, 0.65))
            .line_to(p(0.85, -0.6))
            .build(),
        color,
        stroke_style(size),
    );
}

/// A cross, centered at `c` in a `size`-point square.
pub fn draw_cross_glyph(d: &mut Draw, c: Point, size: f64, color: Color) {
    let s = size / 2.0;
    let style = stroke_style(size);
    let p = |x: f64, y: f64| Point::new(c.x + x * s, c.y + y * s);
    d.stroke_styled(
        Shape::Line(p(-0.7, -0.7), p(0.7, 0.7)),
        color,
        style.clone(),
    );
    d.stroke_styled(Shape::Line(p(-0.7, 0.7), p(0.7, -0.7)), color, style);
}

/// The 44-point pause button (a pause circle), for a game's top-trailing corner.
pub fn pause_button(a11y: LocalizedText, id: ElementId, action: impl Fn() + 'static) -> AnyPiece {
    canvas(|d, sz| {
        draw_pause_glyph(
            d,
            Point::new(sz.width / 2.0, sz.height / 2.0),
            24.0,
            ink_at(0.7),
        );
    })
    .on_tap(action)
    .a11y(move |a| a.label(a11y).role(Role::Button))
    .id(id)
    .frame(44.0, 44.0)
    .any()
}

/// The 44-point close button (a circled cross) that opens a game's header row: the one way out
/// of a game. Tapping it runs what the shell registered with [`crate::on_close`].
pub fn close_button() -> AnyPiece {
    let close = close_command();
    canvas(|d, sz| {
        // The circle sits a little inside the 44pt touch target, as it did when the shell drew
        // this on top of the game.
        let r = sz.width.min(sz.height) * 0.40;
        let c = Point::new(sz.width / 2.0, sz.height / 2.0);
        d.fill(
            Shape::Ellipse(Rect::new(c.x - r, c.y - r, 2.0 * r, 2.0 * r)),
            Color::rgba(0.5, 0.5, 0.55, 0.35),
        );
        draw_cross_glyph(d, c, r * 1.2, ink_at(0.92));
    })
    .on_tap(move || {
        close.invoke();
    })
    .a11y(|a| a.label(crate::res::str::gk_close()).role(Role::Button))
    // The id every dayscript taps to leave a game.
    .id(id!(close_game))
    .frame(BUTTON, BUTTON)
    .any()
}

/// The top row every game wears: the close button, the game's name, the pause button. One row,
/// so the three line up with each other on every game and every screen. The close button is
/// part of the layout rather than something laid over it, and no game leaves a gap of its own
/// guessing at its width.
pub fn game_header(
    title: LocalizedText,
    pause_id: ElementId,
    on_pause: impl Fn() + 'static,
) -> AnyPiece {
    row((
        close_button(),
        fitted_heading(title, TITLE, FontWeight::Heavy, ink_at(0.85)).grow(Dimension::Width),
        pause_button(crate::res::str::gk_pause(), pause_id, on_pause),
    ))
    .align(VAlign::Center)
    .padding(Insets::horizontal(EDGE))
    .any()
}

/// The header for a screen with nothing to pause, a game's deck picker, say. The pause button's
/// room is kept, so the title sits exactly where it does on the screens that have one.
pub fn game_header_plain(title: LocalizedText) -> AnyPiece {
    row((
        close_button(),
        fitted_heading(title, TITLE, FontWeight::Heavy, ink_at(0.85)).grow(Dimension::Width),
        spacer().width(BUTTON),
    ))
    .align(VAlign::Center)
    .padding(Insets::horizontal(EDGE))
    .any()
}

/// A readout's caption size: the Caption text style at the default text size.
const INFO_CAPTION: f64 = 12.0;
/// Value size for a compact in-game readout.
const INFO_VALUE: f64 = 18.0;
/// The caption and value share a one-point gap.
const INFO_CAPTION_H: f64 = INFO_CAPTION * 1.15;
const INFO_H: f64 = INFO_CAPTION_H + 1.0 + INFO_VALUE * 1.15;
/// The narrowest a readout gets where nothing gives it a width of its own.
const INFO_MIN_W: f64 = 64.0;

/// The text of a readout's value as it stands, subscribing to whatever it reads.
fn read_text(source: &TextSource) -> String {
    match source {
        TextSource::Static(s) => s.clone(),
        TextSource::Dyn(f) => f(),
    }
}

/// A caption over a readout, drawn at a fixed size like [`info_stat`]'s own: for a readout a
/// game draws itself (Breakout's lives, Sirtet's next piece).
pub fn info_caption(caption: LocalizedText) -> AnyPiece {
    let ink = ink_at(0.55);
    let spoken = caption.clone();
    canvas(move |d, sz| {
        let text = caption.format();
        let font = canvas_font(FontWeight::Regular);
        d.text(
            &text,
            Point::new(sz.width / 2.0, sz.height / 2.0),
            TextStyle {
                size: fit_text(&text, INFO_CAPTION, &font, sz.width),
                color: ink.into(),
                anchor: TextAnchor::CENTERED,
                font,
            },
        );
    })
    .a11y(move |a| a.label(spoken.clone()))
    .height(INFO_CAPTION_H)
    .grow(Dimension::Width)
    .min_width(INFO_MIN_W)
    .any()
}

/// One readout for a game's info row: a dim caption over its value, in the size and weight every
/// game uses for these. `stat` is its bigger cousin, for the numbers on a results card.
///
/// Drawn at a fixed size rather than set as labels: a score is decoration around the play
/// area, and under a large accessibility text size it grew until the game had no room left
/// to play in. A value too wide for its share of the row narrows instead. A screen reader
/// still hears the caption and the value, and a script reads the value with `assert_text`.
/// The cards and sheets keep scaling with the reader's text size.
pub fn info_stat<M, C>(
    caption: LocalizedText,
    value: impl IntoText<M>,
    // A constant, or a source that recolors the value as the game changes: Sudoku's clock turns
    // once the puzzle is given up, and its difficulty carries that difficulty's accent.
    color: impl IntoReactive<Color, C>,
    id: ElementId,
) -> AnyPiece {
    let value = value.into_text();
    let color = color.into_reactive();
    let ink = ink_at(0.55);
    let (spoken_caption, spoken_value) = (caption.clone(), value.clone());
    canvas(move |d, sz| {
        let w = sz.width;
        let cap = caption.format();
        let cap_font = canvas_font(FontWeight::Regular);
        d.text(
            &cap,
            Point::new(w / 2.0, INFO_CAPTION_H / 2.0),
            TextStyle {
                size: fit_text(&cap, INFO_CAPTION, &cap_font, w),
                color: ink.into(),
                anchor: TextAnchor::CENTERED,
                font: cap_font,
            },
        );
        let val = read_text(&value);
        let val_font = canvas_font(FontWeight::Bold);
        d.text(
            &val,
            Point::new(w / 2.0, (INFO_CAPTION_H + 1.0 + sz.height) / 2.0),
            TextStyle {
                size: fit_text(&val, INFO_VALUE, &val_font, w),
                color: color.get().into(),
                anchor: TextAnchor::CENTERED,
                font: val_font,
            },
        );
    })
    // The value as a source, not a string read once: the binding re-reads it as the game
    // changes, which keeps a screen reader and `assert_text` on the current score.
    .a11y(move |a| {
        let v = spoken_value.clone();
        a.label(spoken_caption.clone()).value(move || read_text(&v))
    })
    .id(id)
    .height(INFO_H)
    .grow(Dimension::Width)
    .min_width(INFO_MIN_W)
    .any()
}

/// The row of readouts directly under the header: the score, the clock, whatever the game
/// counts. Built from [`info_stat`]s, each centered in an equal share of the row. The row is
/// at most [`INFO_SLOT`] per readout wide and narrows with the screen, so four readouts still
/// fit a 320-point phone where fixed gaps between them ran off its edge.
pub fn info_row(stats: Vec<AnyPiece>) -> AnyPiece {
    let slots = stats.len().max(1) as f64;
    let stats: Vec<AnyPiece> = stats
        .into_iter()
        .map(|s| s.grow(Dimension::Width).any())
        .collect();
    row(stats)
        .align(VAlign::Center)
        .grow(Dimension::Width)
        .max_width(slots * INFO_SLOT)
        .padding(Insets {
            bottom: 2.0,
            ..Insets::horizontal(EDGE)
        })
        .any()
}

/// The shape of a game page: the header row, the readouts under it, the play area centered in
/// what is left, and whatever controls belong at the foot of the page.
///
/// Pass `None` for a game with no readouts or no footer; the row is not there. A play
/// area that grows fills the middle, and one with a size of its own is centered in it, which is
/// what puts a board in the middle of the space between the readouts and the controls.
pub fn game_frame(
    header: AnyPiece,
    info: Option<AnyPiece>,
    play: AnyPiece,
    footer: Option<AnyPiece>,
) -> AnyPiece {
    // The play area is the only child that takes what the header and the rows around it leave.
    // A spacer either side of it would centre it, but spacers are the cells layout hands the
    // slack to first, which leaves a play area that grows sitting at its smallest. A growing
    // stack centres instead: one that fills takes the whole box, one with a size of its own sits
    // in the middle of it.
    column((header, info, zstack([play]).grow(Dimension::Both), footer))
        .align(HAlign::Center)
        .grow(Dimension::Both)
        .any()
}

/// The dimming layer under a card. Absorbs taps so the game underneath never hears them.
pub fn scrim() -> AnyPiece {
    canvas(|d, sz| {
        d.fill(Shape::Rect(Rect::new(0.0, 0.0, sz.width, sz.height)), SCRIM);
    })
    .on_tap(|| {})
    // A dimming layer, nothing to read or press.
    .a11y(|a| a.decorative())
    .grow(Dimension::Both)
    .any()
}

/// The rounded dark card an overlay's content sits on, kept [`EDGE`] clear of the screen's
/// sides. Its content sizes itself to [`CARD_W`] or less (see there).
pub fn card(content: impl Piece) -> AnyPiece {
    content
        .padding(Space::XL)
        .background(CARD)
        .corner_radius(20.0)
        .max_width(380.0)
        .padding(EDGE)
        .any()
}

/// A card's headline: "PAUSED", "GAME over".
pub fn card_title(text: LocalizedText, color: Color) -> AnyPiece {
    label(text)
        .a11y(|a| a.role(Role::Heading(2)))
        .font(Font::LargeTitle)
        .weight(FontWeight::Black)
        .color(color)
        .align(TextAlign::Center)
        .any()
}

/// A menu button: filled in `tint`, one fixed width so the stack lines up.
pub fn menu_button(
    title: LocalizedText,
    tint: Color,
    id: ElementId,
    action: impl Fn() + 'static,
) -> AnyPiece {
    button(title)
        .prominent()
        .tint(tint)
        .action(action)
        .id(id)
        .width(MENU_W)
        .any()
}

/// A caption over a value, centered: the "Score / 1240" block of a results card.
pub fn stat<M>(
    caption: LocalizedText,
    value: impl IntoText<M>,
    font: Font,
    color: Color,
    id: ElementId,
) -> AnyPiece {
    column((
        label(caption).font(Font::Caption).color(TEXT_DIM),
        label(value).font(font).bold().tabular().color(color).id(id),
    ))
    .spacing(2.0)
    .align(HAlign::Center)
    .any()
}

/// A settings card's section heading.
pub fn section_heading(text: LocalizedText) -> AnyPiece {
    label(text)
        .a11y(|a| a.role(Role::Heading(3)))
        .font(Font::Caption)
        .weight(FontWeight::Semibold)
        .color(TEXT_DIM)
        .any()
}

/// A settings row: a title on the leading edge, its control trailing.
pub fn setting_row(title: LocalizedText, control: AnyPiece) -> AnyPiece {
    row((label(title).color(TEXT).grow(Dimension::Width), control))
        .align(VAlign::Center)
        .grow(Dimension::Width)
        .max_width(CARD_W)
        .any()
}

/// A block of the how-to-play sheet.
pub enum Help {
    Heading(LocalizedText),
    /// A paragraph or bullet; inline markdown for the emphasis.
    Para(LocalizedText),
    /// A group of supplementary instructions supplied by the game.
    Supplement(AnyPiece),
}

/// The how-to-play sheet: a title and a Done button fixed in the card's chrome, with the
/// headings and paragraphs scrolling between them, so Done is always in reach however long the
/// sheet. At most fifteen blocks per call (a Day tuple's arity); longer sheets split their
/// blocks across two columns.
pub fn instructions_card(
    title: LocalizedText,
    blocks: Vec<Help>,
    done_id: ElementId,
    on_done: impl Fn() + 'static,
) -> AnyPiece {
    let mut pieces: Vec<AnyPiece> = Vec::with_capacity(blocks.len());
    for block in blocks {
        pieces.push(match block {
            Help::Supplement(piece) => piece,
            Help::Heading(t) => label(t)
                .a11y(|a| a.role(Role::Heading(3)))
                .font(Font::Headline)
                .color(Color::WHITE)
                .align(TextAlign::Leading)
                .any(),
            Help::Para(t) => label(t)
                .font(Font::Body)
                .color(TEXT)
                .markdown()
                .align(TextAlign::Leading)
                .any(),
        });
    }
    card(
        column((
            label(title)
                .a11y(|a| a.role(Role::Heading(2)))
                .font(Font::Title2)
                .bold()
                .color(Color::WHITE),
            scroll(
                column(pieces)
                    .spacing(10.0)
                    .align(HAlign::Leading)
                    .grow(Dimension::Width)
                    .max_width(CARD_W),
            )
            // At most 360 points, and less on a short screen (a phone held sideways), so Done
            // stays on screen.
            .max_height(360.0),
            button(crate::res::str::gk_done())
                .prominent()
                .action(on_done)
                .id(done_id),
        ))
        .spacing(Space::M)
        .align(HAlign::Leading)
        .grow(Dimension::Width)
        .max_width(CARD_W),
    )
}

/// The shell's leave-game operation, shared by the canvas header and every pause/results card.
pub fn close_command() -> Command {
    Command::new(id!(close_game), crate::res::str::gk_close(), crate::close)
}

/// A pause/results-card presentation of the same command as the header's close glyph: "Close
/// Game", since progress is always saved and nothing is lost by leaving.
pub fn close_game_button(tint: Color, id: ElementId) -> AnyPiece {
    close_command()
        .button()
        .prominent()
        .tint(tint)
        .id(id)
        .width(MENU_W)
        .any()
}
