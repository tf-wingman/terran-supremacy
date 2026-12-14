//! Internal software modules belong to one service. Only services have graph IDs.
use crate::{Structure, valid_text};
use serde::{Deserialize, Serialize};

pub const MAX_MODULES: usize = 16;

/// Cosmetic hardware can be changed without changing a software responsibility.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum Equipment {
    Dish,
    Solar,
    Radiator,
}

impl Equipment {
    pub const ALL: [Self; 3] = [Self::Dish, Self::Solar, Self::Radiator];
    pub fn name(self) -> &'static str {
        match self {
            Self::Dish => "Radar dish",
            Self::Solar => "Solar array",
            Self::Radiator => "Cooling radiator",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub equipment: Equipment,
}

impl Structure {
    pub fn has_module(&self, name: &str) -> bool {
        self.module_index(name).is_ok()
    }

    pub(super) fn module_index(&self, name: &str) -> Result<usize, &'static str> {
        self.modules
            .iter()
            .position(|m| m.name.eq_ignore_ascii_case(name))
            .ok_or("Module no longer exists")
    }

    pub(super) fn add_module(&mut self, mut section: Module) -> Result<(), &'static str> {
        if self.modules.len() >= MAX_MODULES {
            return Err("Service module limit reached");
        }
        if !valid_text(&section.name, 32) {
            return Err("Choose a module name of 1 to 32 characters");
        }
        section.name = section.name.trim().to_owned();
        if self.has_module(&section.name) {
            return Err("This service already contains that module");
        }
        self.modules.push(section);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Edit, Station};

    fn add(id: u32, name: &str) -> Edit {
        Edit::AddModule(
            id,
            Module {
                name: name.into(),
                equipment: Equipment::Dish,
            },
        )
    }

    #[test]
    fn module_edits_are_local_to_one_service_and_use_no_route_ids() {
        let mut city = Station::default();
        let before = city.clone();
        for edit in [
            add(1, " Billing "),
            add(2, "Billing"),
            Edit::RefitModule(1, "Billing".into(), Equipment::Solar),
        ] {
            city.apply(Command {
                revision: city.revision,
                edit,
            })
            .unwrap();
        }
        assert_eq!(city.revision, 3);
        let head = city.get(1).unwrap().modules.last().unwrap();
        assert_eq!(head.name, "Billing");
        assert_eq!(head.equipment, Equipment::Solar);
        assert_eq!(
            city.get(2).unwrap().modules.last().unwrap().equipment,
            Equipment::Dish
        );
        assert_eq!(city.next_structure_id(), before.next_structure_id());
        assert_eq!(city.links, before.links);
        assert_eq!(city.structures.len(), before.structures.len());
        let mut loaded: Station =
            serde_json::from_value(serde_json::to_value(&city).unwrap()).unwrap();
        assert_eq!(loaded, city);
        loaded
            .edit(Edit::RemoveModule(1, "Billing".into()))
            .unwrap();
        assert_eq!(loaded.get(1), before.get(1));
        assert!(loaded.get(2).unwrap().has_module("Billing"));
    }

    #[test]
    fn invalid_module_edits_leave_the_station_untouched() {
        let mut city = Station::default();
        city.edit(add(1, "Billing")).unwrap();
        let before = city.clone();
        for edit in [
            add(1, " "),
            add(1, " billing"),
            add(404, "Billing"),
            add(1, "Bad\nName"),
            Edit::RemoveModule(1, "absent".into()),
            Edit::RefitModule(1, "absent".into(), Equipment::Radiator),
        ] {
            assert!(
                city.apply(Command {
                    revision: city.revision,
                    edit
                })
                .is_err()
            );
            assert_eq!(city, before);
        }
        let mut old = serde_json::to_value(&before).unwrap();
        old["structures"][0]
            .as_object_mut()
            .unwrap()
            .remove("modules");
        let loaded: Station = serde_json::from_value(old).unwrap();
        assert!(loaded.get(1).unwrap().modules.is_empty());
    }
}
