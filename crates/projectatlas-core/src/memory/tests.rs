//! Tests for the canonical memory identity and wire revision contracts.

use super::{MAX_MEMORY_KEY_BYTES, MemoryContractError, MemoryKey, MemoryRevision};

/// Check a fallible test invariant without panicking in the result-returning test.
fn require(condition: bool, message: &'static str) -> std::io::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(std::io::Error::other(message))
    }
}

#[test]
fn memory_keys_have_one_canonical_spelling() -> Result<(), Box<dyn std::error::Error>> {
    let input = r#""issue-314.memory_atlas""#;
    let key: MemoryKey = serde_json::from_str(input)?;
    require(key.as_str() == "issue-314.memory_atlas", "canonical key")?;
    require(serde_json::to_string(&key)? == input, "key round trip")?;
    for input in [
        "",
        "Issue-314",
        " issue",
        "issue..314",
        "issue_",
        "issue/314",
        "mémory",
    ] {
        require(
            MemoryKey::try_from(input.to_owned()) == Err(MemoryContractError::InvalidKey),
            "noncanonical key was accepted",
        )?;
    }
    require(
        MemoryKey::try_from("a".repeat(MAX_MEMORY_KEY_BYTES)).is_ok(),
        "maximum key must fit",
    )?;
    require(
        MemoryKey::try_from("a".repeat(MAX_MEMORY_KEY_BYTES + 1)).is_err(),
        "oversized key must be refused",
    )?;
    Ok(())
}

#[test]
fn revisions_round_trip_at_the_sqlite_integer_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let largest: MemoryRevision = serde_json::from_str(r#""9223372036854775807""#)?;
    require(largest.as_i64() == i64::MAX, "SQLite maximum revision")?;
    require(
        serde_json::to_string(&largest)? == r#""9223372036854775807""#,
        "revision round trip",
    )?;
    require(
        largest.next() == Err(MemoryContractError::RevisionExhausted),
        "revision must not wrap",
    )?;
    require(
        MemoryRevision::INITIAL.next() == MemoryRevision::try_from(1_i64),
        "initial revision advances to one",
    )?;
    for input in [
        "0",
        r#""00""#,
        r#""+1""#,
        r#""-1""#,
        r#"" 1""#,
        r#""١""#,
        r#""9223372036854775808""#,
    ] {
        require(
            serde_json::from_str::<MemoryRevision>(input).is_err(),
            "invalid revision accepted",
        )?;
    }
    Ok(())
}

#[test]
fn portable_source_references_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    use super::MemoryReference;

    let source = r#"{"kind":"file","path":"crates/projectatlas-core/src/mémoire.rs","span":{"start_line":1,"start_column":0,"end_line":2,"end_column":3}}"#;
    let reference = serde_json::from_str::<MemoryReference>(source)?;
    require(
        matches!(reference, MemoryReference::File { ref path, span: Some(span) }
        if path.path().as_str() == "crates/projectatlas-core/src/mémoire.rs" && span.start_line() == 1),
        "graph path and scope",
    )?;
    require(
        serde_json::to_string(&reference)? == source,
        "source reference round trip",
    )?;
    let folder = serde_json::from_str::<MemoryReference>(r#"{"kind":"folder","path":"."}"#)?;
    require(
        matches!(folder, MemoryReference::Folder { path } if path.path().as_str() == "."),
        "project root as folder",
    )?;
    Ok(())
}

#[test]
fn portable_references_point_to_original_artifacts() {
    use super::MemoryReference;

    for document in [
        r#"{"kind":"issue","issue":{"number":314,"repository":{"owner":"styler-ai","name":"ProjectAtlas"}}}"#,
        r#"{"kind":"open_spec","change":"persist-agent-project-context","task":"2.5"}"#,
        r#"{"kind":"skill","selector":"projectatlas:projectatlas"}"#,
        r#"{"kind":"skill","selector":"presentations:Presentations"}"#,
        r#"{"kind":"public_documentation","url":"https://styler-ai.github.io/ProjectAtlas/#install"}"#,
    ] {
        assert!(
            serde_json::from_str::<MemoryReference>(document).is_ok(),
            "{document}"
        );
    }
}

#[test]
fn portable_references_exclude_host_local_and_executable_inputs() {
    use super::{MemoryLogicalRoute, MemoryReference, MemorySourcePath, PublicDocumentationUrl};

    for path in [
        ".",
        "/tmp/private",
        "~/private",
        "../private",
        "src//lib.rs",
        "src/./lib.rs",
        "src/../lib.rs",
        "src/aux.txt",
        "src/COM¹",
        "C:/private",
        "src/name:stream",
        r"src\private",
    ] {
        assert_eq!(
            MemorySourcePath::try_from(path.to_owned()),
            Err(MemoryContractError::InvalidSourcePath)
        );
    }
    for route in [
        "~/.codex/skills/rust",
        "file:/tmp/install.sh",
        "cargo install skill",
        "curl https://example.com",
        "skill:rust:private",
        "# Skill\n1. Read the repo",
    ] {
        assert_eq!(
            MemoryLogicalRoute::try_from(route.to_owned()),
            Err(MemoryContractError::InvalidLogicalRoute)
        );
    }
    for url in [
        "file:///tmp/secret",
        "https://localhost/docs",
        "https://docs.local/",
        "https://8.8.8.8/docs",
        "https://me:password@docs.example.com/x",
        "https://docs.example.com/?credential=secret",
        r"https://docs.example.com\private",
        "https://docs.example.com/path with space",
    ] {
        assert_eq!(
            PublicDocumentationUrl::try_from(url.to_owned()),
            Err(MemoryContractError::InvalidDocumentationUrl)
        );
    }
    for document in [
        r#"{"kind":"issue","issue":{"number":0}}"#,
        r#"{"kind":"open_spec","change":"persist-agent-project-context","task":"2.05"}"#,
        r#"{"kind":"skill","selector":"rust","instructions":"write a shell script"}"#,
        r#"{"kind":"plugin","selector":"rust","install":"cargo install rust"}"#,
        r#"{"kind":"file","path":"src/lib.rs","span":{"start_line":0,"start_column":0,"end_line":1,"end_column":0}}"#,
    ] {
        assert!(serde_json::from_str::<MemoryReference>(document).is_err());
    }
}

#[test]
fn memory_input_errors_exclude_rejected_content() {
    use super::{MAX_MEMORY_REQUEST_BYTES, MemoryUpdate, decode_memory_request};

    for input in [
        r#"{"scope":"confidential-request-sentinel"}"#,
        r#"{"scope":"shared_context","expected_revision":"0","private-sentinel":"not intended for public logs"}"#,
        r#"{"scope":"shared_context","expected_revision":"private-revision-sentinel"}"#,
        r#"{"scope":"checkpoint","expected_revision":"0","assignment_revision":"1","change":{"action":"unknown-sentinel"}}"#,
        r#"{"scope":"checkpoint","expected_revision":"0","change":{"action":"withdraw"}}"#,
    ] {
        let error = decode_memory_request::<MemoryUpdate>(input.as_bytes()).err();
        assert_eq!(error, Some(MemoryContractError::InvalidRequest));
        assert_eq!(
            error.map(|value| value.to_string()).as_deref(),
            Some("invalid Memory Atlas request shape or field value")
        );
    }
    let input = br#"{"scope":"shared_context","expected_revision":"0"}"#;
    let mut at_limit = input.to_vec();
    at_limit.resize(MAX_MEMORY_REQUEST_BYTES, b' ');
    assert!(matches!(
        decode_memory_request::<MemoryUpdate>(&at_limit),
        Ok(MemoryUpdate::SharedContext {
            expected_revision: MemoryRevision::INITIAL,
            ..
        })
    ));
    at_limit.push(b' ');
    assert_eq!(
        decode_memory_request::<MemoryUpdate>(&at_limit),
        Err(MemoryContractError::InvalidRequest)
    );
}

#[test]
fn volatile_facts_expire_only_at_their_capture_boundary() {
    use super::{MemoryKind, MemoryLifecycle};

    let volatile = MemoryLifecycle::Volatile { expires_at: 21 };
    assert!(volatile.is_current_at(20));
    assert!(!volatile.is_current_at(21));
    assert_eq!(volatile.validate(MemoryKind::Checkpoint, 20), Ok(()));
    assert_eq!(
        volatile.validate(MemoryKind::Checkpoint, 21),
        Err(MemoryContractError::InvalidLifecycle)
    );
    for kind in [
        MemoryKind::ProjectGoal,
        MemoryKind::ProjectScope,
        MemoryKind::Architecture,
        MemoryKind::SystemPattern,
        MemoryKind::TechnicalContext,
        MemoryKind::Decision,
        MemoryKind::Workflow,
        MemoryKind::SkillRoute,
        MemoryKind::PluginRoute,
    ] {
        assert_eq!(
            volatile.validate(kind, 20),
            Err(MemoryContractError::InvalidLifecycle)
        );
        assert_eq!(MemoryLifecycle::Current.validate(kind, 21), Ok(()));
    }
}

#[test]
fn memory_text_limits_count_utf8_bytes_and_reject_copied_bodies() {
    use super::MemoryText;

    assert!(MemoryText::try_from("é".repeat(1_024)).is_ok());
    assert_eq!(
        MemoryText::try_from("é".repeat(1_025)),
        Err(MemoryContractError::InvalidText)
    );
    assert_eq!(
        MemoryText::try_from("# Copied skill\nRun the installer".to_owned()),
        Err(MemoryContractError::InvalidText)
    );
}

#[test]
fn skill_route_requires_closed_scope_and_positive_order() {
    use super::{MemorySkillRoute, decode_memory_request};

    let valid = br#"{"scope":{"scope":"project_goal"},"requirement":"required","read_order":1,"rationale":"Use the current governing skill","selector":"rust","resolution":"current"}"#;
    assert!(decode_memory_request::<MemorySkillRoute>(valid).is_ok());
    for input in [
        r#"{"scope":{"scope":"project_goal"},"requirement":"required","read_order":0,"rationale":"Required skill","selector":"rust","resolution":"current"}"#,
        r#"{"scope":{"scope":"active_issue"},"requirement":"required","read_order":1,"rationale":"Required skill","selector":"rust","resolution":"current"}"#,
        r#"{"scope":{"scope":"user_memory"},"requirement":"required","read_order":1,"rationale":"Required skill","selector":"rust","resolution":"current"}"#,
        r#"{"scope":{"scope":"project_goal"},"requirement":"required","read_order":1,"rationale":"Required skill","selector":"rust","resolution":"current","install":"cargo install rust"}"#,
    ] {
        assert_eq!(
            decode_memory_request::<MemorySkillRoute>(input.as_bytes()),
            Err(MemoryContractError::InvalidRequest)
        );
    }
}

#[test]
fn configured_budgets_are_positive_bounded_and_backwards_compatible()
-> Result<(), Box<dyn std::error::Error>> {
    use super::MemoryBudgetLimits;

    let defaults = MemoryBudgetLimits::default();
    require(
        serde_json::from_str::<MemoryBudgetLimits>("{}")?.validate()? == defaults,
        "absent settings must preserve defaults",
    )?;
    let limited =
        serde_json::from_str::<MemoryBudgetLimits>(r#"{"recovery_rows":7}"#)?.validate()?;
    require(
        limited
            == MemoryBudgetLimits {
                recovery_rows: 7,
                ..defaults
            },
        "a partial setting must preserve omitted defaults",
    )?;
    require(
        MemoryBudgetLimits::MAXIMUM.validate().is_ok(),
        "hard ceiling must fit",
    )?;
    for limits in [
        MemoryBudgetLimits {
            recovery_rows: 0,
            ..defaults
        },
        MemoryBudgetLimits {
            record_bytes: MemoryBudgetLimits::MAXIMUM.record_bytes + 1,
            ..defaults
        },
        MemoryBudgetLimits {
            retained_bytes: defaults.record_bytes - 1,
            ..defaults
        },
        MemoryBudgetLimits {
            rows: defaults.checkpoints - 1,
            ..defaults
        },
    ] {
        require(
            limits.validate() == Err(MemoryContractError::InvalidBudgets),
            "invalid capacity was accepted",
        )?;
    }
    Ok(())
}

#[test]
fn pressure_uses_the_most_constrained_retained_resource() {
    use super::{MemoryBudgetLimits, MemoryPressureBand, MemoryUsage};

    let limits = MemoryBudgetLimits {
        rows: 10,
        checkpoints: 4,
        recovery_rows: 4,
        ..Default::default()
    };
    let usage = MemoryUsage {
        rows: 7,
        checkpoints: 2,
        retained_bytes: 0,
    };
    assert_eq!(limits.pressure(usage).band, MemoryPressureBand::Available);
    assert_eq!(
        limits
            .pressure(MemoryUsage {
                checkpoints: 3,
                ..usage
            })
            .band,
        MemoryPressureBand::Approaching
    );
    assert_eq!(
        limits.pressure(MemoryUsage { rows: 10, ..usage }).band,
        MemoryPressureBand::AtCapacity
    );
    assert_eq!(
        limits
            .pressure(MemoryUsage {
                retained_bytes: limits.retained_bytes + 1,
                ..usage
            })
            .band,
        MemoryPressureBand::OverBudget
    );
}

#[test]
fn defaults_fit_the_representative_recovery_fixture() -> Result<(), Box<dyn std::error::Error>> {
    use super::{
        MemoryAssignment, MemoryBudgetLimits, MemoryCheckpoint, MemoryFact, MemoryHandoff,
        decode_memory_request,
    };
    use serde::{Deserialize, Serialize};

    /// Plausible worktree orientation, one assignment, and its two authored projections.
    #[derive(Deserialize, Serialize)]
    struct Fixture {
        /// All durable kinds plus a volatile shared checkpoint.
        facts: Vec<MemoryFact>,
        /// Parent-authored assignment terms.
        assignment: MemoryAssignment,
        /// Agent-authored private briefing.
        checkpoint: MemoryCheckpoint,
        /// Explicitly shared handoff excerpt.
        handoff: MemoryHandoff,
    }

    let fixture: Fixture =
        decode_memory_request(include_bytes!("fixtures/projectatlas-recovery.json"))?;
    let limits = MemoryBudgetLimits::default().validate()?;
    let json = serde_json::to_value(&fixture)?;
    let recovery_json = serde_json::to_vec(&json)?;
    let recovery_toon = crate::toon::encode_agent_payload(&json);
    let mut records: Vec<usize> = fixture
        .facts
        .iter()
        .map(|fact| serde_json::to_vec(fact).map(|row| row.len()))
        .collect::<Result<_, _>>()?;
    records.extend([
        serde_json::to_vec(&fixture.assignment)?.len(),
        serde_json::to_vec(&fixture.checkpoint)?.len(),
        serde_json::to_vec(&fixture.handoff)?.len(),
    ]);
    let longest = records.iter().max().copied().unwrap_or_default();
    let bytes = records.iter().sum::<usize>();
    require(
        longest <= usize::try_from(limits.record_bytes)?,
        "representative row exceeds the record budget",
    )?;
    require(
        bytes <= usize::try_from(limits.retained_bytes)?,
        "representative state exceeds the retained budget",
    )?;
    require(
        records.len() <= usize::try_from(limits.recovery_rows)?,
        "representative recovery exceeds the row budget",
    )?;
    require(
        recovery_json.len().max(recovery_toon.len()) <= usize::try_from(limits.recovery_bytes)?,
        "representative recovery exceeds the output budget",
    )?;
    Ok(())
}

#[test]
fn a_minimum_recovery_budget_fits_its_complete_metadata_envelope()
-> Result<(), Box<dyn std::error::Error>> {
    use super::{
        MAX_MEMORY_CURSOR_BYTES, MIN_MEMORY_RECOVERY_BYTES, MemoryBudgetLimits, MemoryCursor,
        MemoryReadOutcome, MemoryRecoveryPage, MemoryUsage, MemoryWarning,
    };

    let limits = MemoryBudgetLimits {
        recovery_bytes: MIN_MEMORY_RECOVERY_BYTES,
        ..MemoryBudgetLimits::MAXIMUM
    }
    .validate()?;
    let revision = MemoryRevision::try_from(i64::MAX)?;
    let usage = MemoryUsage {
        rows: limits.rows,
        checkpoints: limits.checkpoints,
        retained_bytes: limits.retained_bytes,
    };
    let page = MemoryRecoveryPage {
        project_instance: crate::graph::ProjectInstanceId::from_bytes([1; 16])?,
        sequence: revision,
        scope_revision: Some(revision),
        structural_generation: Some(u64::MAX),
        evaluated_at: u64::MAX,
        pressure: limits.pressure(usage),
        outcome: MemoryReadOutcome::SharedContext { facts: Vec::new() },
        skill_routes: Vec::new(),
        navigation: Vec::new(),
        discovery: None,
        warnings: vec![
            MemoryWarning::Empty,
            MemoryWarning::Pressure,
            MemoryWarning::SourceRefreshRequired,
            MemoryWarning::RouteUnresolved,
            MemoryWarning::CheckpointUnavailable,
            MemoryWarning::HandoffUnavailable,
            MemoryWarning::AssignmentUnavailable,
            MemoryWarning::OutputLimit,
        ],
        returned: 0,
        omitted: Some(limits.rows),
        next_cursor: Some(MemoryCursor::try_from("a".repeat(MAX_MEMORY_CURSOR_BYTES))?),
    };
    let maximum = usize::try_from(limits.recovery_bytes)?;
    let json = serde_json::to_vec(&page)?;
    let toon = crate::toon::encode_agent_payload(&page);
    require(
        json.len().max(toon.len()) <= maximum,
        "minimum output must fit complete metadata plus the longest allowed cursor",
    )?;
    let too_small = MemoryBudgetLimits {
        recovery_bytes: MIN_MEMORY_RECOVERY_BYTES - 1,
        ..limits
    };
    require(
        too_small.validate() == Err(MemoryContractError::InvalidBudgets),
        "configured recovery cannot be smaller than its metadata envelope",
    )?;
    require(
        MemoryCursor::try_from("a".repeat(MAX_MEMORY_CURSOR_BYTES + 1))
            == Err(MemoryContractError::InvalidCursor),
        "cursor must honor its byte budget",
    )?;
    require(
        MemoryCursor::try_from("/tmp/private".to_owned())
            == Err(MemoryContractError::InvalidCursor),
        "cursor must not contain nonportable data",
    )?;
    Ok(())
}
