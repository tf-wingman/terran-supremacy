//! A new software project starts without sample services or sample requirements.
use crate::{Id, Sky, Station};
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub requirements: Vec<String>,
}

impl Station {
    pub fn workspace() -> Self {
        Self {
            name: "Untitled project".into(),
            project: Some(Project::default()),
            revision: 0,
            sky: Sky::default(),
            structures: Vec::new(),
            links: Vec::new(),
            next_id: 1,
        }
    }

    pub(super) fn requirements_mut(
        &mut self,
        id: Option<Id>,
    ) -> Result<&mut Vec<String>, &'static str> {
        match id {
            Some(id) => Ok(&mut self.require(id)?.notes),
            None => Ok(&mut self.project.as_mut().ok_or("No project open")?.requirements),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Edit, Kind};

    #[test]
    fn requirements_have_distinct_project_and_service_scopes() {
        let mut city = Station::workspace();
        for edit in [
            Edit::ProjectName(" Aquarium ".into()),
            Edit::Requirement(None, "Track populations".into()),
            Edit::Add(Kind::Backend, "Python".into(), [0.; 3]),
            Edit::Requirement(Some(1), "Store daily samples".into()),
        ] {
            city.apply(Command {
                revision: city.revision,
                edit,
            })
            .unwrap();
        }
        let first = city.clone();
        for (revision, edit) in [
            (2, Edit::Forget(None, 0)),
            (4, Edit::Forget(Some(1), 1)),
            (4, Edit::ProjectName("".into())),
            (4, Edit::Requirement(None, "a\nb".into())),
        ] {
            assert!(city.apply(Command { revision, edit }).is_err());
            assert_eq!(city, first);
        }
        city.apply(Command {
            revision: 4,
            edit: Edit::Forget(None, 0),
        })
        .unwrap();
        assert_eq!(city.name, "Aquarium");
        assert!(city.project.as_ref().unwrap().requirements.is_empty());
        assert_eq!(city.get(1).unwrap().notes, ["Store daily samples"]);
    }

    #[test]
    fn existing_stations_round_trip_without_a_project() {
        let existing = Station::default();
        let value = serde_json::to_value(&existing).unwrap();
        assert!(value.get("project").is_none());
        assert_eq!(serde_json::from_value::<Station>(value).unwrap(), existing);
    }
}
