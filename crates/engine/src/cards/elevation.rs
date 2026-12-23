//! Elevation. So far, only what the damage rules need to be played for real.

use crate::CardDef;
use crate::Cost::LoseClicks as LosingClicks;
use crate::Effect::{Break, CoreDamage, TrashProgram, TrashTrojan};
use crate::Trigger::RezzedDuringRunHere;

use super::card;

pub(super) fn cards() -> Vec<CardDef> {
    vec![
        card("bumi_1_0")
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
