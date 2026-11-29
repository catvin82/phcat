use crate::world::WorldState;

pub fn save_world(w: &WorldState) -> Result<String, serde_json::Error> {
    serde_json::to_string(w)
}

pub fn load_world(s: &str) -> Result<WorldState, serde_json::Error> {
    serde_json::from_str(s)
}

#[cfg(test)]
mod tests {
    use super::{load_world, save_world};
    use crate::ids::PolityId;
    use crate::world::{Polity, WorldState};

    #[test]
    fn save_load_roundtrips_exactly() {
        let mut w = WorldState::new(99);
        w.polities.push(Polity {
            id: PolityId("p".into()),
            name: "P".into(),
            color: [0.5, 0.5, 0.5],
            treasury: 123.45,
            tax_rate: 0.3,
            military_strength: 2.0,
        });
        w.rng_state = 12345;
        let s = save_world(&w).unwrap();
        let w2 = load_world(&s).unwrap();
        assert_eq!(w2.rng_state, 12345);
        assert_eq!(w2.polities[0].treasury, 123.45);
    }
}