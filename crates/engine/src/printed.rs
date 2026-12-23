//! What is printed on every card besides its text, from NetrunnerDB's data.
//! `tools/card_data.py` fetches it, so nobody has to type it in.

use std::sync::LazyLock;

use serde::Deserialize;

use crate::{CardType, Faction, IceKind, Side, Subtype};

static ALL: LazyLock<Vec<Printed>> = LazyLock::new(|| {
    let sets = [
        include_str!("../data/system_gateway.json"),
        include_str!("../data/elevation.json"),
        include_str!("../data/vantage_point.json"),
        include_str!("../data/rebellion_without_rehearsal.json"),
        include_str!("../data/the_automata_initiative.json"),
        include_str!("../data/parhelion.json"),
        include_str!("../data/midnight_sun.json"),
        include_str!("../data/uprising.json"),
        include_str!("../data/downfall.json"),
    ];
    let cards = |set| -> Vec<Printed> { serde_json::from_str(set).expect("the data is sound") };
    sets.into_iter().flat_map(cards).collect()
});

/// The printed facts of one card. A fact is there only if the card has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Printed {
    pub id: String,
    pub title: String,
    pub side: PrintedSide,
    pub faction: Faction,
    kind: Kind,
    #[serde(default)]
    pub subtypes: Vec<Subtype>,
    #[serde(default)]
    pub unique: bool,
    pub cost: Option<u32>,
    memory: Option<u32>,
    strength: Option<u32>,
    trash_cost: Option<u32>,
    requirement: Option<u32>,
    points: Option<u32>,
    minimum_deck_size: Option<usize>,
    #[serde(default)]
    pub base_link: u32,
    pub influence_limit: Option<u32>,
    pub influence: Option<u32>,
    pub deck_limit: usize,
    /// The card printed on the other side of this one.
    pub other_side: Option<String>,
    /// Whether this is the side a game does not start on.
    #[serde(default)]
    pub back: bool,
    pub artist: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PrintedSide {
    Corp,
    Runner,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    CorpIdentity,
    RunnerIdentity,
    Event,
    Hardware,
    Program,
    Resource,
    Operation,
    Agenda,
    Asset,
    Upgrade,
    Ice,
}

impl From<PrintedSide> for Side {
    fn from(side: PrintedSide) -> Self {
        match side {
            PrintedSide::Corp => Self::Corp,
            PrintedSide::Runner => Self::Runner,
        }
    }
}

impl Printed {
    /// The card with this id, which has to be in the data.
    pub fn find(id: &str) -> &'static Self {
        let card = ALL.iter().find(|card| card.id == id);
        card.unwrap_or_else(|| panic!("no set has a card called `{id}`"))
    }

    pub fn card_type(&self) -> CardType {
        let must = |fact: Option<u32>| {
            fact.unwrap_or_else(|| panic!("`{}` lacks something its type has", self.id))
        };
        match self.kind {
            Kind::CorpIdentity | Kind::RunnerIdentity => CardType::Identity {
                minimum_deck_size: self.minimum_deck_size.unwrap_or_default(),
            },
            Kind::Event => CardType::Event,
            Kind::Hardware => CardType::Hardware {
                console: self.subtypes.contains(&Subtype::Console),
            },
            Kind::Program => CardType::Program {
                memory: must(self.memory),
                strength: self.strength,
            },
            Kind::Resource => CardType::Resource,
            Kind::Operation => CardType::Operation {
                trash_cost: self.trash_cost,
            },
            Kind::Agenda => CardType::Agenda {
                // A card that works it out for itself has none printed.
                requirement: self.requirement.unwrap_or_default(),
                points: must(self.points),
            },
            Kind::Asset => CardType::Asset {
                trash_cost: must(self.trash_cost),
            },
            Kind::Upgrade => CardType::Upgrade {
                trash_cost: must(self.trash_cost),
            },
            Kind::Ice => CardType::Ice {
                kind: self.ice_kind(),
                strength: must(self.strength),
            },
        }
    }

    fn ice_kind(&self) -> IceKind {
        let mut kinds = self.subtypes.iter().filter_map(|s| s.ice_kind());
        kinds.next().unwrap_or(IceKind::Other)
    }
}
