//! Says whose turn begins, across the middle of the table.

use bevy::prelude::*;
use icebreach_engine::Side;
use icebreach_play::show::{BeatKind, title};

use crate::game::{Happened, Table};
use crate::hud::{Letters, PANEL, SOFT, Size};
use crate::table::slowing;
use crate::theme::Theme;

/// How many seconds a banner stays.
const STAYS: f32 = 1.8;

/// A band across the screen, and how many seconds ago it began to open.
#[derive(Component, Default)]
pub struct Banner(f32);

/// What is on a banner, and which side it slides in from.
#[derive(Component)]
pub struct Slides(f32);

pub fn announce(
    mut commands: Commands,
    mut happened: MessageReader<Happened>,
    table: Res<Table>,
    theme: Res<Theme>,
    letters: Res<Letters>,
    old: Query<Entity, With<Banner>>,
) {
    let Some(runner) = happened
        .read()
        .filter(|Happened(beat)| beat.kind == BeatKind::Turn)
        .last()
        .map(|Happened(beat)| beat.runner)
    else {
        return;
    };
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let (whose, who, colour, from) = if runner {
        let name = title(table.scene.identity);
        ("RUNNER\u{2019}S TURN", name, theme.runner.accent, -1.0)
    } else {
        let name = title(table.scene.board.identity);
        ("CORP\u{2019}S TURN", name, theme.corp.accent, 1.0)
    };
    let whose = if runner == (table.you() == Side::Runner) {
        "YOUR TURN"
    } else {
        whose
    };
    let brightest = colour.red.max(colour.green).max(colour.blue);
    let colour = Color::from(colour * (1.0 / brightest));
    let across = |middle: Color| {
        let ends = middle.with_alpha(0.0);
        let stops = [(ends, 0.0), (middle, 28.0), (middle, 72.0), (ends, 100.0)];
        let stops = stops.map(|(colour, along)| ColorStop::percent(colour, along));
        BackgroundGradient::from(LinearGradient::to_right(stops.into()))
    };
    let line = || {
        (
            Node {
                width: percent(100),
                height: px(3),
                ..default()
            },
            across(colour),
            Pickable::IGNORE,
        )
    };
    commands
        .spawn((
            Banner::default(),
            Node {
                position_type: PositionType::Absolute,
                top: percent(39),
                width: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            },
            across(PANEL),
            UiTransform::from_scale(Vec2::new(1.0, 0.0)),
            GlobalZIndex(12),
            Pickable::IGNORE,
        ))
        .with_children(|band| {
            band.spawn(line());
            band.spawn((
                Slides(from),
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    padding: UiRect::vertical(px(20)),
                    ..default()
                },
                UiTransform::default(),
                Pickable::IGNORE,
            ))
            .with_children(|words| {
                words.spawn(letters.text(whose, Size::Headline, colour));
                words.spawn(letters.text(who, Size::Strong, SOFT));
            });
            band.spawn(line());
        });
}

/// Opens each banner, lets its words drift by, and closes it again.
pub fn unfold(
    mut commands: Commands,
    time: Res<Time>,
    mut banners: Query<(Entity, &mut Banner, &mut UiTransform), Without<Slides>>,
    mut words: Query<(&Slides, &mut UiTransform)>,
) {
    for (entity, mut banner, mut band) in &mut banners {
        banner.0 += time.delta_secs().min(0.1);
        if banner.0 >= STAYS {
            commands.entity(entity).despawn();
            continue;
        }
        band.scale.y = open(banner.0);
        for (side, mut words) in &mut words {
            words.translation.x = px(side.0 * drift(banner.0));
        }
    }
}

/// How far open a banner is after this many seconds, from 0 to 1.
fn open(after: f32) -> f32 {
    let opening = (after / 0.22).clamp(0.0, 1.0);
    let closing = ((STAYS - after) / 0.25).clamp(0.0, 1.0);
    slowing(opening.min(closing))
}

/// How far from the middle its words are: they rush in, and then hardly move.
fn drift(after: f32) -> f32 {
    420.0 * (-after * 9.0).exp() + 26.0 * (1.0 - 2.0 * after / STAYS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_banner_opens_stays_and_closes() {
        assert_eq!((open(0.0), open(STAYS)), (0.0, 0.0));
        assert!([0.3, 0.9, 1.5].map(open).iter().all(|open| *open == 1.0));
        assert!(drift(0.0) > 400.0 && drift(0.6).abs() < 20.0);
    }
}
