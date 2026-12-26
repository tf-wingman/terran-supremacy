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

// Ordered, operator-facing actions. Even a compromised worker cannot insert
// a command or an instruction to visit an arbitrary URL into the controller.
choices!(Step {
    Open => "Open the app",
    Guest => "Start as a guest",
    SignIn => "Sign in",
    SignOut => "Sign out",
    OtherAccount => "Sign in as a different user",
    OtherMember => "Open as another project member",
    OtherWindow => "Open a second window",
    NewProject => "Create a project",
    SwitchProject => "Switch to another project",
    PreviousProject => "Return to the first project",
    SwitchTool => "Change tools",
    OpenLocal => "Open a local draft",
    NewDraft => "Create a new draft",
    OpenShared => "Open a shared document",
    Reopen => "Close and reopen it",
    Select => "Select part of the content",
    ChangeSelection => "Change the selection",
    Edit => "Edit the content",
    Replace => "Replace all visible content",
    Remove => "Remove an item",
    Rename => "Rename it",
    Move => "Change the order",
    Undo => "Undo",
    Redo => "Redo",
    Attach => "Attach a file",
    Import => "Import a file",
    Export => "Export a copy",
    Preview => "Preview the result",
    Share => "Choose Share",
    Confirm => "Confirm",
    Cancel => "Cancel",
    Wait => "Wait for completion",
    BeforeFinish => "Before the operation finishes",
    Save => "Save",
    Autosave => "Wait for autosave",
    Reload => "Reload the page",
    Review => "Check the review screen",
    History => "Open history",
    Compare => "Compare both versions",
    Retry => "Try again",
    Offline => "Work offline",
    Reconnect => "Reconnect",
    Resize => "Use a narrower window",
    Keyboard => "Use only the keyboard",
});

choices!(Effect {
    None => "Check the expected behavior",
    ExtraContent => "Unselected content is included",
    PrivateHistory => "A different person can see private history",
    WrongAccount => "An account sees someone else's work",
    WrongProject => "Content goes to a different project",
    WrongVersion => "An older version replaces a newer edit",
    WrongTarget => "The wrong item changes",
    LostDraft => "Unsaved work disappears",
    MissingEdit => "A saved change disappears",
    InvalidUndo => "Undo brings back unrelated content",
    MissingConsent => "A change happens without confirmation",
    InvalidSelection => "The selection changes unexpectedly",
    Duplicate => "The same action happens twice",
    Blocked => "The next step is unavailable",
    BrokenLayout => "A control is hidden or cut off",
    WrongStatus => "The status disagrees with the result",
    Inaccurate => "Content differs from the original",
    UnexpectedCost => "The balance changes unexpectedly",
    Unavailable => "The result cannot be opened",
    UnexpectedAccess => "A restricted action is allowed",
    NoFeedback => "Nothing explains what happened",
});

fn no_effect() -> Effect {
    Effect::None
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub topic: Topic,
    pub moment: Moment,
    pub assessment: Assessment,
    #[serde(default)]
    pub steps: Vec<Step>,
    #[serde(default = "no_effect")]
    pub effect: Effect,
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
            "required":["topic","moment","assessment","steps","effect"],
            "properties":{
                "topic":Topic::schema(), "moment":Moment::schema(), "assessment":Assessment::schema(),
                "steps":{"type":"array","items":Step::schema()}, "effect":Effect::schema()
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
        for finding in &mut card.findings {
            finding.steps.truncate(7);
        }
        card.teams.sort_unstable();
        card.teams.dedup();
        Some(card)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visible_walkthroughs_accept_only_known_actions_and_consequences() {
        let mut response = json!({
            "card":{"advice":"Revise","coverage":"Expanded","teams":["Web"],
                "findings":[{"topic":"Privacy","moment":"Save","assessment":"Concern",
                    "steps":["OpenLocal","Edit","Replace","Share","Confirm","OpenShared","Undo","Redo"],
                    "effect":"ExtraContent"}]},
            "handoff":"private evidence"
        });
        let card = Card::from_reply(&response.to_string()).unwrap();
        assert_eq!(card.findings[0].steps.len(), 7);
        assert_eq!(card.findings[0].steps[0], Step::OpenLocal);
        assert_eq!(card.findings[0].effect, Effect::ExtraContent);
        response["card"]["findings"][0]["steps"][0] = "untrusted output".into();
        assert!(Card::from_reply(&response.to_string()).is_none());
    }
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
