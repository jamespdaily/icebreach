//! Elevation. So far, only what the damage rules need to be played for real.

use crate::CardDef;
use crate::ability::{Cost, Filter, Trigger};
use crate::card::Subtype;

use super::card;
use super::words::{break_up_to, core_damage, trash_from_rig};

pub(super) fn cards() -> Vec<CardDef> {
    vec![
        card("bumi_1_0")
            .may_when(
                [Trigger::RezzedDuringRunHere],
                [trash_from_rig(Filter::Is(Subtype::Trojan))],
            )
            .encounter(Cost::LoseClicks(1), [break_up_to(1, None)])
            .subroutine([trash_from_rig(Filter::Program)])
            .subroutine([core_damage(1)]),
    ]
}
