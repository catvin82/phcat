use serde::{Deserialize, Serialize};

use crate::ids::{PolityId, RegionId};
use crate::tools::ToolCall;
use crate::turn::GameEvent;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldState {
    pub date: String,
    pub round: u32,
    pub seed: u64,
    pub rng_state: u64,
    pub polities: Vec<Polity>,
    pub regions: Vec<Region>,
    pub relations: Vec<Relation>,
    pub events: Vec<GameEvent>,
    pub pending_tool_calls: Vec<ToolCall>,
    pub settings: GameSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Polity {
    pub id: PolityId,
    pub name: String,
    pub color: [f32; 3],
    pub treasury: f64,
    pub tax_rate: f32,
    pub military_strength: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: RegionId,
    pub owner: Option<PolityId>,
    pub terrain: Terrain,
    pub population: u32,
    pub fortification: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Terrain {
    Plains,
    Forest,
    Hills,
    Mountains,
    Naval,
    Urban,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub a: PolityId,
    pub b: PolityId,
    pub score: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameSettings {
    pub difficulty: Difficulty,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Difficulty {
    Casual,
    Normal,
    Hard,
    Expert,
    RuleBased,
}

impl WorldState {
    pub fn new(seed: u64) -> WorldState {
        WorldState {
            date: String::new(),
            round: 0,
            seed,
            rng_state: seed,
            polities: Vec::new(),
            regions: Vec::new(),
            relations: Vec::new(),
            events: Vec::new(),
            pending_tool_calls: Vec::new(),
            settings: GameSettings {
                difficulty: Difficulty::Normal,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WorldState;

    #[test]
    fn new_world_is_empty_and_seeded() {
        let w = WorldState::new(42);
        assert_eq!(w.seed, 42);
        assert!(w.polities.is_empty());
        assert_eq!(w.round, 0);
    }
}