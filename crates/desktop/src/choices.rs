//! Everything that can be picked without pointing at the table itself, always in
//! the same two shapes. Things to choose between are lines of text with a bar of
//! light at their left, beside whatever they are about. Going on, stopping and
//! declining are keys, where the key that ends the turn is.

use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::{MaterialNode, UiMaterial, UiMaterialPlugin};
use icebreach_engine::{DecisionKind, Side};
use icebreach_play::show::{Prompt, RunShown, Shown, Standing, title};

use crate::cards::{Card, Hovered, left_alone, pointed_at};
use crate::counters::{Control, control_with};
use crate::game::{Go, Pick, Playback, Preview, Table};
use crate::hud::{INK, LIME, Letters, PANEL, Pin, RED, Redrawn, SOFT, Size, backed, light, plate};
use crate::layout::{Grip, Layout};
use crate::run::{BESIDE, Bar, HEIGHT as ICE_HEIGHT, Hologram, bar_z};
use crate::table::{TEAL, at, seen};
use crate::theme::Theme;

/// More answers than this stand in several columns.
const MOST_ANSWERS: usize = 4;
/// How wide each is.
const ANSWER: f32 = 390.0;
/// About how many letters of what is said about one fit on a line.
const DETAIL: usize = 46;
/// How much of its node's height a key fills. The rest is for its glow.
const FILLED: f32 = 0.70;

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
    Straight,
}

impl Cut {
    fn number(self) -> f32 {
        match self {
            Self::Pointed => 0.0,
            Self::ToTheRight => 1.0,
            Self::Straight => 2.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// What the player will usually want.
    Main,
    /// Something else they could do.
    Other,
    /// Being rid of something bad.
    Warning,
    /// A warning that nothing can be done about now.
    Warned,
    /// Something of this colour that is not for pressing.
    Plain(LinearRgba),
    /// It can't be pressed now.
    Dark,
}

impl Look {
    fn colours(self, theme: &Theme, lit: bool, cut: Cut) -> Colours {
        let (colour, glow) = match self {
            Self::Main => (theme.accent(), 0.5),
            Self::Other => (LinearRgba::rgb(0.075, 0.06, 0.62), 0.22),
            Self::Warning => (LinearRgba::rgb(1.0, 0.42, 0.02), 0.3),
            Self::Warned => (LinearRgba::rgb(0.78, 0.30, 0.01), 0.0),
            Self::Plain(colour) => (colour, 0.0),
            Self::Dark => (LinearRgba::rgb(0.012, 0.008, 0.03), 0.0),
        };
        let (up, glow) = match (self, lit) {
            (Self::Dark | Self::Warned | Self::Plain(_), _) => (0.0, glow),
            (_, true) => (0.16, glow + 0.35),
            (_, false) => (0.035, glow),
        };
        let top = colour.mix(&LinearRgba::WHITE, up);
        let bottom = colour
            * if lit || matches!(self, Self::Warning | Self::Warned) {
                0.62
            } else {
                0.36
            };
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
    /// What is behind it while it is not.
    behind: Color,
    lit: bool,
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
        costs: &[(u32, &str)],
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
        key.with_children(|inside| {
            inside.spawn(self.letters.text(words, size, colour));
            self.letters.costs(inside, costs, size, colour);
        })
        .observe(pointed_at)
        .observe(left_alone);
        if let Some(pick) = pick {
            picked_by(&mut key, pick);
        }
        key.id()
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

    /// A small key for one of several things of which one is chosen.
    pub fn one_of(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        words: &str,
        chosen: bool,
        pick: Pick,
    ) {
        let (look, colour) = if chosen {
            (Look::Plain(TEAL * 0.35), Color::WHITE)
        } else {
            (Look::Dark, SOFT)
        };
        let size = Vec2::new(150.0, 46.0);
        let key = self.around(parent, look, Cut::Pointed, size, |inside, l| {
            inside.spawn(l.text(words, Size::Words, colour));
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
        let glow = size.y * (1.0 / FILLED - 1.0) / 2.0;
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
        let colour = light(self.theme.clicks());
        let mut line = parent.spawn((
            Line {
                colour,
                behind: PANEL,
                lit: false,
            },
            Hovered(false),
            band_node(9.0),
            BorderColor::all(colour),
            fading(PANEL, 0.92),
        ));
        line.with_children(inside)
            .observe(pointed_at)
            .observe(left_alone);
        picked_by(&mut line, pick);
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
        let (bar, words) = if chosen {
            (Color::WHITE, INK)
        } else {
            let colour = light(self.theme.clicks());
            (colour.with_alpha(0.45), SOFT)
        };
        self.label(parent, name, (bar, chosen), words, wide, pick)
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
        self.label(parent, name, (bar, there), words, wide, pick)
    }

    fn label(
        &self,
        parent: &mut ChildSpawnerCommands,
        name: &str,
        (colour, thick): (Color, bool),
        words: Color,
        wide: f32,
        pick: Pick,
    ) -> Entity {
        let node = Node {
            width: px(wide),
            padding: UiRect::axes(px(12), px(8)),
            ..default()
        };
        self.entry(parent, node, (colour, thick), PANEL, pick, |inside| {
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
        let mut line = parent.spawn((
            Line {
                colour,
                behind,
                lit: false,
            },
            Hovered(false),
            Node {
                border: UiRect::left(px(if thick { 6 } else { 4 })),
                ..node
            },
            BorderColor::all(colour),
            fading(behind, 0.92),
        ));
        line.with_children(inside)
            .observe(pointed_at)
            .observe(left_alone);
        picked_by(&mut line, pick);
        line.id()
    }

    /// What the choice is about, over a key for each answer. The first is what the
    /// player will usually want.
    fn answers(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        title: &str,
        detail: &str,
        answers: &[(usize, &Shown)],
    ) {
        if !(title.is_empty() && detail.is_empty()) {
            let words = Node {
                max_width: px(ANSWER),
                ..column(AlignItems::Start, 0.0)
            };
            parent.spawn(backed()).with_children(|over| {
                over.spawn((words, Pickable::IGNORE))
                    .with_children(|words| self.heading(words, title, detail));
            });
        }
        let columns = Node {
            column_gap: px(14),
            ..default()
        };
        parent
            .spawn((columns, Pickable::IGNORE))
            .with_children(|columns| {
                for (i, some) in answers.chunks(MOST_ANSWERS).enumerate() {
                    columns
                        .spawn((column(AlignItems::Start, 7.0), Pickable::IGNORE))
                        .with_children(|column| {
                            for (j, (number, option)) in some.iter().enumerate() {
                                let first = i == 0 && j == 0;
                                let look = if first { Look::Main } else { Look::Other };
                                self.answer(column, option, *number, look);
                            }
                        });
                }
            });
    }

    fn answer(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        option: &Shown,
        number: usize,
        look: Look,
    ) {
        let lines = option.detail.chars().count().div_ceil(DETAIL);
        let size = Vec2::new(ANSWER, 46.0 + 19.0 * lines as f32);
        let key = self.around(parent, look, Cut::ToTheRight, size, |inside, l| {
            let words = Node {
                width: percent(100),
                padding: UiRect::new(px(18), px(34), px(0), px(0)),
                ..column(AlignItems::Start, 0.0)
            };
            inside
                .spawn((words, Pickable::IGNORE))
                .with_children(|words| {
                    let row = Node {
                        align_items: AlignItems::Center,
                        column_gap: px(7),
                        ..default()
                    };
                    words.spawn((row, Pickable::IGNORE)).with_children(|row| {
                        row.spawn(l.text(&option.label, Size::Words, Color::WHITE));
                        l.costs(row, &option.costs, Size::Words, Color::WHITE);
                    });
                    if !option.detail.is_empty() {
                        words.spawn(l.text(&option.detail, Size::Small, INK));
                    }
                });
        });
        can_be_picked(parent, key, Pick::Option(number));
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
            column_gap: px(8),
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
                let (bar, words) = if number == chosen {
                    ((LIME, true), INK)
                } else {
                    ((SOFT.with_alpha(0.45), false), SOFT)
                };
                let node = Node {
                    padding: UiRect::new(px(12), px(26), px(7), px(7)),
                    align_items: AlignItems::Center,
                    column_gap: px(7),
                    ..default()
                };
                let l = self.letters;
                self.entry(row, node, bar, PANEL, Pick::Way(Some(number)), |inside| {
                    inside.spawn(l.text(&name, Size::Words, words));
                    l.costs(inside, &option.costs, Size::Words, LIME);
                });
            }
        });
    }

    fn heading(&self, parent: &mut ChildSpawnerCommands, title: &str, detail: &str) {
        for (words, size, colour) in [(title, Size::Title, INK), (detail, Size::Small, SOFT)] {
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
fn band_node(above: f32) -> Node {
    Node {
        min_width: px(400),
        max_width: px(560),
        padding: UiRect::new(px(15), px(70), px(above), px(above)),
        border: UiRect::left(px(4)),
        ..column(AlignItems::Start, 1.0)
    }
}

/// Dark behind the start of a line, so that it can be read over anything.
pub fn fading(colour: Color, dark: f32) -> BackgroundGradient {
    let stops = [(dark, 0.0), (dark * 0.88, 50.0), (0.0, 94.0)];
    let stops = stops.map(|(dark, along)| ColorStop::percent(colour.with_alpha(dark), along));
    BackgroundGradient::from(LinearGradient::to_right(stops.into()))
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
    let lines_at = at(layout.lines.x, layout.lines.y, 0.0);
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
        commands
            .spawn(hung(lines_at, Vec2::ZERO, AlignItems::Start))
            .with_children(|list| pen.answers(list, title, detail, &uses));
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
            across_the_middle(commands, layout.net, prompt, pen);
        }
        keys(commands, table, None, &going_on, pen);
        return;
    }
    let run = table.scene.run.as_ref();
    let facing = run
        .filter(|run| run.at_ice)
        .and_then(|run| run.ice.as_ref());
    if let Some(ice) = facing {
        let best = table.way();
        let whole = run.map_or(&[][..], |run| &run.broken);
        let breaking = best.map(|way| (way, short(&prompt.options[way], whole)));
        let others = lines.iter().filter(|(_, option)| option.breaks.is_none());
        let answers = breaking.iter().map(|(way, option)| (*way, option));
        // Going on without doing anything comes last.
        let answers: Vec<_> = answers.chain(others.copied()).chain(going_on).collect();
        // All there is to do about it is under what it does. A single way on is
        // where it always is.
        let asked = answers.len() > 1;
        if asked {
            commands
                .spawn((
                    hung(Vec3::ZERO, Vec2::ZERO, AlignItems::Start),
                    Beside::Below(ice.subroutines.len()),
                    Visibility::Hidden,
                ))
                .remove::<Pin>()
                .with_children(|list| {
                    if let Some(way) = best {
                        pen.ways(list, table, prompt, way);
                        pen.answers(list, "", "", &answers);
                    } else {
                        pen.answers(list, &prompt.title, &prompt.detail, &answers);
                    }
                });
        }
        keys(
            commands,
            table,
            None,
            if asked { &[] } else { &answers },
            pen,
        );
    } else if Grip::of(&table.scene) == Grip::Laid {
        // Over the cards it is about.
        across_the_middle(commands, 1.15, prompt, pen);
        keys(commands, table, None, &going_on, pen);
    } else if lines.is_empty() && table.show.is_none() && going_on.len() < 2 {
        keys(commands, table, Some(prompt), &going_on, pen);
    } else {
        // One question is asked in one place. A single way on keeps its key, so that
        // it is always where it was.
        if going_on.len() > 1 {
            lines.append(&mut going_on);
        }
        commands
            .spawn(hung(lines_at, Vec2::ZERO, AlignItems::Start))
            .with_children(|list| pen.answers(list, &prompt.title, &prompt.detail, &lines));
        keys(commands, table, None, &going_on, pen);
    }
}

/// A way to break ice with a short name. Which subroutines it means is marked on
/// those; `broken` is which of them already are.
fn short(option: &Shown, broken: &[bool]) -> Shown {
    let breaks = option.breaks.iter().flatten().filter(|breaks| **breaks);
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
fn across_the_middle(commands: &mut Commands, y: f32, prompt: &Prompt, pen: &Pen) {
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
            hung(at(0.0, y, 0.0), Vec2::splat(-0.5), AlignItems::Center),
            BackgroundGradient::from(LinearGradient::to_right(stops.into())),
        ))
        .insert(Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(190), px(8)),
            ..column(AlignItems::Center, 2.0)
        })
        .with_children(|band| pen.heading(band, &prompt.title, detail.trim()));
}

/// The keys at the right, one under the other, and what they are about over them.
/// While there are none, the one that ends the turn is there.
fn keys(
    commands: &mut Commands,
    table: &Table,
    about: Option<&Prompt>,
    options: &[(usize, &Shown)],
    pen: &mut Pen,
) {
    if let Some(prompt) = about {
        let end = first_key(table.layout());
        commands
            .spawn(hung(
                end + Vec3::new(-0.16, 0.0, -0.78),
                Vec2::splat(-1.0),
                AlignItems::End,
            ))
            .with_children(|over| {
                over.spawn(backed())
                    .with_children(|over| pen.heading(over, &prompt.title, &prompt.detail));
            });
    }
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
                ending = Some(pen.key(column, words, &[], look, number.map(Pick::Option)));
                if let Some(number) = table.standing(Standing::Purge) {
                    let costs = &table.options()[number].costs;
                    let pick = Some(Pick::Option(number));
                    pen.key(column, "Purge viruses", costs, Look::Other, pick);
                }
            }
            if scene.can_undo && scene.prompt.is_some() {
                pen.key(column, "Undo", &[], Look::Dark, Some(Pick::Undo));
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

/// What words stand beside, on the ice being faced.
#[derive(Component)]
pub enum Beside {
    Name,
    Subroutine(usize),
    /// Under that many subroutines.
    Below(usize),
}

/// The name and strength of the ice being faced, and what it does. While the
/// player can break it, `breaking` is what they are asked and the way they have
/// marked: clicking a subroutine marks it to be broken, or no longer.
pub fn ice(
    commands: &mut Commands,
    run: &RunShown,
    breaking: Option<(&Prompt, Option<usize>)>,
    colour: LinearRgba,
    l: &Letters,
) {
    let Some(ice) = run.ice.as_ref().filter(|_| run.at_ice) else {
        return;
    };
    let words = |beside| {
        (
            Redrawn,
            beside,
            UiTransform::from_translation(Val2::percent(0.0, -50.0)),
            Pickable::IGNORE,
            Visibility::Hidden,
        )
    };
    let colour = light(colour);
    commands
        .spawn((
            words(Beside::Name),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::new(px(19), px(90), px(5), px(7)),
                ..column(AlignItems::Start, 0.0)
            },
            fading(PANEL, 0.92),
        ))
        .with_children(|name| {
            name.spawn(l.text(ice.title, Size::Title, INK));
            let about = format!("{}, strength {}", ice.kind, ice.strength);
            name.spawn(l.text(&about, Size::Small, colour));
        });
    let marked = breaking.and_then(|(prompt, way)| prompt.options[way?].breaks.as_deref());
    for (number, (main, more)) in ice.subroutines.iter().enumerate() {
        let breaks = marked.is_some_and(|marked| marked[number]);
        let other = breaking.and_then(|(prompt, way)| {
            let other = prompt.way_changing(way, number);
            (other != way).then_some((prompt, other))
        });
        let mut node = band_node(if more.is_empty() { 9.0 } else { 4.0 });
        node.position_type = PositionType::Absolute;
        node.max_width = px(660);
        let mut line = commands.spawn((
            words(Beside::Subroutine(number)),
            node,
            BorderColor::all(colour),
            fading(PANEL, 0.92),
            GlobalZIndex(7),
        ));
        if let Some((_, other)) = other {
            line.insert((Pickable::default(), Hovered(false)))
                .observe(pointed_at)
                .observe(left_alone);
            picked_by(&mut line, Pick::Way(other));
        }
        line.with_children(|line| {
            line.spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(11),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|row| {
                row.spawn(l.subroutine());
                row.spawn(l.text(main, Size::Words, INK));
                match other {
                    _ if breaks => {
                        row.spawn(l.text("Breaks", Size::Small, LIME));
                    }
                    _ if marked.is_some() => {
                        row.spawn(l.text("Fires", Size::Small, RED));
                    }
                    // What clicking it would mark.
                    Some((prompt, Some(other))) => {
                        row.spawn(l.text("Break", Size::Small, SOFT));
                        l.costs(row, &prompt.options[other].costs, Size::Small, SOFT);
                    }
                    _ => {}
                }
            });
            if !more.is_empty() {
                line.spawn(l.text(more, Size::Small, SOFT));
            }
        });
    }
}

/// Keeps words beside the ice they are about for as long as it is thrown up, and
/// each subroutine's for as long as it stands.
pub fn follow_ice(
    camera: Single<(&Camera, &GlobalTransform)>,
    scale: Res<UiScale>,
    bars: Query<(&Bar, &GlobalTransform)>,
    holograms: Query<&GlobalTransform, With<Hologram>>,
    mut words: Query<(&Beside, &mut Node, &mut Visibility)>,
) {
    let (camera, view) = *camera;
    let ice = holograms.iter().next();
    let on_ice = |z: f32| ice.map(|place| place.transform_point(Vec3::new(BESIDE, 0.0, z)));
    for (beside, mut node, mut visible) in &mut words {
        let spot = match beside {
            Beside::Name => on_ice(0.24 - ICE_HEIGHT / 2.0),
            Beside::Subroutine(number) => bars
                .iter()
                .find(|(bar, _)| bar.number == *number)
                .map(|(_, place)| place.translation()),
            Beside::Below(count) => on_ice(bar_z(*count) - 0.12),
        };
        let spot = spot.and_then(|spot| camera.world_to_viewport(view, spot).ok());
        visible.set_if_neq(seen(spot.is_some()));
        if let Some(spot) = spot {
            node.left = px(spot.x / scale.0);
            node.top = px(spot.y / scale.0);
        }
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
                fading(line.behind, 0.92)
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
        &Beside,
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
            .find(|(beside, ..)| matches!(beside, Beside::Subroutine(n) if *n == bar.number));
        let Some((_, hovered, mut edge, mut behind)) = found else {
            continue;
        };
        let broken = breaks.is_some_and(|breaks| breaks.get(bar.number) == Some(&true));
        let (line, dark) = match () {
            () if bar.flash > 0.0 => (
                Color::srgb(1.0, 0.82, 0.66),
                PANEL.mix(&FIRING, bar.flash.sqrt()),
            ),
            () if broken => (LIME, POINTED),
            () => (light(bar.colour), PANEL),
        };
        let pointed = hovered.is_some_and(|hovered| hovered.0);
        edge.set_if_neq(BorderColor::all(if pointed { Color::WHITE } else { line }));
        behind.set_if_neq(fading(dark, 0.94));
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::backend::HitData;
    use bevy::picking::pointer::{Location, PointerId};

    use super::*;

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
