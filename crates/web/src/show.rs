//! What the page draws, as plain data. It holds only what the Runner may see.

use icebreach_engine::{Card, Cards, Event, InstalledView, SeenCard, ServerId, Side, View};
use serde::Serialize;

use crate::text;

#[derive(Clone, Debug, Serialize)]
pub struct Scene {
    pub credits: u32,
    pub clicks: u32,
    pub deck: usize,
    pub memory: (u32, u32),
    pub hand: Vec<CardShown>,
    pub rig: Vec<CardShown>,
    /// Credits on a card being played, for the current run only.
    pub run_credits: u32,
    pub corp_credits: u32,
    pub servers: Vec<ServerShown>,
    pub run: Option<RunShown>,
    pub prompt: Option<Prompt>,
    pub can_undo: bool,
    pub ending: Option<Ending>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CardShown {
    pub id: String,
    pub title: &'static str,
    pub kind: &'static str,
    pub text: &'static str,
    pub cost: u32,
    pub credits: u32,
    pub strength: Option<u32>,
    pub style: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct ServerShown {
    pub name: String,
    pub remote: bool,
    /// Innermost first.
    pub ice: Vec<Option<IceShown>>,
    /// Advancement counters on each card in the root.
    pub root: Vec<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct IceShown {
    pub title: &'static str,
    pub kind: &'static str,
    pub strength: u32,
    pub place: &'static str,
    pub subroutines: Vec<(String, String)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RunShown {
    pub server: String,
    /// The ice in front of the Runner, once it is face up.
    pub ice: Option<IceShown>,
    pub at_ice: bool,
    pub encountering: bool,
    pub broken: Vec<bool>,
    pub ahead: usize,
}

#[derive(Clone, Debug, Serialize)]
pub struct Prompt {
    pub title: String,
    pub detail: String,
    pub options: Vec<Shown>,
}

/// One thing the player can pick.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Shown {
    pub label: String,
    pub detail: String,
    /// What it costs, and the unit.
    pub costs: Vec<(u32, &'static str)>,
    /// Where it belongs on the page.
    pub group: &'static str,
    /// The card it is about, if the page shows that card.
    pub card: Option<String>,
    /// What each subroutine would do if this were picked: `true` if broken.
    pub breaks: Option<Vec<bool>>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Ending {
    pub won: bool,
    pub title: &'static str,
    pub detail: String,
}

/// Something that happened, for the page to animate.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Beat {
    pub kind: &'static str,
    pub runner: bool,
    pub amount: u32,
    pub index: usize,
    pub titles: Vec<&'static str>,
    pub style: &'static str,
    pub ice: Option<IceShown>,
    pub server: String,
    /// A line to show the player, if it needs saying.
    pub say: String,
}

/// Turns ids into something JavaScript can compare.
pub fn id(id: icebreach_engine::ObjectId) -> String {
    serde_json::to_string(&id).unwrap_or_default()
}

pub fn card(card: Card) -> CardShown {
    CardShown {
        id: id(card.id),
        title: card.def.title,
        kind: text::kind(card.def),
        text: text::card(card.def),
        cost: card.def.cost,
        credits: 0,
        strength: card.def.strength(),
        style: text::style(card.def),
    }
}

pub fn installed(installed: &InstalledView) -> Option<CardShown> {
    let shown = card(installed.card.known?);
    Some(CardShown {
        credits: installed.credits,
        strength: installed.strength,
        ..shown
    })
}

/// Ice, if it is face up.
pub fn ice(installed: &InstalledView) -> Option<IceShown> {
    let card = installed.card.known.filter(|_| installed.faceup)?;
    Some(face_up_ice(card, installed.strength))
}

fn face_up_ice(card: Card, strength: Option<u32>) -> IceShown {
    IceShown {
        title: card.def.title,
        kind: text::kind(card.def),
        strength: strength.or(card.def.strength()).unwrap_or(0),
        place: text::place(card.def),
        subroutines: card.def.subroutines().map(text::subroutine).collect(),
    }
}

pub fn servers(view: &View) -> Vec<ServerShown> {
    let server = |server: &icebreach_engine::ServerView| ServerShown {
        name: text::server(server.id),
        remote: server.id.is_remote(),
        ice: server.ice.iter().map(ice).collect(),
        root: server.root.iter().map(|card| card.advancement).collect(),
    };
    view.servers.iter().map(server).collect()
}

pub fn run(view: &View) -> Option<RunShown> {
    let run = view.run.as_ref()?;
    let mut ices = view.servers.iter().flat_map(|server| &server.ice);
    let here = ices.find(|installed| Some(installed.card.id) == run.ice);
    Some(RunShown {
        server: text::server(run.server),
        ice: here.and_then(ice),
        at_ice: here.is_some(),
        encountering: run.encounter.is_some(),
        broken: run
            .encounter
            .as_ref()
            .map(|encounter| encounter.broken.clone())
            .unwrap_or_default(),
        ahead: run.ice_ahead,
    })
}

/// Turns an event the Runner may see into something to animate. `view` is how
/// things stood just after it.
pub fn beat(event: &Event, view: &View) -> Option<Beat> {
    let who = |side: Side| {
        if side == Side::Runner {
            "You"
        } else {
            "The Corp"
        }
    };
    let amount_of = |cards: &Cards| match cards {
        Cards::Known(cards) => cards.len(),
        Cards::Hidden(count) => *count,
    };
    let titles_of = |cards: &Cards| match cards {
        Cards::Known(cards) => titles(cards),
        Cards::Hidden(_) => Vec::new(),
    };
    let title = |card: &SeenCard| card.known.map(|card| card.def.title);
    let named = |server: ServerId| text::server(server);
    let plain = |kind, side: Side, amount| Beat {
        kind,
        runner: side == Side::Runner,
        amount,
        ..Beat::default()
    };
    let beat = match event {
        Event::CreditsGained { side, amount } => plain("credits_gained", *side, *amount),
        Event::CreditsTaken { side, amount, .. } => plain("credits_gained", *side, *amount),
        Event::CreditsSpent { side, amount } => plain("credits_spent", *side, *amount),
        Event::CreditsLost { side, amount } => plain("credits_spent", *side, *amount),
        Event::ClicksSpent { side, amount } | Event::ClicksLost { side, amount } => {
            plain("clicks_spent", *side, *amount)
        }
        Event::TurnBegan { side, .. } => Beat {
            say: if *side == Side::Corp {
                "The Corp's turn".to_owned()
            } else {
                "Your turn".to_owned()
            },
            ..plain("turn", *side, 0)
        },
        Event::Drew { side, cards } => Beat {
            titles: titles_of(cards),
            ..plain("drew", *side, u32::try_from(amount_of(cards)).ok()?)
        },
        Event::Played { side, card } => Beat {
            titles: vec![card.def.title],
            say: format!("{} played {}", who(*side), card.def.title),
            ..plain("played", *side, 0)
        },
        Event::Installed {
            side, card, ice, ..
        } => Beat {
            say: match (title(card), ice) {
                (Some(title), _) => format!("{} installed {title}", who(*side)),
                (None, true) => "The Corp installed new ice".to_owned(),
                (None, false) => "The Corp installed a card".to_owned(),
            },
            ..plain("installed", *side, u32::from(*ice))
        },
        Event::Rezzed { card } => Beat {
            ice: card
                .def
                .is_ice()
                .then(|| face_up_ice(*card, strength(view, *card))),
            titles: vec![card.def.title],
            ..plain("rezzed", Side::Corp, 0)
        },
        Event::Advanced { .. } => Beat {
            say: "The Corp advanced a card".to_owned(),
            ..plain("advanced", Side::Corp, 1)
        },
        Event::Scored { card, .. } => Beat {
            titles: vec![card.def.title],
            say: format!("The Corp scored {}", card.def.title),
            ..plain("scored", Side::Corp, 0)
        },
        Event::RunBegan { server } => Beat {
            server: named(*server),
            ..plain("run_began", Side::Runner, 0)
        },
        Event::IceApproached { .. } => plain("ice_approached", Side::Runner, 0),
        Event::IceEncountered { card } => Beat {
            ice: Some(face_up_ice(*card, strength(view, *card))),
            ..plain("ice_encountered", Side::Runner, 0)
        },
        Event::StrengthGained { card, amount } => Beat {
            titles: view
                .rig
                .iter()
                .filter(|installed| installed.card.id == *card)
                .filter_map(|installed| title(&installed.card))
                .collect(),
            ..plain("strength_gained", Side::Runner, *amount)
        },
        Event::SubroutineBroken { index, .. } => Beat {
            index: *index,
            ..plain("subroutine_broken", Side::Runner, 0)
        },
        Event::SubroutineResolved { card, index } => Beat {
            index: *index,
            say: card
                .def
                .subroutines()
                .nth(*index)
                .map(|effects| text::subroutine(effects).0)
                .unwrap_or_default(),
            ..plain("subroutine_fired", Side::Corp, 0)
        },
        Event::IcePassed { rezzed } => Beat {
            say: if *rezzed {
                String::new()
            } else {
                "The Corp let you walk past".to_owned()
            },
            ..plain("ice_passed", Side::Runner, u32::from(*rezzed))
        },
        Event::JackedOut => plain("jacked_out", Side::Runner, 0),
        Event::ServerApproached { server } => Beat {
            server: named(*server),
            ..plain("server_approached", Side::Runner, 0)
        },
        Event::RunSucceeded { server } => Beat {
            server: named(*server),
            say: "You're in".to_owned(),
            ..plain("run_succeeded", Side::Runner, 0)
        },
        Event::Accessed { card, .. } => Beat {
            titles: title(card).into_iter().collect(),
            ..plain("accessed", Side::Runner, 0)
        },
        Event::Stolen { card, .. } => Beat {
            titles: vec![card.def.title],
            ..plain("stolen", Side::Runner, 0)
        },
        Event::Trashed { side, card, .. } => Beat {
            titles: title(card).into_iter().collect(),
            ..plain("trashed", *side, 0)
        },
        Event::NetDamage { amount, cards } => Beat {
            titles: titles(cards),
            say: format!("You lost {}", list(&titles(cards))),
            ..plain("damage", Side::Runner, *amount)
        },
        Event::Discarded { side, cards } => Beat {
            titles: titles_of(cards),
            ..plain("discarded", *side, u32::try_from(amount_of(cards)).ok()?)
        },
        Event::RunEnded { successful, .. } => Beat {
            say: if *successful {
                String::new()
            } else {
                "The run is over".to_owned()
            },
            ..plain("run_ended", Side::Runner, u32::from(*successful))
        },
        _ => return None,
    };
    Some(beat)
}

fn strength(view: &View, card: Card) -> Option<u32> {
    let mut ices = view.servers.iter().flat_map(|server| &server.ice);
    ices.find(|installed| installed.card.id == card.id)?
        .strength
}

fn titles(cards: &[Card]) -> Vec<&'static str> {
    cards.iter().map(|card| card.def.title).collect()
}

/// "A", "A and B", "A, B and C", or "nothing".
pub fn list(items: &[&str]) -> String {
    match items {
        [] => "nothing".to_owned(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}
