use icebreach_engine::{
    CardDef, Choice, Cost, DecisionKind, Effect, Event, Game, ObjectId, ServerId, ServerView, Side,
    View, WinReason,
};

use crate::plan::{self, Plan};
use crate::show::{self, Beat, Ending, Prompt, Scene, Shown};
use crate::text::{self, count};
use crate::{corp, scenario};

/// One turn as the Runner, from its first click to however it ends.
#[derive(Clone, Debug)]
pub struct Session {
    game: Game,
    options: Vec<Offer>,
    /// Positions that may still be returned to.
    undo: Vec<Game>,
}

/// What the player can pick, and the engine choices it stands for.
#[derive(Clone, Debug)]
struct Offer {
    shown: Shown,
    choices: Vec<Choice>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// Sets the turn up.
    #[must_use]
    pub fn new() -> Self {
        Self::from_game(scenario::start())
    }

    fn from_game(game: Game) -> Self {
        let options = offers(&game);
        Self {
            game,
            options,
            undo: Vec::new(),
        }
    }

    /// What to draw now.
    #[must_use]
    pub fn scene(&self) -> Scene {
        let view = self.game.view(Side::Runner);
        let (title, detail) = question(&self.game, &view);
        Scene {
            credits: view.own.credits,
            clicks: view.own.clicks,
            deck: view.own.deck_size,
            memory: (view.memory_used, view.memory_limit),
            hand: view.own.hand.iter().copied().map(show::card).collect(),
            rig: view.rig.iter().filter_map(show::installed).collect(),
            run_credits: view.play_area.iter().map(|played| played.credits).sum(),
            corp_credits: view.opponent.credits,
            servers: show::servers(&view),
            run: show::run(&view),
            prompt: (!self.options.is_empty()).then(|| Prompt {
                title,
                detail,
                options: self.options.iter().map(|o| o.shown.clone()).collect(),
            }),
            can_undo: !self.undo.is_empty(),
            ending: ending(&self.game),
        }
    }

    /// Picks an option by its number and plays on to the player's next real
    /// choice. A number that is not on offer does nothing.
    pub fn choose(&mut self, option: usize) -> Vec<Beat> {
        let Some(offer) = self.options.get(option).cloned() else {
            return Vec::new();
        };
        let before = self.game.clone();
        let mut step = Step::default();
        for choice in offer.choices {
            step.take(&mut self.game, choice);
        }
        while let Some(choice) = corp::answer(&self.game).or_else(|| obvious(&self.game)) {
            step.take(&mut self.game, choice);
        }
        if step.settled {
            self.undo.clear();
        } else {
            self.undo.push(before);
        }
        self.options = offers(&self.game);
        step.beats
    }

    /// Takes back the last choice, unless something was revealed or left to
    /// chance since. Returns whether it did.
    pub fn undo(&mut self) -> bool {
        let Some(game) = self.undo.pop() else {
            return false;
        };
        self.options = offers(&game);
        self.game = game;
        true
    }
}

#[derive(Default)]
struct Step {
    beats: Vec<Beat>,
    /// Whether anything happened that cannot be taken back.
    settled: bool,
    /// How the card used last breaks ice.
    style: &'static str,
}

impl Step {
    fn take(&mut self, game: &mut Game, choice: Choice) {
        if let Choice::UsePaid { card, .. } = choice {
            let def = find(&game.view(Side::Runner), card);
            self.style = def.map(text::style).unwrap_or_default();
        }
        let Ok(events) = game.choose(choice) else {
            unreachable!("only choices on offer are taken")
        };
        let view = game.view(Side::Runner);
        self.settled |= events.iter().any(Event::prevents_undo);
        for event in &events {
            if let Some(mut beat) = show::beat(&event.seen_by(Side::Runner), &view) {
                beat.style = self.style;
                self.beats.push(beat);
            }
        }
    }
}

/// The answer when the player has nothing to decide.
fn obvious(game: &Game) -> Option<Choice> {
    let options = &game.decision()?.options;
    match options.as_slice() {
        [only] => Some(*only),
        _ if options.contains(&Choice::Done) => Some(Choice::Done),
        _ => None,
    }
}

fn offers(game: &Game) -> Vec<Offer> {
    let Some(decision) = game.decision() else {
        return Vec::new();
    };
    let view = game.view(Side::Runner);
    let plans = plan::plans(game);
    if !plans.is_empty() {
        return plans
            .into_iter()
            .map(|plan| offer_plan(game, &view, plan))
            .collect();
    }
    let offer = |choice: &Choice| Offer {
        shown: Shown {
            costs: costs(game, *choice),
            ..describe(&view, decision.kind, *choice)
        },
        choices: vec![*choice],
    };
    decision.options.iter().map(offer).collect()
}

fn offer_plan(game: &Game, view: &View, plan: Plan) -> Offer {
    let left = plan.broken.iter().filter(|broken| !**broken).count();
    let label = if plan.using.is_empty() {
        "Let it fire".to_owned()
    } else if left == 0 {
        match plan.broken.len() {
            1 => "Break it".to_owned(),
            2 => "Break both".to_owned(),
            3 => "Break all three".to_owned(),
            _ => "Break everything".to_owned(),
        }
    } else if breaks_every_end(game, &plan.broken) {
        "Break only what ends the run".to_owned()
    } else {
        let broken = plan
            .broken
            .iter()
            .enumerate()
            .filter(|(_, broken)| **broken);
        let numbers: Vec<_> = broken.map(|(i, _)| ORDINALS[i.min(3)]).collect();
        format!("Break the {}", show::list(&numbers))
    };
    let tools: Vec<String> = plan
        .using
        .iter()
        .map(|(card, strength)| match (find(view, *card), strength) {
            (Some(def), Some(strength)) => format!("{} at strength {strength}.", def.title),
            _ => "Force it by hand.".to_owned(),
        })
        .collect();
    let mut costs = Vec::new();
    if plan.credits > 0 || plan.clicks == 0 {
        costs.push((plan.credits, "credit"));
    }
    if plan.clicks > 0 {
        costs.push((plan.clicks, "click"));
    }
    Offer {
        shown: Shown {
            label,
            detail: [tools.join(" "), consequence(game, view, &plan.broken)]
                .join(" ")
                .trim()
                .to_owned(),
            costs,
            group: "break",
            card: None,
            breaks: Some(plan.broken),
        },
        choices: plan.choices,
    }
}

/// Whether these are exactly the subroutines that end the run.
fn breaks_every_end(game: &Game, broken: &[bool]) -> bool {
    let subroutines = plan::encountered(game);
    let ends = subroutines
        .iter()
        .map(|effects| effects.contains(&Effect::EndRun));
    ends.eq(broken.iter().copied())
}

const ORDINALS: [&str; 4] = ["first", "second", "third", "rest"];

/// What the subroutines left unbroken will do.
fn consequence(game: &Game, view: &View, broken: &[bool]) -> String {
    let subroutines = plan::encountered(game);
    let fires = subroutines
        .iter()
        .zip(broken)
        .filter(|(_, broken)| !**broken);
    let effects: Vec<Effect> = fires
        .flat_map(|(effects, _)| effects.iter().copied())
        .collect();
    let damage: u32 = effects
        .iter()
        .map(|effect| match effect {
            Effect::NetDamage(amount) => *amount,
            _ => 0,
        })
        .sum();
    let mut lines = Vec::new();
    if damage as usize > view.own.hand.len() {
        lines.push(format!("{damage} damage would kill you."));
    } else if damage > 0 {
        lines.push(format!("You lose {}.", count(damage as usize, "card")));
    }
    if effects.contains(&Effect::MayInstallIceInward) {
        lines.push("The Corp may add ice in front of you.".to_owned());
    }
    if effects.contains(&Effect::EndRun) {
        lines.push("The run ends here.".to_owned());
    }
    if !plan::plans(game).iter().any(|plan| !plan.using.is_empty()) {
        lines.push("Nothing you have ready can break it.".to_owned());
    }
    lines.join(" ")
}

/// What a choice costs the Runner now, with every discount counted.
fn costs(game: &Game, choice: Choice) -> Vec<(u32, &'static str)> {
    let mut game = game.clone();
    let mut events = game.choose(choice).unwrap_or_default();
    // Installing asks about making room before it takes the money.
    if game
        .decision()
        .is_some_and(|d| d.kind == DecisionKind::MakeRoom)
    {
        events.extend(game.choose(Choice::Done).unwrap_or_default());
    }
    let (mut clicks, mut credits) = (0, 0);
    for event in &events {
        match event {
            Event::ClicksSpent {
                side: Side::Runner,
                amount,
            } => clicks += amount,
            Event::CreditsSpent {
                side: Side::Runner,
                amount,
            } => credits += amount,
            _ => {}
        }
    }
    let costs = [(clicks, "click"), (credits, "credit")];
    costs
        .into_iter()
        .filter(|(amount, _)| *amount > 0)
        .collect()
}

fn describe(view: &View, kind: DecisionKind, choice: Choice) -> Shown {
    let def = |card| find(view, card);
    let title = |card| {
        def(card)
            .map_or("a hidden card", |def| def.title)
            .to_owned()
    };
    let shown = |group, label: &str, detail: &str| Shown {
        group,
        label: label.to_owned(),
        detail: detail.to_owned(),
        ..Shown::default()
    };
    let about = |group, card: ObjectId, label: String| Shown {
        group,
        label,
        detail: def(card).map(text::card).unwrap_or_default().to_owned(),
        card: Some(show::id(card)),
        ..Shown::default()
    };
    match choice {
        Choice::GainCredit => shown("basic", "Take a credit", ""),
        Choice::Draw => shown("basic", "Draw a card", ""),
        Choice::Play(card) => about("hand", card, format!("Play {}", title(card))),
        Choice::Install { card, .. } => about("hand", card, format!("Install {}", title(card))),
        Choice::Use(card) => about("rig", card, format!("Use {}", title(card))),
        Choice::Run(server) => Shown {
            detail: defences(view, server),
            ..shown("run", &format!("Run {}", text::server(server)), "")
        },
        Choice::Continue => match view.run.as_ref() {
            Some(run) if run.encounter.is_some() => shown("step", "Stay and face the rest", ""),
            Some(run) if run.ice_ahead > 0 => shown(
                "step",
                "Go deeper",
                &format!("{} left before the server.", text::pieces(run.ice_ahead)),
            ),
            _ => shown(
                "step",
                "Go in",
                "Nothing stands between you and the server.",
            ),
        },
        Choice::JackOut => shown(
            "step",
            "Jack out",
            "End the run here and lose nothing more.",
        ),
        Choice::Pay(Cost::Credits(_)) => shown("step", "Pay", ""),
        Choice::Pay(_) => shown("step", "Pay with time", ""),
        Choice::Access(candidate) => match candidate {
            icebreach_engine::Candidate::Card(card) => {
                about("step", card, format!("Access {}", title(card)))
            }
            icebreach_engine::Candidate::FromHand => {
                shown("step", "Access a card from HQ", "Picked at random.")
            }
            icebreach_engine::Candidate::FromDeck => {
                shown("step", "Access the next card of R&D", "")
            }
        },
        Choice::TrashAccessed => shown("step", "Trash it", ""),
        Choice::Discard(card) => about("hand", card, format!("Discard {}", title(card))),
        Choice::Target(card) | Choice::Trash(card) | Choice::Trigger(card) => {
            about("step", card, title(card))
        }
        Choice::Pass if kind == DecisionKind::TrashAccessed => {
            shown("step", "Leave it", "It stays where it is.")
        }
        _ => shown("step", "Carry on", ""),
    }
}

/// What stands in front of a server, as far as the Runner can tell.
fn defences(view: &View, id: ServerId) -> String {
    let Some(server) = view.servers.iter().find(|server| server.id == id) else {
        return String::new();
    };
    let ServerView { ice, root, .. } = server;
    let ice = text::pieces(ice.len());
    let most = root.iter().map(|card| card.advancement).max();
    let inside = match most {
        None => String::new(),
        Some(0) => ", 1 card inside".to_owned(),
        Some(1) => ", 1 card advanced once".to_owned(),
        Some(2) => ", 1 card advanced twice".to_owned(),
        Some(times) => format!(", 1 card advanced {times} times"),
    };
    format!("{ice}{inside}")
}

fn no_ice(view: &View, id: ServerId) -> bool {
    let mut servers = view.servers.iter();
    servers.any(|server| server.id == id && server.ice.is_empty())
}

fn question(game: &Game, view: &View) -> (String, String) {
    let Some(decision) = game.decision() else {
        return Default::default();
    };
    let ask = |title: &str, detail: String| (title.to_owned(), detail);
    let cards = count(view.own.hand.len(), "card");
    match decision.kind {
        DecisionKind::Action => (
            match view.own.clicks {
                1 => "Last click".to_owned(),
                clicks => format!("{clicks} clicks left"),
            },
            "The Corp scores next turn, and the next agenda wins. Steal one first.".to_owned(),
        ),
        DecisionKind::Window => {
            let damage = plan::encountered(game)
                .iter()
                .flat_map(|effects| effects.iter())
                .any(|effect| matches!(effect, Effect::NetDamage(_)));
            if damage {
                ask(
                    "How much will it hurt?",
                    format!("You hold {cards}. Each point of damage takes one at random."),
                )
            } else {
                ask("How do you get past?", String::new())
            }
        }
        DecisionKind::JackOut => match view.run.as_ref() {
            Some(run) if run.encounter.is_some() => {
                ask("Get out while you can?", format!("You hold {cards}."))
            }
            Some(run) if no_ice(view, run.server) => {
                ask("The way is open", format!("You hold {cards}."))
            }
            _ => ask("You're past it", format!("You hold {cards}.")),
        },
        DecisionKind::Server => ask("Run where?", String::new()),
        DecisionKind::Access => ask("What do you look at?", String::new()),
        DecisionKind::TrashAccessed => {
            let accessing = view.run.as_ref().and_then(|run| run.accessing);
            let title = accessing
                .and_then(|card| card.known)
                .map(|card| card.def.title);
            ask(title.unwrap_or("A card"), "Not an agenda.".to_owned())
        }
        DecisionKind::Discard => ask("Discard down to 5", String::new()),
        DecisionKind::Pay => ask("Pay, or the run ends", String::new()),
        _ => ask("Choose one", String::new()),
    }
}

fn ending(game: &Game) -> Option<Ending> {
    let outcome = game.outcome()?;
    let won = outcome.winner == Side::Runner;
    let view = game.view(Side::Runner);
    let taken = |cards: &[icebreach_engine::Card]| {
        cards
            .last()
            .map_or("the agenda", |card| card.def.title)
            .to_owned()
    };
    let (title, detail) = match (won, outcome.reason) {
        (true, _) => (
            "You got it",
            format!(
                "You stole {} with {} and {} left.",
                taken(&view.own.score_area),
                count(view.own.clicks as usize, "click"),
                count(view.own.credits as usize, "credit")
            ),
        ),
        (false, WinReason::Flatlined) => (
            "Flatlined",
            "The damage took more cards than you had.".to_owned(),
        ),
        (false, _) => (
            "Too late",
            format!("The Corp scored {}.", taken(&view.opponent.score_area)),
        ),
    };
    Some(Ending { won, title, detail })
}

fn find(view: &View, id: ObjectId) -> Option<&'static CardDef> {
    let installed = view
        .servers
        .iter()
        .flat_map(|s| s.ice.iter().chain(&s.root));
    let known = installed.chain(&view.rig).filter_map(|i| i.card.known);
    known
        .chain(view.own.hand.iter().copied())
        .chain(view.opponent.discard.iter().copied())
        .find(|card| card.id == id)
        .map(|card| card.def)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Plays the turn with random picks, and says how it went.
    fn play(mut session: Session, mut random: u64) -> (bool, Vec<String>) {
        let mut picked = Vec::new();
        while !session.options.is_empty() {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            let option = usize::try_from(random % session.options.len() as u64).expect("small");
            let shown = &session.options[option].shown;
            picked.push(format!("{} {:?}", shown.label, shown.costs));
            session.choose(option);
            assert!(picked.len() < 100, "the turn goes on for ever: {picked:?}");
        }
        assert!(session.game.outcome().is_some(), "stuck after {picked:?}");
        (
            session.scene().ending.is_some_and(|ending| ending.won),
            picked,
        )
    }

    #[test]
    fn the_turn_always_ends_and_can_go_either_way() {
        let start = Session::new();
        let results: Vec<bool> = (1..=300)
            .map(|seed| play(start.clone(), seed * 7_919).0)
            .collect();
        assert!(results.contains(&true) && results.contains(&false));
    }

    #[test]
    fn ice_breaks_in_the_manner_of_the_breaker() {
        let mut session = Session::new();
        let mut styles = Vec::new();
        for label in [
            "Run Remote 1",
            "Let it fire",
            "Stay and face the rest",
            "Go deeper",
            "Break only what ends the run",
        ] {
            let option = session.options.iter().position(|o| o.shown.label == label);
            let beats = session.choose(option.expect(label));
            let broken = beats.iter().filter(|b| b.kind == "subroutine_broken");
            styles.extend(broken.map(|beat| beat.style));
        }
        // Cleaver is the cheapest way in clicks, so it is offered first.
        assert_eq!(styles, ["anarch", "anarch"]);
    }

    #[test]
    fn undo_goes_back_to_the_same_choices() {
        let mut session = Session::new();
        let before = serde_json::to_string(&session.scene().prompt).expect("plain data");
        let credit = session
            .options
            .iter()
            .position(|o| o.choices == [Choice::GainCredit]);
        session.choose(credit.expect("always on offer"));
        assert!(session.undo() && !session.undo());
        let after = serde_json::to_string(&session.scene().prompt).expect("plain data");
        assert_eq!(before, after);
    }

    #[test]
    fn cards_in_hand_show_what_they_cost_now() {
        let session = Session::new();
        let cost = |label: &str| {
            let offer = session.options.iter().find(|o| o.shown.label == label);
            offer.expect("on offer").shown.costs.clone()
        };
        assert_eq!(cost("Install Carmen"), [(1, "click"), (5, "credit")]);
        assert_eq!(cost("Play Overclock"), [(1, "click"), (1, "credit")]);
        assert_eq!(cost("Run Remote 1"), [(1, "click")]);
    }

    #[test]
    fn a_successful_run_makes_carmen_cheaper() {
        let mut session = Session::new();
        let find = |session: &Session, label: &str| {
            session.options.iter().position(|o| o.shown.label == label)
        };
        session.choose(find(&session, "Run Archives").expect("on offer"));
        while find(&session, "Install Carmen").is_none() {
            session.choose(0);
        }
        let carmen = find(&session, "Install Carmen").expect("just seen");
        let costs = &session.options[carmen].shown.costs;
        assert_eq!(costs, &[(1, "click"), (3, "credit")]);
    }

    /// How often random play wins each deal, for choosing the scenario.
    #[test]
    #[ignore = "a tool, not a check"]
    fn rate_seeds() {
        let seeds = std::env::var("SEEDS").expect("SEEDS=1,2,3");
        for seed in seeds.split(',').map(|s| s.parse().expect("a number")) {
            let start = Session::from_game(scenario::play_to_the_turn(seed).expect("follows"));
            let mut wins: BTreeMap<String, usize> = BTreeMap::new();
            let mut won = 0;
            for random in 1..=1500 {
                let (win, picked) = play(start.clone(), random * 7_919);
                if win {
                    won += 1;
                    *wins.entry(picked.join(" > ")).or_default() += 1;
                }
            }
            println!("\n{seed}: won {won} of 1500, {} ways", wins.len());
            let mut ways: Vec<_> = wins.keys().collect();
            ways.sort_by_key(|way| way.len());
            for way in ways.iter().step_by((ways.len() / 5).max(1)).take(6) {
                println!("  {way}");
            }
        }
    }
}
