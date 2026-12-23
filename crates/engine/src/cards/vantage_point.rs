//! The cards of Vantage Point, a faction at a time.

use super::card;
use super::words::{
    BAD_PUBLICITY, RUN_SUCCESSFUL, and_then, both, break_up_to, corp_may, draw, either, gain,
    install, less, may_install, meat_damage, more, net_damage, not, one_of, pay, pick, pick_up_to,
    place, plan, ran_every_central, run, tag, this_run, this_turn, trash_from_rig, unless, weaken,
    when_true,
};
use crate::CardDef;
use crate::IceKind::Barrier;
use crate::Side::{Corp, Runner};
use crate::ability::Agendas::{Any, FromHere, This};
use crate::ability::Amount::Each;
use crate::ability::Condition::{
    Hosts, Protects, RezzedIceWhereRun, RunElsewhere, RunHere, RunnerOutOfClicks, Running, Tagged,
};
use crate::ability::Constant::{
    AccessesHere, BurdensHaste, FirstDoubleCheaper, HostsInstalls, InstalledFaceup, NoSuccessHere,
    OnlyIn, PaysFor, PlayAlsoCosts, PlayOnlyIf, PoolLocked, RemovedAfterPlay, ReturnsBadPublicity,
    RevealedInRd, StealingAlsoCosts, WorthLessToRunner,
};
use crate::ability::Cost::{
    Clicks, Credits, HostBadPublicity, HostFacedown, JackOut, LoseClicks, RevealAndTrashThis,
    StealthCredits, StealthForAccessed, TakeTags, TrashHardwareFromHand, TrashResource, TrashThis,
};
use crate::ability::Counter::{Advancement, Agenda, Credit, Power, Virus};
use crate::ability::Effect::{
    AccessMore, AddToHand, AddToScoreArea, As, ClicksNextTurn, Derez, EndRun, Flip, GainClicks,
    GiveTags, IceGains, IfIt, LookAtRd, LookAtTop, LoseCredits, Purge, PutOnBottom, PutOnTop,
    RemoveBadPublicity, RemoveCounters, RemoveTags, RezIt, Search, SetOtherSide, ShuffleHostedIn,
};
use crate::ability::Filter::{
    Advanceable, Asset, Hardware, Ice, Is, Program, Resource, Rezzed, Unique, Unrezzed, Upgrade,
};
use crate::ability::Purpose::DuringRuns;
use crate::ability::Stat::{MaximumHandSize, Memory, PlayCost, RezCost, Strength};
use crate::ability::Trigger::{
    AccessedAnywhere, ActionPhaseEnded, Advanced, AnyIceEncountered, BadPublicityTaken, Breached,
    Bypassed, DiscardPhaseEnded, EncounterEnded, Encountered, FlippedDuringRunOn, FullyBroken,
    Installed, OutermostIceBeaten, Passed, RunBegan, RunSucceeded, RunSucceededElsewhere,
    RunSucceededOnHost, RunnerActionPhaseEnded, RunnerDiscardPhaseEnded, Scored,
    ScoredAfterWaiting, SpentFromCardsHere, Stolen, TurnBegan, TurnedUpInArchives, WeakIceBroken,
    YouInstalled, YouPlayed, YouTrashed,
};
use crate::ability::{
    Alternative, Condition, Cost, Count, Do, Duration, Effect, Filter, Forbidden, Install, Price,
    Trigger, Users, Which, Zone,
};
use crate::{Deed, Detour, RunPlan, ServerId, Servers, Subtype};

pub(super) fn cards() -> Vec<CardDef> {
    [
        anarch(),
        criminal(),
        shaper(),
        haas_bioroid(),
        jinteki(),
        nbn(),
        weyland(),
        neutral(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Look at this many cards from the top of the deck and put them back in any
/// order.
fn rearrange_top(cards: u8) -> Effect {
    LookAtTop {
        deck: Corp,
        cards: u32::from(cards).into(),
        then: vec![pick(
            cards.into(),
            Filter::Any,
            [Zone::LookedAt],
            Do::Arrange,
        )],
    }
}

fn anarch() -> Vec<CardDef> {
    let befriended = |subtype| both([Resource, Unique, Is(subtype)]);
    vec![
        card("chain_reaction")
            .always(PlayOnlyIf(ran_every_central()))
            .on_play([
                pick(2, Filter::Any, [Zone::Installed(Corp)], Do::Trash),
                As(Corp, vec![trash_from_rig(Filter::Any)]),
            ]),
        card("take_a_dive")
            .on_play([run(
                Servers::HqOrRd,
                [when_true(
                    this_run(Deed::SubroutineResolved),
                    [BAD_PUBLICITY],
                )],
            )])
            .always(RemovedAfterPlay),
        card("the_tungsten_tailor")
            .always(less(Strength, 1).every(Ice))
            .when([WeakIceBroken], [gain(1)])
            .first_each_turn(),
        card("corsair")
            .interface(Credits(1), [break_up_to(1, Barrier)])
            .encounter(StealthCredits(1), [weaken(Barrier, 3)]),
        card("lampades")
            .when([Installed], [place(Power, 3)])
            .trashes_accessed(
                [Cost::Counters(Power, 1), StealthForAccessed],
                not(Filter::Agenda),
                [],
            ),
        card("hackerspace")
            .always(HostsInstalls(
                either([
                    befriended(Subtype::Companion),
                    befriended(Subtype::Connection),
                ]),
                1,
            ))
            .always(
                more(MaximumHandSize, 2)
                    .only_if(Hosts(vec![Is(Subtype::Companion), Is(Subtype::Connection)])),
            ),
        card("nurse_hanh").when([TurnedUpInArchives(2)], [draw(2)]),
        card("stick_and_poke")
            .when(
                [AnyIceEncountered],
                [IceGains(vec![net_damage(1), As(Runner, vec![draw(1)])])],
            )
            .first_each_turn(),
    ]
}

fn criminal() -> Vec<CardDef> {
    let derez = pick(1, Rezzed, [Zone::IceWhereRun], Do::Derez);
    let or_be_exposed = Effect::OneOf {
        by: Corp,
        times: 1.into(),
        options: vec![
            Alternative {
                only_if: Some(RezzedIceWhereRun),
                effects: vec![As(Corp, vec![derez])],
            },
            Alternative {
                only_if: None,
                effects: vec![BAD_PUBLICITY],
            },
        ],
    };
    vec![
        card("virtual_intelligence_p_i_you_can_call_me_vic")
            .action_costing([Credits(1)], [draw(1), RemoveTags(1)])
            .once_per_turn(),
        card("kompromat")
            .on_play([Effect::Run(RunPlan {
                afterwards: vec![when_true(RUN_SUCCESSFUL, [or_be_exposed])],
                ..plan(Servers::ProtectedByIce)
            })])
            .always(RemovedAfterPlay),
        card("sell_out")
            .always(PlayAlsoCosts(TrashResource))
            .on_play([gain(4), draw(2)]),
        card("tailgate")
            .always(less(PlayCost, Each(1, Count::IceProtecting(ServerId::Hq))))
            .on_play([run(Servers::Hq, [AccessMore(2.into())])]),
        card("borrowed_goods").always(more(Memory, 1)).when(
            [Installed],
            [Effect::If {
                condition: Tagged,
                then: Vec::new(),
                otherwise: vec![tag(1)],
            }],
        ),
        card("rotary")
            .always(more(Memory, 1))
            .may_when(
                [Breached(ServerId::Hq), Breached(ServerId::Rd)],
                [pay([TakeTags(1)], [AccessMore(1.into())])],
            )
            .action_costing([Credits(2)], [Effect::Trash(Which::This)])
            .used_by(Users::Opponent)
            .usable_if(Tagged),
        card("baker")
            .action([Effect::Run(RunPlan {
                detour: Some(Detour {
                    to: Servers::HqOrRd,
                    cost: Some(StealthCredits(1)),
                }),
                ..plan(Servers::Archives)
            })])
            .once_per_turn(),
        card("underdome_irregulars").when(
            [ActionPhaseEnded],
            [Effect::If {
                condition: this_turn(Deed::Rezzed(Ice)),
                then: vec![one_of(Runner, [vec![draw(2)], vec![RemoveTags(1)]])],
                otherwise: vec![Effect::Trash(Which::This)],
            }],
        ),
    ]
}

fn shaper() -> Vec<CardDef> {
    vec![
        card("hiram_0mission_svensson_shadow_of_the_past")
            .when([YouInstalled(Hardware), YouTrashed(Hardware)], [LookAtRd]),
        card("aircheck").always(PoolLocked).on_play([
            place(Credit, 4),
            Effect::Run(RunPlan {
                afterwards: vec![when_true(
                    RUN_SUCCESSFUL,
                    [Effect::Run(RunPlan {
                        optional: true,
                        ..plan(Servers::Remote)
                    })],
                )],
                ..plan(Servers::HqOrRd)
            }),
        ]),
        card("beta_build").on_play([
            Search(both([Program, not(Is(Subtype::Virus))])),
            Effect::Install(Install {
                only: Some(Which::It),
                price: Price::Free,
                ..install([Zone::Hand], Program)
            }),
            Effect::Run(RunPlan {
                afterwards: vec![PutOnTop(Which::It)],
                ..plan(Servers::Any)
            }),
        ]),
        card("methuselah")
            .always(more(Memory, 1))
            .may_when(
                [RunBegan(Servers::Any)],
                [pay([TrashHardwareFromHand], [place(Credit, 2)])],
            )
            .always(PaysFor(DuringRuns(Servers::Any))),
        card("touchstone")
            .when([YouPlayed(Filter::Event)], [place(Credit, 1)])
            .first_each_turn()
            .always(PaysFor(DuringRuns(Servers::Any))),
        card("read_write_share")
            .may_when([Installed, TurnBegan], [pay([HostFacedown(4)], [draw(1)])])
            .anytime(TrashThis, [ShuffleHostedIn]),
        card("sipa")
            .may_when(
                [OutermostIceBeaten],
                [pick(
                    1,
                    Ice,
                    [Zone::Installed(Corp)],
                    Do::SwapWith(Which::It),
                )],
            )
            .first_each_turn(),
        card("stowaway").when([RunSucceededOnHost], [gain(2)]),
    ]
}

fn haas_bioroid() -> Vec<CardDef> {
    vec![
        card("melies_city_luxury_line")
            .always(StealingAlsoCosts(This, Clicks(1)))
            .when([Scored(This)], [GainClicks(1)]),
        card("synchrocyclotron").always(FirstDoubleCheaper),
        card("ansel_2_0")
            .encounter(LoseClicks(2), [break_up_to(2, None)])
            .subroutine([trash_from_rig(Filter::Any)])
            .subroutine([pick(1, Filter::Any, [Zone::Heap], Do::Remove)])
            .subroutine([may_install([Zone::Hand, Zone::Discard], Filter::Any)])
            .subroutine([EndRun]),
        card("reverb")
            .always(less(RezCost, Each(1, Count::OtherUnrezzedIce)))
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("sleipnir")
            .subroutine([corp_may([draw(1)])])
            .subroutine([pick_up_to(
                1,
                Filter::Any,
                [Zone::Hand, Zone::Discard],
                Do::ShuffleIntoDeck,
            )])
            .subroutine([EndRun]),
        card("vertigo")
            .when(
                [Passed],
                [when_true(
                    RunnerOutOfClicks,
                    [Effect::Forbid(
                        Duration::Run,
                        Forbidden::StealingAndTrashing,
                    )],
                )],
            )
            .subroutine([As(Runner, vec![Effect::LoseClicks(1)])]),
        card("caveat_emptor").on_play([one_of(
            Corp,
            [
                vec![gain(6), ClicksNextTurn(Runner, -1)],
                vec![gain(10), ClicksNextTurn(Runner, 1)],
            ],
        )]),
        card("realloc")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([pick(
                2,
                both([Ice, Rezzed]),
                [Zone::Installed(Corp)],
                Do::DerezForCost,
            )]),
        card("retirement_plan")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([Effect::Install(install(
                [Zone::Discard],
                either([Filter::Agenda, Asset, Ice]),
            ))]),
        card("perfect_recall")
            .when(
                [Trigger::Rezzed, Scored(FromHere), Stolen(FromHere)],
                [place(Power, 1)],
            )
            .anytime(
                Cost::Counters(Power, 1),
                [pick(1, Filter::Any, [Zone::Hand], Do::Protect)],
            )
            .usable_if(Running),
    ]
}

/// One of the backs of Méliès U, which is about this server.
fn department(id: &str, server: ServerId) -> CardDef {
    let retrieve = pick(1, Filter::Any, [Zone::Discard], Do::AddToHand);
    let trash = pick_up_to(1, Filter::Any, [Zone::LookedAt], Do::Trash);
    card(id)
        .when(
            [FlippedDuringRunOn(server)],
            [LookAtTop {
                deck: Corp,
                cards: 1.into(),
                then: vec![and_then(trash, [retrieve])],
            }],
        )
        .when([RunnerDiscardPhaseEnded], [Flip])
}

fn jinteki() -> Vec<CardDef> {
    vec![
        card("melies_u_only_the_brightest")
            .when(
                [DiscardPhaseEnded],
                [one_of(
                    Corp,
                    [
                        vec![SetOtherSide("tenure_floors_melies_u")],
                        vec![SetOtherSide("subsurface_labs_melies_u")],
                        vec![SetOtherSide("disposal_grounds_melies_u")],
                    ],
                )],
            )
            .when([RunSucceeded(Servers::Central)], [Flip])
            .when([RunnerActionPhaseEnded], [gain(1)]),
        department("tenure_floors_melies_u", ServerId::Hq),
        department("subsurface_labs_melies_u", ServerId::Rd),
        department("disposal_grounds_melies_u", ServerId::Archives),
        card("lotus_haze")
            .when([Scored(This)], [place(Agenda, 3)])
            .anytime(
                Cost::Counters(Agenda, 1),
                [pick(
                    1,
                    both([Upgrade, Rezzed]),
                    [Zone::Installed(Corp)],
                    Do::MoveToAnotherRoot,
                )],
            ),
        card("esca").always(RevealedInRd).when(
            [AccessedAnywhere],
            [
                LoseCredits(Runner, 1.into()),
                when_true(Tagged, [net_damage(1)]),
            ],
        ),
        card("ezam")
            .action([pick(
                1,
                Ice,
                [Zone::Installed(Corp)],
                Do::SwapWith(Which::This),
            )])
            .subroutine([LookAtTop {
                deck: Corp,
                cards: 1.into(),
                then: vec![pick_up_to(
                    1,
                    Filter::Any,
                    [Zone::LookedAt],
                    Do::PutOnBottom,
                )],
            }])
            .subroutine([Effect::Change(Duration::Run, more(Strength, 1).every(Ice))]),
        card("knowledge_seeker")
            .when(
                [EncounterEnded],
                [when_true(
                    Condition::Counters(Virus, 3),
                    [Purge, Derez(Which::This)],
                )],
            )
            .subroutine([place(Virus, 1)])
            .subroutine([rearrange_top(4)])
            .subroutine([EndRun]),
        card("lionsmane")
            .subroutine([net_damage(2)])
            .subroutine([unless([Credits(3)], [net_damage(2)])])
            .subroutine([unless([JackOut], [net_damage(2)])]),
        card("vicsek")
            .subroutine([
                net_damage(Each(1, Count::Tags)),
                GiveTags(Each(1, Count::Tags)),
            ])
            .subroutine([tag(1), Effect::Trash(Which::This)]),
        card("cultivate").on_play([LookAtTop {
            deck: Corp,
            cards: 5.into(),
            then: vec![
                pick(1, Filter::Any, [Zone::LookedAt], Do::Trash),
                pick(1, Filter::Any, [Zone::LookedAt], Do::AddToHand),
                pick(5, Filter::Any, [Zone::LookedAt], Do::Arrange),
            ],
        }]),
        card("unleash")
            .always(PlayAlsoCosts(Cost::RemoveTags(1)))
            .on_play([and_then(
                pick(1, both([Ice, Unrezzed]), [Zone::Installed(Corp)], Do::Rez),
                [Effect::ResolveOn {
                    which: Which::It,
                    optional: true,
                }],
            )]),
        card("the_red_room")
            .always(OnlyIn(Servers::Central))
            .when([Scored(Any), Stolen(Any)], [place(Power, 1)])
            .first_each_turn()
            .anytime(Cost::Counters(Power, 1), [EndRun])
            .usable_if(RunElsewhere),
    ]
}

fn nbn() -> Vec<CardDef> {
    let publicity = [Subtype::BlackOps, Subtype::GrayOps, Subtype::Liability];
    let to_rd = |where_to| pick_up_to(1, Filter::Any, [Zone::Discard], where_to);
    vec![
        card("editorial_division_ad_nihilum")
            .may_when(
                [BadPublicityTaken],
                [Search(both([
                    not(Filter::Agenda),
                    either(publicity.map(Is)),
                ]))],
            )
            .first_each_turn(),
        card("witch_hunt")
            .when([Scored(This), Stolen(This)], [BAD_PUBLICITY])
            .when(
                [ActionPhaseEnded],
                [when_true(
                    this_turn(Deed::ScoredThis),
                    [RemoveTags(u32::MAX), tag(3)],
                )],
            ),
        card("magistrate_revontulet")
            .always(StealingAlsoCosts(Any, Credits(3)))
            .when([Scored(Any)], [LoseCredits(Runner, 3.into())]),
        card("nihilo_agent")
            .when([Trigger::Rezzed], [place(Power, 3)])
            .when([TurnBegan], [RemoveTags(1), RemoveBadPublicity(1)])
            .when(
                [DiscardPhaseEnded],
                [
                    tag(1),
                    BAD_PUBLICITY,
                    RemoveCounters(Power, 1),
                    Effect::If {
                        condition: Condition::Counters(Power, 1),
                        then: Vec::new(),
                        otherwise: vec![Effect::Trash(Which::This)],
                    },
                ],
            ),
        card("grubber")
            .when(
                [Trigger::Rezzed],
                [Effect::If {
                    condition: Protects(Servers::Remote),
                    then: Vec::new(),
                    otherwise: vec![BAD_PUBLICITY],
                }],
            )
            .subroutine([unless([Credits(3)], [EndRun])])
            .subroutine([unless([Credits(3)], [EndRun])]),
        card("lethe")
            .when([Bypassed, FullyBroken], [tag(1)])
            .subroutine([one_of(
                Corp,
                [vec![to_rd(Do::PutOnTop)], vec![to_rd(Do::PutOnBottom)]],
            )])
            .subroutine([pick(
                1,
                Filter::Any,
                [Zone::Installed(Runner)],
                Do::AddToHand,
            )]),
        card("paywall")
            .when([Encountered], [LoseCredits(Runner, 1.into())])
            .subroutine([unless([Credits(1)], [EndRun])]),
        card("flood_the_market")
            .always(PlayAlsoCosts(Clicks(1)))
            .on_play([pick(
                1,
                Advanceable,
                [Zone::Installed(Corp)],
                Do::Place(Advancement, Each(1, Count::GuardedRemotes)),
            )]),
        card("scapegoat").on_play([one_of(
            Runner,
            [
                vec![RemoveBadPublicity(2)],
                vec![pick(
                    1,
                    Filter::Any,
                    [Zone::Installed(Runner)],
                    Do::ShuffleIntoDeck,
                )],
            ],
        )]),
        card("hype_machine")
            .always(less(RezCost, 6).only_if(this_turn(Deed::TookAgenda)))
            .anytime(
                TrashThis,
                [pick(
                    1,
                    Advanceable,
                    [Zone::RootHere],
                    Do::Place(Advancement, 1.into()),
                )],
            ),
    ]
}

fn weyland() -> Vec<CardDef> {
    let toll = |effect| unless([Credits(3)], [effect]);
    vec![
        card("sacrifice_zone_expansion")
            .always(InstalledFaceup)
            .when([Advanced], [gain(3)])
            .first_each_turn()
            .may_when(
                [RunSucceededElsewhere],
                [pay([Cost::Counters(Advancement, 1)], [meat_damage(1)])],
            )
            .once_per_turn(),
        card("luana_campos")
            .may_when([TurnBegan], [pay([HostBadPublicity], [gain(3), draw(1)])])
            .always(ReturnsBadPublicity),
        card("event_horizon")
            .anytime(TrashThis, [EndRun])
            .usable_if(RunHere)
            .subroutine([toll(trash_from_rig(Program))])
            .subroutine([toll(EndRun)]),
        card("flywheel")
            .subroutine([gain(1), corp_may([draw(1)])])
            .subroutine([gain(1), corp_may([draw(1)])]),
        card("tocsin")
            .action_costing(
                [Credits(1), RevealAndTrashThis],
                [Search(Is(Subtype::Barrier)), Search(Is(Subtype::Sentry))],
            )
            .while_in_hand()
            .subroutine([LoseCredits(Runner, 2.into())])
            .subroutine([EndRun])
            .subroutine([EndRun]),
        card("myoshu")
            .always(PlayOnlyIf(this_turn(Deed::ScoredAfterWaiting)))
            .on_play([AddToScoreArea(2)]),
        card("reanimation_protocol").on_play([Effect::Install(Install {
            price: Price::Less(10),
            then: vec![
                RezIt,
                IfIt(
                    both([Rezzed, not(Is(Subtype::Liability))]),
                    vec![BAD_PUBLICITY],
                ),
            ],
            ..install([Zone::Discard], Ice)
        })]),
        card("vulture_fund").on_play([gain(14), BAD_PUBLICITY]),
        card("flagship")
            .always(OnlyIn(Servers::HqOrRd))
            .always(NoSuccessHere)
            .always(AccessesHere(1)),
        card("shackleton_grid")
            .may_when([SpentFromCardsHere], [meat_damage(4)])
            .once_per_turn(),
    ]
}

fn neutral() -> Vec<CardDef> {
    let place_it = || {
        one_of(
            Corp,
            [vec![AddToHand(Which::It)], vec![PutOnBottom(Which::It)]],
        )
    };
    let shown = pick(1, Filter::Agenda, [Zone::Hand, Zone::Discard], Do::Reveal);
    vec![
        card("let_them_dream")
            .may_when(
                [Scored(This)],
                [one_of(
                    Corp,
                    [
                        vec![
                            Search(Filter::Agenda),
                            IfIt(Filter::Agenda, vec![place_it()]),
                        ],
                        vec![and_then(shown, [place_it()])],
                    ],
                )],
            )
            .always(WorthLessToRunner(1)),
        card("word_on_the_street").always(BurdensHaste).when(
            [ScoredAfterWaiting],
            [Effect::Trash(Which::This), gain(4), draw(1)],
        ),
    ]
}
