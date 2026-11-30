use crate::rng::SeededRng;
use crate::tools::ToolResult;
use crate::world::WorldState;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameEvent {
    pub id: u64,
    pub round: u32,
    pub narrative: String,
    pub results: Vec<ToolResult>,
    pub framing: EventFraming,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventFraming {
    pub ongoing_tensions: String,
    pub player_opportunities: String,
    pub risk_factors: String,
}

impl WorldState {
    pub fn advance_empty_turn(&mut self) -> GameEvent {
        self.round += 1;
        let mut rng = SeededRng::new(self.rng_state);
        rng.next_u64();
        self.rng_state = rng.state();
        let event = GameEvent {
            id: self.round as u64,
            round: self.round,
            narrative: "An uneventful turn passes.".to_string(),
            results: Vec::new(),
            framing: EventFraming {
                ongoing_tensions: String::new(),
                player_opportunities: String::new(),
                risk_factors: String::new(),
            },
        };
        self.events.push(event.clone());
        event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_turn_does_not_panic_and_logs_event() {
        let mut w = WorldState::new(1);
        let e = w.advance_empty_turn();
        assert_eq!(w.round, 1);
        assert_eq!(w.events.len(), 1);
        assert_eq!(e.round, 1);
    }

    #[test]
    fn advancing_3_turns_yields_3_events() {
        let mut w = WorldState::new(1);
        w.advance_empty_turn();
        w.advance_empty_turn();
        w.advance_empty_turn();
        assert_eq!(w.round, 3);
        assert_eq!(w.events.len(), 3);
    }
}