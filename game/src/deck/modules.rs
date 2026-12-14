//! One controller menu edits a service's responsibilities and their fittings.
use super::*;
use station::Structure;

fn catalog(service: &Structure) -> &'static [&'static str] {
    match service.kind {
        Kind::Frontend => &[
            "Dashboard",
            "Sign in",
            "Profile",
            "Search",
            "Navigation",
            "Onboarding",
            "Settings",
            "Notifications",
            "Checkout",
            "Reports",
            "Permissions",
            "Editor",
            "File upload",
            "Billing",
            "Arrivals",
            "Booking",
            "Activity",
            "Support",
        ],
        Kind::Backend => &[
            "API",
            "Authentication",
            "Accounts",
            "Payments",
            "Scheduling",
            "Notifications",
            "Search",
            "Analytics",
            "Storage",
            "Queue",
            "Monitoring",
            "AI",
            "Authorization",
            "Reservations",
            "Audit log",
            "Billing",
            "Webhooks",
            "Background jobs",
        ],
        Kind::Database if service.specialization == "Redis" => &[
            "Sessions",
            "Rate limits",
            "Availability",
            "Invalidation",
            "Cache expiry",
            "Eviction",
            "Key spaces",
            "Streams",
            "Pub/sub",
            "Locks",
            "Counters",
            "Replication",
            "Persistence",
            "Failover",
            "Queues",
            "Monitoring",
            "Leaderboards",
            "Deduplication",
        ],
        Kind::Database => &[
            "Users",
            "Accounts",
            "Orders",
            "Payments",
            "Catalog",
            "Berths",
            "Ships",
            "Reservations",
            "Audit log",
            "Indexes",
            "Migrations",
            "Backups",
            "Reporting",
            "Search",
            "Analytics",
            "Permissions",
            "Files",
            "Events",
        ],
    }
}

impl Page {
    pub fn is_workshop(self) -> bool {
        matches!(
            self,
            Self::Modules | Self::NewModule | Self::Refit(_) | Self::RemoveModule(_)
        )
    }
}

impl Choice {
    pub(super) fn module_edit(self, n: &Structure) -> Option<Edit> {
        match self {
            Self::Install(name, equipment) => Some(Edit::AddModule(
                n.id,
                Module {
                    name: name.into(),
                    equipment,
                },
            )),
            Self::Refit(i, equipment) => Some(Edit::RefitModule(
                n.id,
                n.modules.get(i)?.name.clone(),
                equipment,
            )),
            Self::Uninstall(i) => Some(Edit::RemoveModule(n.id, n.modules.get(i)?.name.clone())),
            _ => None,
        }
    }
}

impl Deck {
    pub fn equipment(&self) -> Equipment {
        Equipment::ALL[self.fitting]
    }

    pub(super) fn module_list(&mut self) {
        while self.page.is_workshop() && self.page != Page::Modules {
            self.back();
        }
        self.index = 0;
    }

    pub(super) fn module_rows(&self, n: &Structure) -> Vec<Row> {
        use Choice::*;
        let mut rows = vec![];
        match self.page {
            Page::Modules => {
                rows.push(Row::new(
                    "Add module",
                    format!("{} / {}", n.modules.len(), station::MAX_MODULES),
                    Open(Page::NewModule),
                ));
                for (i, m) in n.modules.iter().enumerate() {
                    rows.push(Row::new(&m.name, m.equipment.name(), Open(Page::Refit(i))));
                }
            }
            Page::NewModule => {
                for &name in catalog(n) {
                    if !n.has_module(name) {
                        rows.push(Row::new(name, "", Install(name, self.equipment())));
                    }
                }
            }
            Page::Refit(i) => {
                if let Some(module) = n.modules.get(i) {
                    for gear in Equipment::ALL {
                        let active = gear == module.equipment;
                        rows.push(Row::new(
                            gear.name(),
                            if active { "Installed" } else { "" },
                            if active { Back } else { Refit(i, gear) },
                        ));
                    }
                    rows.push(Row::new("Remove module", "", Open(Page::RemoveModule(i))));
                }
            }
            Page::RemoveModule(i) => {
                rows.push(Row::new("Keep module", "", Back));
                rows.push(Row::new("Remove module", "", Uninstall(i)));
            }
            _ => (),
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_service_can_install_refit_and_safely_remove_a_local_module() {
        let start = Station::default();
        for n in &start.structures {
            let mut s = start.clone();
            let mut d = Deck {
                page: Page::NewModule,
                ..default()
            };
            let rows = d.module_rows(n);
            assert!(rows.len() + n.modules.len() >= station::MAX_MODULES);
            assert!(rows.iter().all(|r| !n.has_module(&r.0)));
            let index = n.modules.len();
            for (page, row) in [
                (Page::NewModule, 0),
                (Page::Refit(index), 1),
                (Page::RemoveModule(index), 1),
            ] {
                d.page = page;
                let node = s.get(n.id).unwrap();
                let rows = d.module_rows(node);
                if matches!(page, Page::RemoveModule(_)) {
                    assert!(rows[0].2.module_edit(node).is_none());
                    assert_eq!(node.modules[index].equipment, Equipment::Solar);
                }
                let edit = rows[row].2.module_edit(node).unwrap();
                s.apply(station::Command {
                    revision: s.revision,
                    edit,
                })
                .unwrap();
            }
            assert_eq!(s.structures, start.structures);
            assert_eq!(s.links, start.links);
        }
    }
}
