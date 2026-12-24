//! The rules for building a deck.

use icebreach_engine::{CardType, Deck, DeckProblem, Faction, cards};

/// 40 cards with 18 agenda points and no influence spent.
fn legal() -> Deck {
    Deck::new("weyland_consortium_built_to_last")
        .with("send_a_message", 3)
        .with("offworld_office", 3)
        .with("superconducting_hub", 3)
        .with("palisade", 3)
        .with("tithe", 3)
        .with("whitespace", 3)
        .with("ballista", 3)
        .with("pharos", 3)
        .with("hedge_fund", 3)
        .with("government_subsidy", 3)
        .with("retribution", 3)
        .with("clearinghouse", 3)
        .with("regolith_mining_license", 3)
        .with("malapert_data_vault", 1)
}

#[test]
fn a_card_says_how_many_of_it_a_deck_may_have() {
    let find = |id| cards::find(id).expect(id);
    let loup = find("rene_loup_arcemont_party_animal");
    let nova = find("nova_initiumia_catalyst_impetus");
    let weyland = find("weyland_consortium_built_to_last");
    let gamble = find("sure_gamble");
    assert_eq!(gamble.copies_with(loup), 3);
    assert_eq!(gamble.copies_with(nova), 1);
    assert_eq!(gamble.copies_with(weyland), 0);
    assert_eq!(nova.copies_with(loup), 0);
    let agendas = cards::all()
        .iter()
        .filter(|def| matches!(def.card_type, CardType::Agenda { .. }));
    for agenda in agendas {
        let ours = matches!(
            agenda.faction,
            Faction::WeylandConsortium | Faction::NeutralCorp
        );
        assert_eq!(agenda.copies_with(weyland) > 0, ours, "{}", agenda.title);
    }
}

#[test]
fn a_deck_that_keeps_to_the_rules_has_no_problems() {
    assert_eq!(legal().problems(), []);
}

#[test]
fn a_deck_needs_enough_cards_and_points() {
    let deck = Deck::new("weyland_consortium_built_to_last").with("hedge_fund", 3);
    let small = DeckProblem::TooSmall {
        size: 3,
        minimum: 40,
    };
    let points = DeckProblem::AgendaPoints {
        points: 0,
        least: 2,
    };
    assert_eq!(deck.problems(), [small, points]);
    // 45 cards call for 20 or 21 points.
    let points = DeckProblem::AgendaPoints {
        points: 18,
        least: 20,
    };
    assert_eq!(
        legal()
            .with("malapert_data_vault", 1)
            .with("ping", 3)
            .with("ballista", 0)
            .with("nico_campaign", 1)
            .problems(),
        [points]
    );
}

#[test]
fn copies_are_counted_however_they_are_listed() {
    let problem = DeckProblem::TooManyCopies {
        card: "Hedge Fund",
        copies: 4,
        limit: 3,
    };
    assert_eq!(legal().with("hedge_fund", 1).problems(), [problem]);
    let problem = DeckProblem::TooManyCopies {
        card: "Above the Law",
        copies: 2,
        limit: 1,
    };
    assert!(
        legal()
            .with("above_the_law", 2)
            .problems()
            .contains(&problem)
    );
}

#[test]
fn cards_from_other_factions_cost_influence() {
    let spends_15 = legal().with("manegarm_skunkworks", 3).with("bran_1_0", 3);
    assert!(
        spends_15
            .problems()
            .iter()
            .all(|problem| !is_influence(problem))
    );
    let problem = DeckProblem::TooMuchInfluence {
        spent: 17,
        limit: 15,
    };
    assert!(spends_15.with("ping", 1).problems().contains(&problem));
}

fn is_influence(problem: &DeckProblem) -> bool {
    matches!(problem, DeckProblem::TooMuchInfluence { .. })
}

#[test]
fn a_deck_holds_only_its_own_kind_of_card() {
    let deck = legal()
        .with("sure_gamble", 1)
        .with("luminal_transubstantiation", 1)
        .with("no_such_card", 1);
    let problems = deck.problems();
    for problem in [
        DeckProblem::UnknownCard("no_such_card".to_owned()),
        DeckProblem::WrongSide("Sure Gamble"),
        DeckProblem::ForeignAgenda("Luminal Transubstantiation"),
    ] {
        assert!(
            problems.contains(&problem),
            "{problem} is not in {problems:?}"
        );
    }
}

/// Some neutral cards have influence dots, which count in every deck [1.4.5].
#[test]
fn neutral_cards_can_cost_influence_too() {
    let spends_15 = legal().with("manegarm_skunkworks", 3).with("bran_1_0", 3);
    let problem = DeckProblem::TooMuchInfluence {
        spent: 16,
        limit: 15,
    };
    let deck = spends_15.with("the_powers_that_be", 1);
    assert!(deck.problems().contains(&problem));
}

#[test]
fn an_identity_cannot_be_in_a_deck() {
    let deck = legal().with("weyland_consortium_built_to_last", 1);
    let problem = DeckProblem::Identity("Weyland Consortium: Built to Last");
    assert_eq!(deck.problems(), [problem]);
}
