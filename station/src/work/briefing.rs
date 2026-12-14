//! A model can choose product facts and suggest a next step. It cannot author
//! any display text. The technical handoff is a separate, server-only field.
use crate::project::Role;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

macro_rules! choices {
    ($name:ident { $($variant:ident => $label:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
        pub enum $name { $( $variant ),+ }

        impl $name {
            fn schema() -> Value {
                json!({"type":"string","enum":[$(stringify!($variant)),+]})
            }
            pub fn label(self) -> &'static str {
                match self { $( Self::$variant => $label ),+ }
            }
        }
    };
}

choices!(Advice {
    TestFirst => "Check the proposed behavior before deciding",
    TryInApp => "Walk through this in the preview",
    Revise => "Ask for changes before accepting",
    Coordinate => "Coordinate the affected services",
    Decide => "A product decision is needed",
    Investigate => "Investigate before continuing",
    ReadyForReview => "Ready for a product review",
    Blocked => "Work is blocked",
});

choices!(Coverage {
    Expanded => "New checks added",
    Preserved => "Existing checks preserved",
    Weakened => "Existing checks weakened or bypassed",
    Missing => "A required check is missing",
    Uncertain => "Coverage could not be established",
    Unrelated => "No test changes in scope",
});

choices!(Topic {
    Behavior => "Expected behavior",
    Access => "Access permissions",
    Privacy => "Private content",
    ProjectIsolation => "Project separation",
    SignIn => "Account access",
    Consent => "User consent",
    Persistence => "Saved work",
    Integrity => "Data integrity",
    History => "Change history",
    Concurrency => "Simultaneous edits",
    Usability => "Ease of use",
    Accessibility => "Accessibility",
    Layout => "Layout",
    Navigation => "Navigation",
    Speed => "Response time",
    Memory => "Memory use",
    OutputQuality => "Result quality",
    Accuracy => "Accuracy",
    Compatibility => "Compatibility",
    Reliability => "Reliability",
    Connections => "Service connections",
    Offline => "Offline operation",
    Dependencies => "Required packages",
    Cost => "Cost and credits",
    Recovery => "Recovery from failure",
    Security => "Security",
    Testing => "Test coverage",
    Rollout => "Release process",
});

choices!(Moment {
    General => "Across the feature",
    Startup => "At startup",
    FirstUse => "On first use",
    SignIn => "When signing in",
    SwitchContext => "When changing projects",
    Select => "When selecting content",
    Edit => "While editing",
    Undo => "On undo or redo",
    Rename => "When renaming",
    Delete => "When deleting",
    Save => "When saving",
    Load => "When reopening",
    Share => "When sharing",
    Invite => "When inviting people",
    Review => "Before accepting a result",
    Cancel => "When canceling",
    Retry => "When retrying",
    LateResult => "When a reply arrives late",
    Import => "During import",
    Export => "During export",
    Generate => "During generation",
    Preview => "In the preview",
    Validate => "When checking input",
    SlowNetwork => "On a slow connection",
    Offline => "Without a connection",
    Upgrade => "During an upgrade",
    Background => "During background work",
    UnderLoad => "Under load",
    Failure => "If a step fails",
    SmallScreen => "On a smaller screen",
});

choices!(Assessment {
    Concern => "Risk",
    Regression => "Regression",
    Missing => "Missing",
    Changed => "Changed",
    Added => "Added",
    Preserved => "Preserved",
    Addressed => "Addressed",
    Unverified => "Unverified",
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub topic: Topic,
    pub moment: Moment,
    pub assessment: Assessment,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub advice: Advice,
    pub coverage: Coverage,
    pub findings: Vec<Finding>,
    pub teams: Vec<Role>,
}

impl Card {
    pub fn response_schema() -> Value {
        let finding = json!({
            "type":"object", "additionalProperties":false,
            "required":["topic","moment","assessment"],
            "properties":{
                "topic":Topic::schema(), "moment":Moment::schema(), "assessment":Assessment::schema()
            }
        });
        let card = json!({
            "type":"object", "additionalProperties":false,
            "required":["advice","coverage","findings","teams"],
            "properties":{
                "advice":Advice::schema(), "coverage":Coverage::schema(),
                "findings":{"type":"array","items":finding},
                "teams":{"type":"array","items":{"type":"string","enum":Role::ALL}}
            }
        });
        json!({
            "type":"object", "additionalProperties":false,
            "required":["card","handoff"],
            "properties":{
                "card":card,
                "handoff":{"type":"string","description":"Private technical handoff to the next agent"}
            }
        })
    }

    pub fn from_reply(text: &str) -> Option<Self> {
        #[derive(Deserialize)]
        struct Reply {
            card: Card,
        }
        let mut card = serde_json::from_str::<Reply>(text).ok()?.card;
        card.findings.truncate(6);
        card.teams.sort_unstable();
        card.teams.dedup();
        Some(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_free_form_text_is_part_of_a_card() {
        let mut value = json!({
            "card":{"advice":"Revise","coverage":"Weakened","teams":["Web","Web"],
                "findings":[{"topic":"Privacy","moment":"Undo","assessment":"Concern"}]},
            "handoff":"private conversation"
        });
        let card = Card::from_reply(&value.to_string()).unwrap();
        assert_eq!(card.teams, [Role::Web]);
        assert_eq!(card.findings[0].moment, Moment::Undo);
        assert!(!serde_json::to_string(&card).unwrap().contains("private"));
        value["card"]["findings"][0]["topic"] = "private path".into();
        assert!(Card::from_reply(&value.to_string()).is_none());
        assert!(Card::from_reply("legacy technical report").is_none());
    }
}
