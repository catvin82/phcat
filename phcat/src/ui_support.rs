//! Pure render helpers + Bevy resource scaffolding for the phcat UI.
//!
//! MIRROR TYPES: the structs/enums in this module deliberately duplicate only the
//! *shape* of the engine data the UI needs, so the UI can be built and tested
//! before the engine's API freeze (task t10). They carry no engine dependency and
//! no Bevy dependency, which keeps them unit-testable with plain `cargo test`.
//!
//! MIRROR: replace with phcat_engine::* when t10 lands — `ToolResultMirror` ->
//! `phcat_engine::ToolResult`, `OutcomeMirror` -> `phcat_engine::Outcome`,
//! `WorldResMirror` -> `WorldRes(WorldState)`, `AiResMirror` -> `AiRes(Box<dyn Ai>)`.
//! `render_detail`'s logic is unchanged by that swap; only the type names move.
//!
//! The resource mirrors are scaffolding only: the Bevy `App` wires them up in a
//! later task, so nothing constructs them yet in this slice.
#![allow(dead_code)]

/// MIRROR: replace with phcat_engine::* when t10 lands.
///
/// Minimal view of a resolved tool call as the event log / detail panel needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResultMirror {
    /// What the AI said it was doing (shown verbatim in the detail panel).
    pub description: String,
    /// What the engine decided.
    pub outcome: OutcomeMirror,
    /// Engine-authored flavour line shown under the outcome.
    pub narrative_hint: String,
}

/// MIRROR: replace with phcat_engine::* when t10 lands.
///
/// `Error` holds `(field, error)` pairs, matching the `errors` array of
/// TOOL_SYSTEM.md's validation-failure JSON shape:
/// `{ "valid": false, "errors": [{ "field": "attacker", "error": "..." }] }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutcomeMirror {
    Combat(String),
    Diplomacy(String),
    Economy(String),
    Error(Vec<(String, String)>),
}

/// MIRROR: replace with phcat_engine::* when t10 lands.
///
/// Bevy resource wrapping the world state.
#[derive(Debug, Default)]
pub struct WorldResMirror {
    pub round: u32,
}

/// MIRROR: replace with phcat_engine::* when t10 lands.
///
/// Bevy resource wrapping the AI. The real resource holds `Box<dyn Ai>`; the
/// mirror only needs the label so the UI shell can compile and be laid out.
#[derive(Debug, Default)]
pub struct AiResMirror {
    pub name: String,
}

impl AiResMirror {
    /// Convenience constructor for the mirror resource.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// Render one resolved tool call for the event detail panel.
///
/// Every result contributes its description, its outcome (or, for
/// [`OutcomeMirror::Error`], every `field: error` pair), and its narrative hint.
/// Failed calls therefore always surface *all* validation errors, not just the
/// first one — the failed-call-display requirement.
pub fn render_detail(results: &[ToolResultMirror]) -> String {
    let mut out = String::new();
    for result in results {
        out.push_str(&result.description);
        out.push('\n');
        match &result.outcome {
            OutcomeMirror::Combat(detail)
            | OutcomeMirror::Diplomacy(detail)
            | OutcomeMirror::Economy(detail) => {
                out.push_str(detail);
                out.push('\n');
            }
            OutcomeMirror::Error(errors) => {
                for (field, error) in errors {
                    out.push_str(field);
                    out.push_str(": ");
                    out.push_str(error);
                    out.push('\n');
                }
            }
        }
        out.push_str(&result.narrative_hint);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(outcome: OutcomeMirror) -> ToolResultMirror {
        ToolResultMirror {
            description: "resolve_combat".into(),
            outcome,
            narrative_hint: "The banners move at dawn.".into(),
        }
    }

    #[test]
    fn render_detail_shows_errors() {
        let results = vec![result(OutcomeMirror::Error(vec![(
            "attacker".into(),
            "does not exist".into(),
        )]))];

        let rendered = render_detail(&results);

        assert!(
            rendered.contains("attacker: does not exist"),
            "expected field: error pair in output, got {rendered:?}"
        );
    }

    #[test]
    fn render_detail_shows_every_error_pair() {
        let results = vec![result(OutcomeMirror::Error(vec![
            ("attacker".into(), "does not exist".into()),
            ("attacker_strength".into(), "invalid value 'extreme'".into()),
        ]))];

        let rendered = render_detail(&results);

        assert!(rendered.contains("attacker: does not exist"), "{rendered:?}");
        assert!(
            rendered.contains("attacker_strength: invalid value 'extreme'"),
            "{rendered:?}"
        );
    }

    #[test]
    fn render_detail_lists_success() {
        let results = vec![
            result(OutcomeMirror::Combat("attacker wins the field".into())),
            result(OutcomeMirror::Diplomacy("relations improve".into())),
            result(OutcomeMirror::Economy("revenue +12".into())),
        ];

        let rendered = render_detail(&results);

        assert!(rendered.contains("attacker wins the field"), "{rendered:?}");
        assert!(rendered.contains("relations improve"), "{rendered:?}");
        assert!(rendered.contains("revenue +12"), "{rendered:?}");
        assert!(
            rendered.contains("The banners move at dawn."),
            "narrative hint missing: {rendered:?}"
        );
        assert_eq!(rendered.matches("resolve_combat").count(), 3, "{rendered:?}");
        assert!(!rendered.contains(':'), "no error pairs expected: {rendered:?}");
    }

    #[test]
    fn render_detail_of_no_results_is_empty() {
        assert_eq!(render_detail(&[]), "");
    }
}