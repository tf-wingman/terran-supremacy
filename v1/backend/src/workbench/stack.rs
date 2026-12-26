//! Build the container topology from software roles, never from model-provided
//! Compose flags, bind mounts or credentials.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use station::{Station, project::Role};
use std::collections::BTreeSet;

pub const CONTRACT: &str = r#"Terran generates Docker Compose from connected services. Do not write Compose.
Each application Dockerfile builds with the entire project root as context, so COPY paths start with their source directory. No host installs, mounts, cloud keys or commands. Use Linux containers. Keep the images self-contained, non-privileged and suitable for running without Linux capabilities. Install dependencies during image build. Never bake in credentials.
Web: frontend/Dockerfile builds the TypeScript browser application with Node 24. Serve on 0.0.0.0:8080. Use a same-origin proxy for /api including streaming if used to http://api:8000. Handle deep links. Check types in the build. Use a server that needs no elevated permissions.
API: backend/Dockerfile, Python 3.13, working directory /app, listen 0.0.0.0:8000. Provide GET /api/health returning 200 when ready. Include /app/backend/check.py, an executable Python test script exercising real public workflows via WEB_URL (http://web:8080) on a disposable complete stack. Exit nonzero on failure.
Worker if present: worker/Dockerfile runs a separate long-lived Python process. It can copy shared backend code. Use the same protocols and data model. Do not start another worker inside the API.
Connected services receive DATABASE_URL (postgresql://...@postgres:5432/app), REDIS_URL (redis://redis:6379/0) as applicable. API and worker share MEDIA_DIR=/media on a private volume. Prefer OS-safe generated file keys. PostgreSQL 18 executes backend/db/*.sql on first start. Keep one canonical schema named for the product directly there, and a frozen initial snapshot and ordered upgrades in a migrations subdirectory. Use domain schemas, singular snake_case tables, uuidv7(), timestamptz, lifecycle fields, foreign keys, checks, stable lookup IDs and indices. Use exact decimals for fractional balances. Plan upgrades for existing volumes. Redis 8 is a managed service. The queue/ directory can hold a shared protocol or library, not a second Redis server.
On a disposable Docker stack the IDE compares fresh and migrated PostgreSQL schemas, runs backend/db/tests/*.sql on each, then runs backend/unit.py and worker/check.py if present with only the data services running. On fresh volumes it starts all services and runs mandatory backend/check.py through Web. Put the Python files under /app at their source paths in the respective runtime images. PYTHONPATH=/app. Exercise each module's tests from these entry points, including any queue library. Fail the process on failed checks. Never disable a test to turn a failure into a pass.
Optional Web browser tests go in frontend/checks/Dockerfile with a self-contained non-root CMD. Only the disposable test stack runs this image, once after public checks. Open WEB_URL (http://127.0.0.1:8080) in a headless browser. Do not depend on host tools, credentials, production data, downloads at runtime or additional services. Use synthetic data and UI interactions. Report concise test names and counts, exit nonzero on failure, and never log credentials, headers or private content.
For existing PostgreSQL volumes add backend/db/upgrade.psql when the schema changes. Run as a psql script with the database directory as working directory. Verify the old revision, apply only missing migrations transactionally, accept the latest revision, and reject unknown states. Never run a baseline on existing tables. Test upgrades from the frozen baseline and repeat runs.
Optional backend/db/tests/upgrade.psql runs in an empty database and should seed old rows, run the driver and check preservation. Each tests/reject/*.sql prepares an invalid state on a separate copy of the frozen first migration. Start it with the comment "-- expect: exact error message". The IDE then runs upgrade.psql separately and checks the exact error and unchanged schema and data.
Once built, disposable tests use a private Docker network with no external route. Package any required runtimes and data in the images. Do not create files for services absent from the design. Test execution, log inspection and lifecycle actions are controlled by the IDE."#;

pub struct Stack {
    pub name: String,
    pub(super) host: std::net::Ipv4Addr,
    pub port: u16,
    pub(super) key: String,
}

impl Stack {
    pub fn address(&self) -> String {
        format!("http://{}:{}", self.host, self.port)
    }

    /// A different port alone would share cookies. Each trial also gets a
    /// different local address, Compose project and database credential.
    pub(super) fn trial(&self) -> Self {
        use sha2::{Digest, Sha256};
        let mut key = Sha256::new();
        key.update(b"terran-supremacy/trial/");
        key.update(self.key.as_bytes());
        Self {
            name: format!("{}_trial", self.name),
            key: format!("{:x}", key.finalize()),
            host: std::net::Ipv4Addr::new(127, 0, 0, 2),
            port: self.port.checked_add(1).unwrap_or(u16::MAX - 1),
        }
    }

    pub fn spec(&self, city: &Station, testing: bool) -> Result<Value> {
        use Role::*;
        let roles = &city.project.as_ref().context("No project")?.services;
        ensure!(
            roles.contains_key(&Web) && roles.contains_key(&Api),
            "Dock the Web and API services before building"
        );
        ensure!(
            roles.len() == city.structures.len(),
            "Only services docked in the project desk have container roles"
        );
        let mut spec = json!({"services":{},"volumes":{"media":{}}});
        if testing {
            // Validate that the built artifact runs entirely within the
            // connected services. Image builds can still fetch dependencies.
            spec["networks"]["default"] = json!({"internal":true});
        }
        for (&role, &id) in roles {
            let name = role.name().to_ascii_lowercase();
            let mut entry = json!({"pids_limit":256,"security_opt":["no-new-privileges:true"]});
            let dependencies = city
                .links
                .iter()
                .filter(|l| l.from == id)
                .map(|l| city.role(l.to).context("Dependency has no container role"))
                .collect::<Result<BTreeSet<_>>>()?;
            for other in &dependencies {
                entry["depends_on"][other.name().to_ascii_lowercase()] = json!({
                    "condition": if *other==Web || *other==Worker { "service_started" } else { "service_healthy" }
                });
            }
            match role {
                Postgres => {
                    let mut definition = String::from(
                        "FROM postgres:18-alpine\nCOPY backend/db/*.sql /docker-entrypoint-initdb.d/\n",
                    );
                    if testing {
                        definition.push_str("COPY backend/db/ /terran-db/\n");
                    }
                    entry["build"] = json!({"context":".","dockerfile_inline":definition});
                    entry["environment"] = json!({"POSTGRES_DB":"app","POSTGRES_USER":"app","POSTGRES_PASSWORD":self.key});
                    entry["volumes"] = json!(["db:/var/lib/postgresql"]);
                    spec["volumes"]["db"] = json!({});
                    entry["healthcheck"] =
                        health(&["pg_isready", "-h", "127.0.0.1", "-U", "app", "-d", "app"]);
                }
                Redis => {
                    entry["image"] = json!("redis:8-alpine");
                    entry["healthcheck"] = health(&["redis-cli", "ping"]);
                }
                Web | Api | Worker => {
                    let path = format!("{}/Dockerfile", role.directory());
                    entry["build"] = json!({"context":".","dockerfile":path});
                    entry["cap_drop"] = json!(["ALL"]);
                    entry["mem_limit"] = json!("2g");
                    if role == Web {
                        ensure!(dependencies.contains(&Api), "Connect Web to API");
                        if !testing {
                            entry["ports"] = json!([format!("{}:{}:8080", self.host, self.port)]);
                        }
                    } else {
                        entry["environment"] = json!({"MEDIA_DIR":"/media","WEB_URL":"http://web:8080","PYTHONUNBUFFERED":"1"});
                        if dependencies.contains(&Postgres) {
                            entry["environment"]["DATABASE_URL"] =
                                json!(format!("postgresql://app:{}@postgres:5432/app", self.key));
                        }
                        if dependencies.contains(&Redis) {
                            entry["environment"]["REDIS_URL"] = json!("redis://redis:6379/0");
                        }
                        entry["volumes"] = json!(["media:/media"]);
                        if role == Api {
                            entry["healthcheck"] = health(&[
                                "python",
                                "-c",
                                "import urllib.request;urllib.request.urlopen('http://127.0.0.1:8000/api/health',timeout=3).read()",
                            ]);
                        }
                    }
                }
            }
            spec["services"][name] = entry;
        }
        Ok(spec)
    }
}

fn health(test: &[&str]) -> Value {
    let args = std::iter::once("CMD")
        .chain(test.iter().copied())
        .collect::<Vec<_>>();
    json!({"test":args, "interval":"2s","timeout":"5s","retries":20,"start_period":"5s"})
}

#[cfg(test)]
mod tests {
    use super::*;
    use station::{Command, Edit};
    #[test]
    fn container_boundaries_follow_the_live_graph() {
        let stack = Stack {
            host: std::net::Ipv4Addr::LOCALHOST,
            name: "test".into(),
            port: 7710,
            key: "test-secret".into(),
        };
        let mut city = Station::workspace();
        assert!(stack.spec(&city, false).is_err());
        for role in Role::ALL {
            city.apply(Command {
                revision: city.revision,
                edit: Edit::Dock(role),
            })
            .unwrap();
        }
        let spec = stack.spec(&city, false).unwrap();
        let services = spec["services"].as_object().unwrap();
        assert_eq!(services.len(), 5);
        assert_eq!(services["web"]["ports"][0], "127.0.0.1:7710:8080");
        assert!(!services["web"].to_string().contains("test-secret"));
        assert_eq!(
            services
                .values()
                .filter(|v| v.get("ports").is_some())
                .count(),
            1
        );
        let trial = stack.trial();
        assert_eq!(trial.address(), "http://127.0.0.2:7711");
        assert_ne!(stack.name, trial.name);
        let copy = trial.spec(&city, false).unwrap();
        assert_eq!(copy["services"]["web"]["ports"][0], "127.0.0.2:7711:8080");
        assert_ne!(trial.key, stack.key);
        assert!(!copy.to_string().contains(&stack.key));
        assert_eq!(stack.trial().key, trial.key);
        let test = stack.spec(&city, true).unwrap();
        assert_eq!(test["networks"]["default"]["internal"], true);
        assert!(spec.get("networks").is_none());
        let test = test.to_string();
        assert!(test.contains("/terran-db/"));
        assert!(!services["postgres"].to_string().contains("/terran-db/"));
        assert!(!test.contains("ports"));
        assert!(!test.contains("docker.sock"));
        assert!(services["worker"]["environment"]["REDIS_URL"].is_string());
        let edge = city
            .links
            .iter()
            .find(|l| {
                city.role(l.to) == Some(Role::Redis) && city.role(l.from) == Some(Role::Worker)
            })
            .unwrap()
            .to_owned();
        city.apply(Command {
            revision: city.revision,
            edit: Edit::Disconnect(edge),
        })
        .unwrap();
        let next = stack.spec(&city, false).unwrap();
        assert!(next["services"]["worker"]["environment"]["REDIS_URL"].is_null());
    }
}
