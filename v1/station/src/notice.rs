//! Only operator messages with known wording may cross into the HUD.
//! Agent output, transport failures and system errors remain private.
pub fn operator(input: Option<&str>, fallback: &'static str) -> &'static str {
    const CONFLICT: &str = "Another change overlaps this proposal. Ask the team to revise it.";
    const EXTERNAL: &str = "The project changed outside Terran. Your work has been preserved.";
    const KNOWN: &[&str] = &[
        CONFLICT,
        EXTERNAL,
        "Choose a name of 1 to 32 characters",
        "Choose a module name of 1 to 32 characters",
        "Choose a project name of 1 to 48 characters",
        "Choose another structure",
        "Move farther from nearby structures",
        "Notes must be 1 to 500 characters",
        "Note limit reached",
        "Module note limit reached",
        "Outside the construction zone",
        "Requirement no longer exists",
        "Route already exists",
        "Route capacity reached",
        "Route no longer exists",
        "Station capacity reached",
        "Station changed. Review and retry",
        "Browser review changed. Check the version and rule again.",
        "Architecture changed. Review the selection",
        "Service module limit reached",
        "This service already contains that module",
        "This service is already connected",
        "This scope is busy. Choose another service",
        "All worker slots are busy",
        "Wait for the Docker operation to complete",
        "Record at least one requirement before starting Codex",
        "Select an available Codex model and effort",
        "Dock a project service first",
        "Choose an existing service connection",
        "Use one short instruction of up to 500 characters",
        "That report is unavailable in the current project. Select another check.",
        "Select a completed research report from this build",
        "Proposal already decided",
        "Choose a pending proposal",
        "This proposal is no longer available",
        "Revise with the original team",
        "Proposal no longer matches this assignment",
        "The voice service needs a speech model",
        "No speech detected",
        "Try a shorter, clearer sentence",
        "Record between 0.25 and 30 seconds",
        "Transcription busy",
        "Agent timed out",
        "Check the local Codex installation and sign-in",
        "Report not found",
        "No workbench",
        "Select this service again",
        "Run ended",
    ];
    match input.unwrap_or_default() {
        s if s.starts_with("Conflict in ") => CONFLICT,
        "Use an empty or IDE-managed project folder"
        | "Files missing from the project directory" => EXTERNAL,
        s if s.starts_with("External change to ") || s.starts_with("Unmanaged directory ") => {
            EXTERNAL
        }
        "Set TERRAN_WHISPER_MODEL on the station service" => {
            "The voice service needs a speech model"
        }
        "Structure no longer exists" | "Module no longer exists" | "Service no longer exists" => {
            "Select this service again"
        }
        message => KNOWN
            .iter()
            .copied()
            .find(|&s| s == message)
            .unwrap_or(fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unexpected_text_never_becomes_a_player_message_even_with_a_trusted_prefix() {
        for s in [
            "No speech detected\nprivate",
            "query failed: private",
            "private",
            "Proposal already decided private",
        ] {
            assert_eq!(operator(Some(s), "Unknown"), "Unknown");
        }
        for s in [
            "Conflict in private",
            "Unmanaged directory private",
            "External change to private",
        ] {
            let safe = operator(Some(s), "Unknown");
            assert!(!safe.contains("private"));
            assert_eq!(operator(Some(safe), "Unknown"), safe);
        }
        assert_eq!(
            operator(Some("No speech detected"), "Unknown"),
            "No speech detected"
        );
        assert_eq!(operator(None, "Unknown"), "Unknown");
    }
}
