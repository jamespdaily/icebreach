//! Elevation. So far, only what the damage rules need to be played for real.

use crate::Cost::LoseClicks as LosingClicks;
use crate::Effect::{Break, CoreDamage, TrashProgram, TrashTrojan};
use crate::Trigger::RezzedDuringRunHere;
use crate::{CardDef, CardType, IceKind, Side};

pub(super) fn cards() -> Vec<CardDef> {
    let sentry = CardType::Ice {
        kind: IceKind::Sentry,
        strength: 3,
    };
    vec![
        CardDef::new("bumi_1_0", "Bumi 1.0", Side::Corp, sentry, 3)
            .may_when(RezzedDuringRunHere, [TrashTrojan])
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
