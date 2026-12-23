//! Elevation. So far, only what the damage rules need to be played for real.

use crate::Cost::LoseClicks as LosingClicks;
use crate::Effect::{Break, CoreDamage, TrashProgram};
use crate::{CardDef, CardType, IceKind, Side};

pub(super) fn cards() -> Vec<CardDef> {
    let sentry = CardType::Ice {
        kind: IceKind::Sentry,
        strength: 3,
    };
    vec![
        // It also has an ability that trashes a trojan. The engine has no
        // trojans yet, so there is nothing for it to do.
        CardDef::new("bumi_1_0", "Bumi 1.0", Side::Corp, sentry, 3)
            .paid(
                LosingClicks(1),
                [Break {
                    up_to: 1,
                    kind: None,
                }],
            )
            .subroutine([TrashProgram])
            .subroutine([CoreDamage(1)]),
    ]
}
