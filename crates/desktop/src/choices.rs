//! Everything that can be picked without pointing at the table itself, always in
//! the same two shapes. Several things to choose between are lines of one panel, each
//! with a bar of light at its left. A single way on is a key, where the key that ends
//! the turn is.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::{DecisionKind, Side};
use icebreach_play::show::{IceShown, Prompt, RunShown, Shown, Standing, Unit, title};
use icebreach_play::text::count;

use crate::cards::{Card, CardArt, Hovered, left_alone, pointed_at};
use crate::counters::{Control, control_with};
use crate::game::{Go, Pick, Playback, Preview, Table};
use crate::hud::{
    HEIGHT as SCREEN, INK, LIME, Letters, PANEL, Pin, RED, Redrawn, SOFT, Size, backed, light,
    plate, side_by_side,
};
use crate::layout::{Grip, Layout};
use crate::menu::spot;
use crate::run::{BESIDE, Bar, HEIGHT as ICE_HEIGHT, Hologram};
use crate::table::{VIEW, at, seen};
use crate::theme::Theme;

/// More answers than this stand in several columns.
const MOST_ANSWERS: usize = 4;
/// How wide a panel is, for each column.
pub const PANEL_WIDE: f32 = 420.0;
/// Where it is asked whether to keep the cards laid out beside it.
const OPENING: Vec2 = Vec2::new(3.75, 0.6);
/// How low on the table one may end.
const FOOT: f32 = -3.92;
/// How much of its node's height a key fills. The rest is for its glow.
const FILLED: f32 = 0.70;

/// Where there is room at the right of the way back.
pub const BESIDE_BACK: f32 = 212.0;

/// Keys at the top of a menu, from this far to the right.
pub fn first_row(left: f32) -> impl Bundle {
    let node = Node {
        height: px(62),
        ..spot(left, 21.0)
    };
    side_by_side(14.0, node)
}

pub fn plugin(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<Face>::default());
}

#[derive(Clone, Copy, Default, PartialEq, ShaderType)]
struct Colours {
    top: Vec4,
    bottom: Vec4,
    edge: Vec4,
    /// How strongly it glows, how much of its node's height is the key, how much
    /// its upper half shines, and how it is cut.
    shape: Vec4,
}

/// What a key looks like.
#[derive(Asset, AsBindGroup, Clone, TypePath)]
pub struct Face {
    #[uniform(0)]
    colours: Colours,
}

impl UiMaterial for Face {
    fn fragment_shader() -> ShaderRef {
        "shaders/key.wesl".into()
    }
}

/// How the ends of a key are cut.
#[derive(Clone, Copy, PartialEq)]
pub enum Cut {
    /// To a point at both ends.
    Pointed,
    /// Straight where it comes out from a portrait, and slanting at its other end.
    ToTheRight,
}

impl Cut {
    fn number(self) -> f32 {
        match self {
            Self::Pointed => 0.0,
            Self::ToTheRight => 1.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// What the player will usually want.
    Main,
    /// Something else they could do.
    Other,
    /// Something of this colour that is not for pressing.
    Plain(LinearRgba),
    /// It can't be pressed now.
    Dark,
}

impl Look {
    /// How far the node of a key this tall reaches past it, for its glow.
    pub fn glow_beside(tall: f32) -> f32 {
        tall * (1.0 / FILLED - 1.0) / 2.0
    }

    fn colours(self, theme: &Theme, lit: bool, cut: Cut) -> Colours {
        let (colour, glow) = match self {
            Self::Main => (theme.accent(), 0.5),
            Self::Other => (LinearRgba::rgb(0.075, 0.06, 0.62), 0.22),
            Self::Plain(colour) => (colour, 0.0),
            Self::Dark => (LinearRgba::rgb(0.012, 0.008, 0.03), 0.0),
        };
        let (up, glow) = match (self, lit) {
            (Self::Dark | Self::Plain(_), _) => (0.0, glow),
            (_, true) => (0.16, glow + 0.35),
            (_, false) => (0.035, glow),
        };
        let top = colour.mix(&LinearRgba::WHITE, up);
        let bottom = colour * if lit { 0.62 } else { 0.36 };
        let edge = match self {
            Self::Dark => LinearRgba::new(0.5, 0.6, 0.8, 0.35),
            _ => LinearRgba::rgb(1.0, 0.86, 0.82),
        };
        Colours {
            top: top.with_alpha(1.0).to_vec4(),
            bottom: bottom.with_alpha(1.0).to_vec4(),
            edge: edge.to_vec4(),
            shape: Vec4::new(
                glow,
                FILLED,
                if self == Self::Dark { 0.03 } else { 0.09 },
                cut.number(),
            ),
        }
    }
}

/// A key, and what it looks like.
#[derive(Component)]
pub struct Key {
    look: Look,
    cut: Cut,
    lit: bool,
}

/// A line that can be picked, and whether it is lit.
#[derive(Component)]
pub struct Line {
    colour: Color,
    /// What is behind it while it is not, and how strongly.
    behind: (Color, f32),
    lit: bool,
}

impl Line {
    pub fn new(colour: Color, behind: (Color, f32)) -> Self {
        Self {
            colour,
            behind,
            lit: false,
        }
    }
}

/// The number of the option something picks.
#[derive(Component)]
pub struct Picks(usize);

fn can_be_picked(parent: &mut ChildSpawnerCommands, key: Entity, pick: Pick) {
    let commands = parent.commands_mut();
    let mut key = commands.entity(key);
    key.insert(Hovered(false))
        .observe(pointed_at)
        .observe(left_alone);
    picked_by(&mut key, pick);
}

/// Draws lines and keys.
pub struct Pen<'a> {
    pub letters: &'a Letters,
    pub theme: Theme,
    pub faces: &'a mut Assets<Face>,
}

impl Pen<'_> {
    pub fn key(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        words: &str,
        costs: &[(u32, Unit)],
        look: Look,
        pick: Option<Pick>,
    ) -> Entity {
        self.key_about(parent, words, "", costs, look, pick)
    }

    /// The same with a small line under its name, if there is anything to say.
    fn key_about(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        words: &str,
        about: &str,
        costs: &[(u32, Unit)],
        look: Look,
        pick: Option<Pick>,
    ) -> Entity {
        let face = Face {
            colours: look.colours(&self.theme, false, Cut::Pointed),
        };
        let small = look == Look::Dark && pick.is_some();
        let (tall, wide, size) = if small {
            (62.0, 150.0, Size::Small)
        } else {
            (96.0, 246.0, Size::Strong)
        };
        let mut key = parent.spawn((
            Key {
                look,
                cut: Cut::Pointed,
                lit: false,
            },
            Hovered(false),
            MaterialNode(self.faces.add(face)),
            Node {
                height: px(tall),
                min_width: px(wide),
                // So that the points of small keys end under those of large ones.
                margin: UiRect::right(px(if small { 5 } else { 0 })),
                padding: UiRect::horizontal(px(tall * 0.5)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                column_gap: px(7),
                ..default()
            },
        ));
        let colour = match (look, pick) {
            (Look::Dark, None) => SOFT.with_alpha(0.7),
            _ => Color::WHITE,
        };
        let l = self.letters;
        key.with_children(|inside| {
            if about.is_empty() {
                inside.spawn(l.text(words, size, colour));
            } else {
                inside
                    .spawn((column(AlignItems::Center, 0.0), Pickable::IGNORE))
                    .with_children(|lines| {
                        lines.spawn(l.text(words, size, colour));
                        lines.spawn(l.text(about, Size::Small, SOFT));
                    });
            }
            l.costs(inside, costs, size, colour);
        })
        .observe(pointed_at)
        .observe(left_alone);
        if let Some(pick) = pick {
            picked_by(&mut key, pick);
        }
        key.id()
    }

    /// The way back from a menu, always in the same corner.
    pub fn way_back(&mut self, page: &mut ChildSpawnerCommands, pick: Pick) {
        page.spawn(first_row(36.0)).with_children(|key| {
            self.key(key, "Back", &[], Look::Dark, Some(pick));
        });
    }

    /// What a menu is called, beside the way back.
    pub fn name_menu(&self, page: &mut ChildSpawnerCommands, words: &str) {
        page.spawn((spot(BESIDE_BACK, 26.0), Pickable::IGNORE))
            .with_child(self.letters.text(words, Size::Purse, INK));
    }

    /// A large key with a line under its name.
    pub fn wide_key(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        words: &str,
        about: Option<&str>,
        look: Look,
        size: Vec2,
        pick: Pick,
    ) {
        let key = self.around(parent, look, Cut::Pointed, size, |inside, l| {
            inside
                .spawn((column(AlignItems::Center, 0.0), Pickable::IGNORE))
                .with_children(|lines| {
                    let large = if about.is_some() {
                        Size::Title
                    } else {
                        Size::Purse
                    };
                    lines.spawn(l.text(words, large, Color::WHITE));
                    if let Some(about) = about {
                        lines.spawn(l.text(about, Size::Words, Color::WHITE));
                    }
                });
        });
        can_be_picked(parent, key, pick);
    }

    /// The shape of a key around whatever is put in it, which can be a control.
    pub fn shape(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        control: Option<Control>,
        look: Look,
        cut: Cut,
        size: Vec2,
        inside: impl FnOnce(&mut ChildSpawnerCommands, &Letters),
    ) {
        let key = self.around(parent, look, cut, size, inside);
        if let Some(control) = control {
            control_with(parent.commands_mut(), key, control);
        } else {
            parent.commands_mut().entity(key).insert(Pickable::IGNORE);
        }
    }

    /// Its glow takes no room of its own.
    fn around(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        look: Look,
        cut: Cut,
        size: Vec2,
        inside: impl FnOnce(&mut ChildSpawnerCommands, &Letters),
    ) -> Entity {
        let face = Face {
            colours: look.colours(&self.theme, false, cut),
        };
        let glow = Look::glow_beside(size.y);
        let mut key = parent.spawn((
            Key {
                look,
                cut,
                lit: false,
            },
            MaterialNode(self.faces.add(face)),
            Node {
                width: px(size.x + 2.0 * glow),
                height: px(size.y / FILLED),
                margin: UiRect::all(px(-glow)),
                padding: UiRect::all(px(glow)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_shrink: 0.0,
                ..default()
            },
        ));
        key.with_children(|key| inside(key, self.letters));
        key.id()
    }

    /// Somewhere to go from here.
    pub fn row(&self, parent: &mut ChildSpawnerCommands, name: &str, about: &str, to: Go) {
        self.band(parent, Pick::Go(to), |inside| {
            inside.spawn(self.letters.text(name, Size::Figure, INK));
            if !about.is_empty() {
                inside.spawn(self.letters.text(about, Size::Small, SOFT));
            }
        });
    }

    /// A line to pick, with a bar of light at its left.
    fn band(
        &self,
        parent: &mut ChildSpawnerCommands,
        pick: Pick,
        inside: impl FnOnce(&mut ChildSpawnerCommands),
    ) {
        let bar = (light(self.theme.clicks()), false);
        self.lined(parent, band_node(), bar, (PANEL, 0.92), pick, inside);
    }

    /// One of several things of which one is always chosen.
    pub fn choice(
        &self,
        parent: &mut ChildSpawnerCommands,
        name: &str,
        chosen: bool,
        wide: f32,
        pick: Pick,
    ) -> Entity {
        let (bar, behind, words) = chosen_or(chosen, light(self.theme.clicks()));
        self.label(parent, name, bar, (behind, words), wide, pick)
    }

    /// Something that is there or left out, with a bar of its own colour.
    pub fn toggle(
        &self,
        parent: &mut ChildSpawnerCommands,
        name: &str,
        there: bool,
        colour: LinearRgba,
        wide: f32,
        pick: Pick,
    ) -> Entity {
        let (bar, words) = if there {
            (Color::from(colour), INK)
        } else {
            (Color::from(colour).with_alpha(0.3), SOFT.with_alpha(0.45))
        };
        self.label(parent, name, (bar, there), (PANEL, words), wide, pick)
    }

    fn label(
        &self,
        parent: &mut ChildSpawnerCommands,
        name: &str,
        bar: (Color, bool),
        (behind, words): (Color, Color),
        wide: f32,
        pick: Pick,
    ) -> Entity {
        let node = Node {
            width: px(wide),
            padding: UiRect::axes(px(12), px(8)),
            ..default()
        };
        self.entry(parent, node, bar, behind, pick, |inside| {
            inside.spawn(self.letters.text(name, Size::Words, words));
        })
    }

    /// Anything to pick from a list, with a bar at its left and this behind it.
    pub fn entry(
        &self,
        parent: &mut ChildSpawnerCommands,
        node: Node,
        (colour, thick): (Color, bool),
        behind: Color,
        pick: Pick,
        inside: impl FnOnce(&mut ChildSpawnerCommands),
    ) -> Entity {
        self.lined(
            parent,
            node,
            (colour, thick),
            (behind, BEHIND),
            pick,
            inside,
        )
    }

    /// The same with something behind it that is this strong.
    fn lined(
        &self,
        parent: &mut ChildSpawnerCommands,
        node: Node,
        (colour, thick): (Color, bool),
        behind: (Color, f32),
        pick: Pick,
        inside: impl FnOnce(&mut ChildSpawnerCommands),
    ) -> Entity {
        let mut line = barred(parent, node, (colour, thick), behind);
        line.with_children(inside);
        picked_by(&mut line, pick);
        line.id()
    }

    /// What a choice is about, over a line for each answer.
    fn question(
        &self,
        commands: &mut Commands,
        spot: Vec2,
        title: &str,
        detail: &str,
        answers: &[(usize, &Shown)],
        usual: bool,
    ) {
        let columns = answers.len().div_ceil(MOST_ANSWERS).max(1);
        // It begins at the spot, or as much higher as it takes to end on the screen.
        let foot = at(spot.x, FOOT, 0.0);
        commands
            .spawn(hung(foot, Vec2::new(0.0, -1.0), AlignItems::Start))
            .insert(Node {
                position_type: PositionType::Absolute,
                min_height: px((spot.y - FOOT) / VIEW.y * SCREEN),
                ..column(AlignItems::Start, 0.0)
            })
            .with_children(|over| {
                over.spawn(panel(columns)).with_children(|panel| {
                    let colour = light(self.theme.clicks());
                    panel
                        .spawn(row(colour))
                        .with_children(|words| self.heading(words, Size::Title, title, detail));
                    self.answers(panel, answers, MOST_ANSWERS, usual);
                });
            });
    }

    /// A line for each answer, this many in a column. The first stands out if it is
    /// what the player will usually want.
    fn answers(
        &self,
        panel: &mut ChildSpawnerCommands,
        answers: &[(usize, &Shown)],
        most: usize,
        usual: bool,
    ) {
        panel.spawn((
            Node {
                height: px(1),
                margin: UiRect::vertical(px(3)),
                ..default()
            },
            BackgroundColor(SOFT.with_alpha(0.22)),
            Pickable::IGNORE,
        ));
        panel
            .spawn((Node::default(), Pickable::IGNORE))
            .with_children(|columns| {
                for (i, some) in answers.chunks(most).enumerate() {
                    let node = Node {
                        width: px(PANEL_WIDE),
                        ..column(AlignItems::Stretch, ROWS_APART)
                    };
                    columns
                        .spawn((node, Pickable::IGNORE))
                        .with_children(|column| {
                            for (j, (number, option)) in some.iter().enumerate() {
                                let first = i == 0 && j == 0;
                                self.answer(column, option, *number, usual && first);
                            }
                        });
                }
            });
    }

    fn answer(
        &self,
        parent: &mut ChildSpawnerCommands,
        option: &Shown,
        number: usize,
        usual: bool,
    ) {
        let l = self.letters;
        let accent = self.theme.accent();
        let (bar, behind) = if usual {
            // Dark enough for white words on any faction's colour.
            let behind = Color::from(accent).mix(&PANEL, 0.5);
            (light(accent), (behind, 0.95))
        } else {
            (SOFT.with_alpha(0.45), (PANEL, 0.0))
        };
        let pick = Pick::Option(number);
        self.lined(parent, row_node(), (bar, false), behind, pick, |inside| {
            inside
                .spawn(side_by_side(11.0, Node::default()))
                .with_children(|row| {
                    row.spawn(l.text(&option.label, Size::Words, INK));
                    row.spawn(at_the_end()).with_children(|end| {
                        l.costs(end, &option.costs, Size::Words, INK);
                    });
                });
            if !option.detail.is_empty() {
                inside.spawn(l.text(&option.detail, Size::Small, if usual { INK } else { SOFT }));
            }
        });
    }

    /// What else breaks the same subroutines, if anything does, to choose from.
    fn ways(
        &self,
        parent: &mut ChildSpawnerCommands,
        table: &Table,
        prompt: &Prompt,
        chosen: usize,
    ) {
        let breaks = prompt.options[chosen].breaks.as_deref();
        let same = prompt.ways().filter(|(_, other)| Some(*other) == breaks);
        let same: Vec<usize> = same.map(|(number, _)| number).collect();
        if same.len() < 2 {
            return;
        }
        let row = Node {
            flex_wrap: FlexWrap::Wrap,
            ..default()
        };
        parent.spawn((row, Pickable::IGNORE)).with_children(|row| {
            for number in same {
                let option = &prompt.options[number];
                let rig = table.scene.rig.iter();
                let with = rig.filter(|card| option.with.contains(&card.id));
                let names: Vec<&str> = with.map(|card| title(card.name)).collect();
                let name = if names.is_empty() {
                    "The ice itself".to_owned()
                } else {
                    names.join(" + ")
                };
                let (bar, _, words) = chosen_or(number == chosen, SOFT);
                let node = Node {
                    padding: UiRect::new(px(12), px(26), px(7), px(7)),
                    align_items: AlignItems::Center,
                    column_gap: px(7),
                    ..default()
                };
                let l = self.letters;
                let pick = Pick::Way(Some(number));
                self.lined(row, node, bar, (PANEL, 0.0), pick, |inside| {
                    inside.spawn(l.text(&name, Size::Words, words));
                    l.costs(inside, &option.costs, Size::Words, LIME);
                });
            }
        });
    }

    fn heading(&self, parent: &mut ChildSpawnerCommands, size: Size, title: &str, detail: &str) {
        for (words, size, colour) in [(title, size, INK), (detail, Size::Small, SOFT)] {
            if !words.is_empty() {
                parent.spawn(self.letters.text(words, size, colour));
            }
        }
    }
}

/// Clicking on it picks this.
pub fn picked_by(entity: &mut EntityCommands, pick: Pick) {
    if let Pick::Option(number) = pick {
        entity.insert(Picks(number));
    }
    entity.observe(
        move |click: On<PointerClick>, mut picks: MessageWriter<Pick>| {
            if click.button == PointerButton::Primary {
                picks.write(pick);
            }
        },
    );
}

pub fn column(across: AlignItems, gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        align_items: across,
        row_gap: px(gap),
        ..default()
    }
}

/// The shape of a line of text, with room for a bar of light at its left.
fn band_node() -> Node {
    Node {
        min_width: px(400),
        max_width: px(560),
        padding: UiRect::new(px(15), px(70), px(9), px(9)),
        border: UiRect::left(px(4)),
        ..column(AlignItems::Start, 1.0)
    }
}

/// One dark sheet behind everything there is to say and do about one thing, with
/// this many columns of answers. Each line in it has a bar of light at its left.
fn panel(columns: usize) -> impl Bundle {
    let stops = [(1.0, 0.0), (1.0, 80.0), (0.94, 100.0)];
    let stops = stops.map(|(dark, along)| ColorStop::percent(PANEL.with_alpha(dark), along));
    (
        Node {
            width: px(PANEL_WIDE * columns as f32),
            ..column(AlignItems::Stretch, ROWS_APART)
        },
        BackgroundGradient::from(LinearGradient::to_right(stops.into())),
        Pickable::IGNORE,
    )
}

/// How far apart the lines of a panel are.
const ROWS_APART: f32 = 3.0;

/// A line of a panel.
fn row_node() -> Node {
    Node {
        min_height: px(44),
        padding: UiRect::new(px(15), px(16), px(6), px(6)),
        border: UiRect::left(px(4)),
        justify_content: JustifyContent::Center,
        ..column(AlignItems::Stretch, 1.0)
    }
}

/// The same with a bar of this colour, for words that are not for picking.
fn row(colour: Color) -> impl Bundle {
    (row_node(), BorderColor::all(colour), Pickable::IGNORE)
}

/// What stands at the right end of a line.
fn at_the_end() -> impl Bundle {
    let node = Node {
        margin: UiRect::left(auto()),
        flex_shrink: 0.0,
        ..default()
    };
    side_by_side(6.0, node)
}

/// Dark behind the start of a line, so that it can be read over anything.
pub fn fading(colour: Color, dark: f32) -> BackgroundGradient {
    // With a third stop between them, a seam would show where its two halves meet.
    let stops = vec![
        ColorStop::percent(colour.with_alpha(dark), 0.0).with_hint(0.8),
        ColorStop::percent(colour.with_alpha(0.0), 94.0),
    ];
    BackgroundGradient::from(LinearGradient::to_right(stops))
}

/// How dark it usually is behind a line.
pub const BEHIND: f32 = 0.92;
/// Behind whatever is chosen, a little lighter than the rest.
const CHOSEN: Color = Color::srgb(0.13, 0.16, 0.25);

/// The bar and whether it is thick, what is behind it and the colour of the words,
/// for one of several things of which one is chosen. White is for what is chosen, wherever that is,
/// and lime only for what is pointed at.
pub fn chosen_or(chosen: bool, colour: Color) -> ((Color, bool), Color, Color) {
    if chosen {
        ((Color::WHITE, true), CHOSEN, INK)
    } else {
        ((colour.with_alpha(0.45), false), PANEL, SOFT)
    }
}

/// A line with a bar of this colour at its left, which lights up while it is
/// pointed at.
pub fn barred<'a>(
    parent: &'a mut ChildSpawnerCommands,
    node: Node,
    (colour, thick): (Color, bool),
    behind: (Color, f32),
) -> EntityCommands<'a> {
    let mut line = parent.spawn((
        Line::new(colour, behind),
        Hovered(false),
        Node {
            border: UiRect::left(px(if thick { 6 } else { 4 })),
            ..node
        },
        BorderColor::all(colour),
        fading(behind.0, behind.1),
    ));
    line.observe(pointed_at).observe(left_alone);
    line
}

/// The point of the first key at the right.
fn first_key(layout: &Layout) -> Vec3 {
    at(layout.key.x + 0.86, layout.key.y, 0.0)
}

/// Where the keys at the right go, one under the other.
pub fn key_column(layout: &Layout) -> impl Bundle + use<> {
    let top = first_key(layout) - Vec3::Z * 0.36;
    hung(top, Vec2::new(-1.0, 0.0), AlignItems::End)
}

/// Something whose corner or edge stays on a point of the table: `by` is how much
/// of its own size it is moved by.
pub fn hung(spot: Vec3, by: Vec2, across: AlignItems) -> impl Bundle {
    (
        Redrawn,
        Pin(spot),
        Node {
            position_type: PositionType::Absolute,
            ..column(across, 8.0)
        },
        UiTransform::from_translation(Val2::percent(by.x * 100.0, by.y * 100.0)),
        GlobalZIndex(8),
        Pickable::IGNORE,
    )
}

/// Everything that can be picked but is not on the table.
pub fn draw(commands: &mut Commands, table: &Table, busy: bool, pen: &mut Pen) {
    let prompt = table.scene.prompt.as_ref().filter(|_| !busy);
    let Some(prompt) = prompt else {
        keys(commands, table, None, &[], pen);
        return;
    };
    let layout = table.layout();
    let options = prompt.options.iter().enumerate();
    if let Some(card) = &table.menu {
        let uses: Vec<_> = options
            .filter(|(_, option)| option.card.as_ref() == Some(card))
            .collect();
        let (title, detail) = if uses.iter().all(|(_, option)| option.onto.is_some()) {
            ("Install it on which ice?", "Or click the ice itself.")
        } else if uses.iter().all(|(_, option)| option.at.is_some()) {
            ("Install it where?", "Or drag it there.")
        } else {
            ("Choose one", "")
        };
        pen.question(commands, layout.lines, title, detail, &uses, false);
        keys(commands, table, None, &[], pen);
        return;
    }
    let (mut going_on, mut lines): (Vec<_>, Vec<_>) = options
        // Servers are picked on the table, and ending the turn has its own key.
        .filter(|(_, option)| option.server.is_none() || prompt.kind == DecisionKind::Detour)
        .filter(|(_, option)| option.standing != Some(Standing::EndTurn))
        .partition(|(_, option)| option.goes_on);
    if table.picked_in_place() {
        if !matches!(prompt.kind, DecisionKind::Action | DecisionKind::EndTurn) {
            across_the_middle(commands, layout, prompt, pen);
        }
        keys(commands, table, None, &going_on, pen);
        return;
    }
    if let Some((run, _)) = faced(table) {
        let answers = about_ice(table, run, prompt);
        // Several are with what the ice does.
        let alone = if answers.len() > 1 { &[] } else { &answers[..] };
        keys(commands, table, None, &borrowed(alone), pen);
        return;
    }
    let laid = Grip::of(&table.scene) == Grip::Laid;
    if !laid && lines.is_empty() && table.show.is_none() && going_on.len() < 2 {
        keys(commands, table, Some(prompt), &going_on, pen);
    } else {
        // One question is asked in one place. A single way on keeps its key, so that
        // it is always where it was.
        if laid || going_on.len() > 1 {
            lines.append(&mut going_on);
            lines.sort_by_key(|(number, _)| *number);
        }
        pen.question(
            commands,
            // Beside the cards it is about.
            if laid { OPENING } else { layout.lines },
            &prompt.title,
            &prompt.detail,
            &lines,
            one_is_usual(prompt.kind),
        );
        keys(commands, table, None, &going_on, pen);
    }
}

/// Whether the first answer is what a player will usually want, as with doing
/// something or not. In a list of cards or of effects none is better than another.
fn one_is_usual(kind: DecisionKind) -> bool {
    matches!(
        kind,
        DecisionKind::Mulligan
            | DecisionKind::Window
            | DecisionKind::JackOut
            | DecisionKind::Pay
            | DecisionKind::TrashAccessed
            | DecisionKind::Steal
    )
}

/// The run and the ice, while some is being faced.
fn faced(table: &Table) -> Option<(&RunShown, &IceShown)> {
    let run = table.scene.run.as_ref().filter(|run| run.at_ice)?;
    Some((run, run.ice.as_ref()?))
}

fn borrowed(answers: &[(usize, Shown)]) -> Vec<(usize, &Shown)> {
    answers.iter().map(|(number, it)| (*number, it)).collect()
}

/// Everything that can be done about the ice being faced, by its number: how to
/// break it first, and going on without doing anything last.
fn about_ice(table: &Table, run: &RunShown, prompt: &Prompt) -> Vec<(usize, Shown)> {
    let best = table.way().map(|way| {
        let option = short(&prompt.options[way], &run.broken);
        (way, option)
    });
    let options = prompt.options.iter().enumerate();
    let others = options
        .filter(|(_, option)| option.goes_on || option.breaks.is_none())
        .map(|(number, option)| (number, option.clone()));
    let (going_on, others): (Vec<_>, Vec<_>) = others.partition(|(_, option)| option.goes_on);
    best.into_iter().chain(others).chain(going_on).collect()
}

/// A way to break ice with a short name. Which subroutines it means is marked on
/// those; `broken` is which of them already are.
fn short(option: &Shown, broken: &[bool]) -> Shown {
    let breaks = option.breaks.iter().flatten().zip(broken);
    let breaks = breaks.filter(|(breaks, broken)| **breaks && !**broken);
    let left = broken.iter().filter(|broken| !**broken).count();
    let label = match (breaks.count(), left) {
        (_, 1) if broken.len() == 1 => "Break it",
        (some, all) if some == all && all < broken.len() => "Break the rest",
        (2, 2) => "Break both",
        (some, all) if some == all => "Break all",
        // In words, since the price comes after it.
        (1, _) => "Break one",
        (2, _) => "Break two",
        (3, _) => "Break three",
        _ => "Break most",
    };
    Shown {
        label: label.to_owned(),
        ..option.clone()
    }
}

/// Asks about the cards on the table.
fn across_the_middle(commands: &mut Commands, layout: &Layout, prompt: &Prompt, pen: &Pen) {
    let detail = match prompt.kind {
        DecisionKind::Server | DecisionKind::NameServer => {
            format!("{} Pick one that is lit up.", prompt.detail)
        }
        _ => prompt.detail.clone(),
    };
    let stops = [(0.0, 0.0), (0.85, 28.0), (0.85, 72.0), (0.0, 100.0)];
    let stops = stops.map(|(dark, along)| ColorStop::percent(PANEL.with_alpha(dark), along));
    commands
        .spawn((
            hung(
                at(0.0, layout.net, 0.0),
                Vec2::splat(-0.5),
                AlignItems::Center,
            ),
            BackgroundGradient::from(LinearGradient::to_right(stops.into())),
        ))
        .insert(Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(190), px(8)),
            ..column(AlignItems::Center, 2.0)
        })
        .with_children(|band| pen.heading(band, Size::Title, &prompt.title, detail.trim()));
}

/// The keys at the right, one under the other, and what they are about under them.
/// While there are none, the one that ends the turn is there.
fn keys(
    commands: &mut Commands,
    table: &Table,
    about: Option<&Prompt>,
    options: &[(usize, &Shown)],
    pen: &mut Pen,
) {
    let scene = &table.scene;
    let mut ending = None;
    commands
        .spawn(key_column(table.layout()))
        .with_children(|column| {
            for (i, (number, option)) in options.iter().enumerate() {
                let look = if i == 0 { Look::Main } else { Look::Other };
                let pick = Some(Pick::Option(*number));
                pen.key(column, &option.label, &option.costs, look, pick);
                if !option.detail.is_empty() {
                    column
                        .spawn((
                            Node {
                                max_width: px(270),
                                margin: UiRect::new(px(0), px(14), px(-10), px(4)),
                                padding: UiRect::axes(px(10), px(4)),
                                border_radius: BorderRadius::all(px(7)),
                                ..default()
                            },
                            plate(),
                            Pickable::IGNORE,
                        ))
                        .with_child((
                            pen.letters.text(&option.detail, Size::Small, INK),
                            TextLayout::justify(Justify::Right),
                        ));
                }
            }
            if table.menu.is_some() {
                pen.key(column, "Cancel", &[], Look::Other, Some(Pick::CloseMenu));
            } else if options.is_empty()
                && scene.run.is_none()
                && Grip::of(scene) != Grip::Laid
                && !asks_for_something(table)
            {
                let number = Control::EndTurn.option(table);
                let (words, look) = match (scene.yours(), scene.you, number) {
                    (_, _, Some(_)) => ("End turn", Look::Main),
                    (true, _, None) => ("End turn", Look::Dark),
                    (false, Side::Runner, None) => ("Corp\u{2019}s turn", Look::Dark),
                    (false, Side::Corp, None) => ("Runner\u{2019}s turn", Look::Dark),
                };
                // Why it is dark.
                let left = scene.clicks_left();
                let left = if scene.yours() && number.is_none() && left > 0 {
                    format!("{} left", count(left as usize, "click"))
                } else {
                    String::new()
                };
                let pick = number.map(Pick::Option);
                ending = Some(pen.key_about(column, words, &left, &[], look, pick));
                if let Some(number) = table.standing(Standing::Purge) {
                    let costs = &table.options()[number].costs;
                    let pick = Some(Pick::Option(number));
                    pen.key(column, "Purge viruses", costs, Look::Other, pick);
                }
            }
            if scene.can_undo && scene.prompt.is_some() {
                pen.key(column, "Undo", &[], Look::Dark, Some(Pick::Undo));
            }
            if let Some(prompt) = about {
                let clear = Node {
                    margin: UiRect::right(px(14)),
                    ..default()
                };
                column
                    .spawn((clear, Pickable::IGNORE))
                    .with_children(|over| {
                        over.spawn(backed()).with_children(|over| {
                            pen.heading(over, Size::Title, &prompt.title, &prompt.detail)
                        });
                    });
            }
        });
    if let Some(key) = ending {
        commands.entity(key).insert(Control::EndTurn);
    }
}

/// Whether the player has to answer something before they can go on.
fn asks_for_something(table: &Table) -> bool {
    !matches!(
        table.asking(),
        None | Some(DecisionKind::Action | DecisionKind::EndTurn)
    )
}

/// Everything about the ice being faced, beside it.
#[derive(Component)]
pub struct ByIce;

/// One of its subroutines.
#[derive(Component)]
pub struct Subroutine {
    number: usize,
    broken: bool,
}

/// The name and strength of the ice being faced, what it does, and what the player
/// can do about it. Clicking a subroutine that can be broken marks it to be, or no
/// longer.
pub fn ice(commands: &mut Commands, table: &Table, busy: bool, art: &CardArt, pen: &Pen) {
    let Some((run, ice)) = faced(table) else {
        return;
    };
    let l = pen.letters;
    let prompt = table.scene.prompt.as_ref().filter(|_| !busy);
    let asked = prompt.filter(|_| table.menu.is_none() && !table.picked_in_place());
    let answers = asked.map_or_else(Vec::new, |prompt| about_ice(table, run, prompt));
    // A single way on is where it always is.
    let answers = borrowed(if answers.len() > 1 { &answers } else { &[] });
    let colour = light(art.glow_of(ice.name));
    commands
        .spawn((
            hung(Vec3::ZERO, Vec2::ZERO, AlignItems::Start),
            ByIce,
            Visibility::Hidden,
        ))
        .remove::<Pin>()
        .with_children(|beside| {
            beside.spawn(panel(1)).with_children(|panel| {
                panel.spawn(row(colour)).with_children(|name| {
                    name.spawn(l.text(ice.title, Size::Title, INK));
                    let about = format!("{}, strength {}", ice.kind, ice.strength);
                    name.spawn(l.text(&about, Size::Small, colour));
                });
                for (number, says) in ice.subroutines.iter().enumerate() {
                    let broken = run.broken.get(number) == Some(&true);
                    let breaking = prompt.map(|prompt| (prompt, table.marked()));
                    subroutine(panel, number, says, broken, breaking, colour, l);
                }
                let Some(prompt) = asked.filter(|_| !answers.is_empty()) else {
                    return;
                };
                if let Some(way) = table.way() {
                    pen.ways(panel, table, prompt, way);
                } else {
                    // The first answer may already say it.
                    let first = &answers[0].1.label;
                    let said = prompt.title.strip_suffix('?') == Some(first);
                    let title = if said { "" } else { &prompt.title };
                    if !(title.is_empty() && prompt.detail.is_empty()) {
                        panel.spawn(row(Color::NONE)).with_children(|words| {
                            pen.heading(words, Size::Strong, title, &prompt.detail);
                        });
                    }
                }
                pen.answers(panel, &answers, answers.len(), one_is_usual(prompt.kind));
            });
        });
}

/// One thing the ice does. While the player can break some of it, `breaking` is what
/// they are asked and the way they have marked.
fn subroutine(
    panel: &mut ChildSpawnerCommands,
    number: usize,
    (main, more): &(String, String),
    broken: bool,
    breaking: Option<(&Prompt, Option<usize>)>,
    colour: Color,
    l: &Letters,
) {
    let marked = breaking.and_then(|(prompt, way)| prompt.options[way?].breaks.as_deref());
    let breaks = marked.is_some_and(|marked| marked[number]);
    let other = breaking
        .filter(|_| !broken)
        .and_then(|(prompt, way)| Some((prompt, prompt.way_changing(way, number)?)));
    let mut line = panel.spawn((
        Subroutine { number, broken },
        row_node(),
        BorderColor::all(if broken { SOFT.with_alpha(0.2) } else { colour }),
        fading(PANEL, 0.0),
        Visibility::Inherited,
        Pickable::IGNORE,
    ));
    if let Some((_, other)) = other {
        line.insert((Pickable::default(), Hovered(false)))
            .observe(pointed_at)
            .observe(left_alone);
        picked_by(&mut line, Pick::Way(other));
    }
    let (ink, soft) = if broken {
        (SOFT.with_alpha(0.4), SOFT.with_alpha(0.4))
    } else {
        (INK, SOFT)
    };
    line.with_children(|line| {
        line.spawn(side_by_side(11.0, Node::default()))
            .with_children(|row| {
                row.spawn(l.subroutine());
                row.spawn(l.text(main, Size::Words, ink));
                row.spawn(at_the_end()).with_children(|end| match other {
                    _ if broken => {
                        end.spawn(l.text("Broken", Size::Small, soft));
                    }
                    _ if breaks => {
                        end.spawn(l.text("Breaks", Size::Small, LIME));
                    }
                    _ if marked.is_some() => {
                        end.spawn(l.text("Fires", Size::Small, RED));
                    }
                    // What clicking it would mark.
                    Some((prompt, Some(other))) => {
                        end.spawn(l.text("Break", Size::Small, SOFT));
                        l.costs(end, &prompt.options[other].costs, Size::Small, SOFT);
                    }
                    _ => {}
                });
            });
        if !more.is_empty() {
            line.spawn(l.text(more, Size::Small, soft));
        }
    });
}

/// Keeps the panel beside the ice it is about for as long as that is thrown up, and
/// hides a subroutine from when it shatters until it is known to be broken.
pub fn follow_ice(
    camera: Single<(&Camera, &GlobalTransform)>,
    scale: Res<UiScale>,
    bars: Query<&Bar>,
    holograms: Query<&GlobalTransform, With<Hologram>>,
    mut panels: Query<(&mut Node, &mut Visibility), With<ByIce>>,
    mut lines: Query<(&Subroutine, &mut Visibility), Without<ByIce>>,
) {
    let (camera, view) = *camera;
    let ice = holograms.iter().next();
    let spot = ice.map(|place| {
        let top = -0.02 - ICE_HEIGHT / 2.0;
        place.transform_point(Vec3::new(BESIDE, 0.0, top))
    });
    let spot = spot.and_then(|spot| camera.world_to_viewport(view, spot).ok());
    for (mut node, mut visible) in &mut panels {
        visible.set_if_neq(seen(spot.is_some()));
        if let Some(spot) = spot {
            node.left = px(spot.x / scale.0);
            node.top = px(spot.y / scale.0);
        }
    }
    for (line, mut visible) in &mut lines {
        let stands = bars.iter().any(|bar| bar.number == line.number);
        visible.set_if_neq(seen(stands || line.broken));
    }
}

/// Finds which option is being pointed at: a line, a key, or an icebreaker that
/// would be used for it.
pub fn aim(
    table: Res<Table>,
    playback: Res<Playback>,
    options: Query<(&Picks, &Hovered)>,
    cards: Query<(&Card, &Hovered)>,
    mut preview: ResMut<Preview>,
) {
    let picked = options.iter().find(|(_, hovered)| hovered.0);
    let with = || {
        let mut cards = cards.iter().filter(|(_, hovered)| hovered.0);
        cards.find_map(|(card, _)| table.breaks_with(&card.place.key))
    };
    let number = picked.map(|(picks, _)| picks.0).or_else(with);
    preview.set_if_neq(Preview(number.filter(|_| !playback.busy())));
}

/// Lights the line or key being pointed at.
pub fn light_up(
    theme: Res<Theme>,
    preview: Res<Preview>,
    mut lines: Query<(
        &mut Line,
        &Hovered,
        Option<&Picks>,
        &mut BorderColor,
        &mut BackgroundGradient,
    )>,
    mut keys: Query<(&mut Key, &Hovered, Option<&Picks>, &MaterialNode<Face>)>,
    mut faces: ResMut<Assets<Face>>,
) {
    for (mut line, hovered, picks, mut bar, mut behind) in &mut lines {
        let lit = hovered.0 || picks.is_some_and(|picks| preview.0 == Some(picks.0));
        if line.lit != lit {
            line.lit = lit;
            *bar = BorderColor::all(if lit { LIME } else { line.colour });
            *behind = if lit {
                fading(POINTED, 0.96)
            } else {
                fading(line.behind.0, line.behind.1)
            };
        }
    }
    for (mut key, hovered, picks, face) in &mut keys {
        let lit = hovered.0 || picks.is_some_and(|picks| preview.0 == Some(picks.0));
        if key.lit != lit
            && let Some(mut face) = faces.get_mut(&face.0)
        {
            key.lit = lit;
            face.colours = key.look.colours(&theme, lit, key.cut);
        }
    }
}

/// The lime of anything that is pointed at, dark enough to read on.
const POINTED: Color = Color::srgb(0.20, 0.31, 0.04);
/// Behind a subroutine that is taking effect.
const FIRING: Color = Color::srgb(0.75, 0.05, 0.14);

/// Colours the subroutines: those the option being pointed at would break, and
/// those taking effect.
pub fn light_subroutines(
    time: Res<Time>,
    table: Res<Table>,
    preview: Res<Preview>,
    mut bars: Query<&mut Bar>,
    mut words: Query<(
        &Subroutine,
        Option<&Hovered>,
        &mut BorderColor,
        &mut BackgroundGradient,
    )>,
) {
    let number = preview.0.or(table.marked());
    let option = number.and_then(|number| table.options().get(number));
    let breaks = option.and_then(|option| option.breaks.as_ref());
    for mut bar in &mut bars {
        bar.flash = (bar.flash - time.delta_secs() * 0.8).max(0.0);
        let found = words
            .iter_mut()
            .find(|(line, ..)| line.number == bar.number && !line.broken);
        let Some((_, hovered, mut edge, mut behind)) = found else {
            continue;
        };
        let broken = breaks.is_some_and(|breaks| breaks.get(bar.number) == Some(&true));
        let (line, dark) = match () {
            () if bar.flash > 0.0 => (
                Color::srgb(1.0, 0.82, 0.66),
                (PANEL.mix(&FIRING, bar.flash.sqrt()), 0.94),
            ),
            () if broken => (LIME, (POINTED, 0.94)),
            () => (light(bar.colour), (PANEL, 0.0)),
        };
        let pointed = hovered.is_some_and(|hovered| hovered.0);
        edge.set_if_neq(BorderColor::all(if pointed { Color::WHITE } else { line }));
        behind.set_if_neq(fading(dark.0, dark.1));
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::backend::HitData;
    use bevy::picking::pointer::{Location, PointerId};

    use super::*;

    #[test]
    fn a_way_to_break_counts_only_what_still_stands() {
        let named = |breaks: [bool; 4], broken: [bool; 4]| {
            let way = Shown {
                breaks: Some(breaks.to_vec()),
                ..Shown::default()
            };
            short(&way, &broken).label
        };
        // A way also says what was broken before.
        let one_broken = [true, false, false, false];
        assert_eq!(named([true; 4], one_broken), "Break the rest");
        assert_eq!(named([true, true, true, false], one_broken), "Break two");
        assert_eq!(named([true, true, false, false], one_broken), "Break one");
        assert_eq!(named([true; 4], [false; 4]), "Break all");
    }

    #[test]
    fn only_the_first_button_picks() {
        let mut app = App::new();
        app.add_message::<Pick>();
        let key = app.world_mut().spawn_empty().id();
        picked_by(&mut app.world_mut().commands().entity(key), Pick::Option(0));
        app.world_mut().flush();
        let mut picked = |button| {
            let location = Location {
                target: NormalizedRenderTarget::None {
                    width: 1,
                    height: 1,
                },
                position: Vec2::ZERO,
            };
            app.world_mut().trigger(PointerClick {
                entity: key,
                pointer: Pointer::new(PointerId::Mouse, location),
                button,
                hit: HitData::new(key, 0.0, None, None),
                duration: std::time::Duration::ZERO,
                count: 1,
            });
            let mut picks = app.world_mut().resource_mut::<Messages<Pick>>();
            picks.drain().count()
        };
        assert_eq!(picked(PointerButton::Secondary), 0);
        assert_eq!(picked(PointerButton::Middle), 0);
        assert_eq!(picked(PointerButton::Primary), 1);
    }
}
