//! Only these fixed commands reach Docker. Build context is a fresh projection
//! of the reviewed sources. No ambient .env, host path or generated CLI flags.
use super::stack::Stack;
use crate::worktree::Tree;
use anyhow::{Context, Result, bail, ensure};
use station::{Station, work::Task};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::mpsc::UnboundedSender,
    time::timeout,
};

const TAIL: usize = 16_384;
const CHECK_SCHEMA: &str = concat!(
    include_str!("roundtrip-schema.sh"),
    "\n",
    include_str!("check-schema.sh")
);
const UPGRADE: &str = concat!(
    include_str!("roundtrip-schema.sh"),
    "\n",
    include_str!("upgrade-postgres.sh")
);
const BROWSER_IMAGE: &str = "frontend/checks/Dockerfile";

/// Only send action choices to the game. Keep the workspace layout private.
pub(super) fn available(tree: &Tree) -> Vec<Task> {
    let mut tasks = Vec::new();
    for (file, task) in [
        ("backend/db/upgrade.psql", Task::Upgrade),
        (BROWSER_IMAGE, Task::Browser),
        ("backend/unit.py", Task::TestApi),
        ("worker/check.py", Task::TestWorker),
        ("backend/check.py", Task::TestPublic),
    ] {
        if tree.read(file).is_some() {
            tasks.push(task);
        }
    }
    if tree.paths().any(|p| {
        p.strip_prefix("backend/db/")
            .is_some_and(|f| f.ends_with(".sql") && !f.contains('/'))
    }) {
        tasks.push(Task::TestSchema);
    }
    tasks
}

fn add_upgrade_files(spec: &mut serde_json::Value) -> Result<()> {
    let path = &mut spec["services"]["postgres"]["build"]["dockerfile_inline"];
    let definition = path.as_str().context("Dock Postgres first")?;
    *path = serde_json::json!(format!(
        "{definition}COPY backend/db/*.sql backend/db/upgrade.psql /terran-db/\nCOPY backend/db/migrations/ /terran-db/migrations/\n"
    ));
    Ok(())
}

// Keep test browsers out of the serving images. Sharing the disposable
// web container's network gives the test runner a localhost origin for
// secure-context browser APIs without publishing another port.
fn add_browser_suite(spec: &mut serde_json::Value, task: Task, tree: &Tree) {
    if matches!(task, Task::Test | Task::Browser) && tree.read(BROWSER_IMAGE).is_some() {
        spec["services"]["browser"] = serde_json::json!({
            "profiles": ["checks"],
            "build":{"context":".","dockerfile":BROWSER_IMAGE},
            "network_mode":"service:web",
            "environment":{"WEB_URL":"http://127.0.0.1:8080"},
            "security_opt":["no-new-privileges:true"],"cap_drop":["ALL"],
            "pids_limit":256,"mem_limit":"2g","shm_size":"384m"
        });
    }
}

// Show the current stage even on the compact flight HUD. Command flags
// otherwise hide the script name at the far end of a Compose invocation.
fn stage_label(args: &[&str], temporary: bool) -> &'static str {
    match args {
        ["exec", .., CHECK_SCHEMA] => "Compare schemas and run SQL tests",
        ["exec", .., UPGRADE] => "Back up, rehearse and upgrade Postgres",
        ["run", .., "/app/backend/unit.py"] => "Run isolated API tests",
        ["run", .., "/app/worker/check.py"] => "Run isolated worker tests",
        ["exec", .., "/app/backend/check.py"] => "Test public workflows through Web",
        ["run", .., "browser"] => "Test browser workflows",
        ["up", .., "postgres"] => "Initialize PostgreSQL",
        ["up", .., "redis"] => "Start Redis for local checks",
        ["up", ..] => "Build and start the services",
        ["build", "browser"] => "Build the browser test image",
        ["build", "api"] => "Build the API test image",
        ["build", "worker"] => "Build the worker test image",
        ["build", ..] => "Check service images",
        ["down", .., "local"] if temporary => "Remove temporary test data and images",
        ["down", .., "local"] => "Remove deployment volumes and images",
        ["down", .., "--remove-orphans"] if args.contains(&"--volumes") => "Reset test data",
        ["down", ..] => "Stop containers",
        ["logs", ..] => "Read container logs",
        ["ps", ..] => "Check services",
        _ => "Working",
    }
}

// Test hooks are fixed paths in the approved images. An optional hook present
// in source but missing from its final image must fail, not silently disappear.
fn local_suites(tree: &Tree, worker: bool) -> Vec<(&'static str, &'static str)> {
    let mut steps = Vec::new();
    if tree.read("backend/unit.py").is_some() {
        steps.push(("api", "/app/backend/unit.py"));
    }
    if worker && tree.read("worker/check.py").is_some() {
        steps.push(("worker", "/app/worker/check.py"));
    }
    steps
}

fn suite_summary(service: &str, output: &str) -> String {
    let count = output.lines().rev().find_map(|line| {
        let mut words = line.split_whitespace();
        if words.next()? != "Ran" {
            return None;
        }
        let total = words.next()?.parse::<u32>().ok()?;
        matches!(words.next()?, "test" | "tests").then_some(total)
    });
    match count {
        Some(1) => format!("{service} (1 test)"),
        Some(n) => format!("{service} ({n} tests)"),
        None => service.to_owned(),
    }
}

// Never echo commands, log output or arbitrary image names into the activity HUD.
fn build_step(line: &str, service: Option<&str>) -> Option<String> {
    let (sequence, line) = line.trim().strip_prefix('#')?.split_once(" [")?;
    sequence.parse::<u32>().ok()?;
    let (stage, action) = line.split_once("] ")?;
    // A single-image build often omits the service, e.g. [stage-1 4/7]
    // or just [4/7]. Only use the service from our own compose command.
    let role = service.or_else(|| stage.split_whitespace().next())?;
    if !matches!(role, "api" | "web" | "postgres" | "worker" | "browser") {
        return None;
    }
    let (n, total) = stage.split_whitespace().next_back()?.split_once('/')?;
    let (n, total) = (n.parse::<u16>().ok()?, total.parse::<u16>().ok()?);
    let label = match action.split_whitespace().next()? {
        "COPY" | "ADD" => "Copying files",
        "RUN" => "Running build step",
        "FROM" => "Preparing image",
        _ => return None,
    };
    Some(format!("Docker  /  {role}  /  {n} of {total}  /  {label}"))
}

async fn tail(
    mut pipe: impl AsyncRead + Unpin,
    progress: Option<&UnboundedSender<String>>,
    service: Option<&str>,
) -> std::io::Result<String> {
    let mut buf = Vec::new();
    let mut line = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = pipe.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        if let Some(progress) = progress {
            for &b in &chunk[..n] {
                if b == b'\n' {
                    if let Some(step) = build_step(&String::from_utf8_lossy(&line), service) {
                        let _ = progress.send(step);
                    }
                    line.clear();
                } else if line.len() < 160 {
                    line.push(b);
                }
            }
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > TAIL {
            buf.drain(..buf.len() - TAIL);
        }
    }
    Ok(String::from_utf8_lossy(&buf).replace('\0', ""))
}

struct Compose<'a> {
    stack: &'a Stack,
    dir: &'a Path,
    spec: Vec<u8>,
    name: String,
    progress: &'a UnboundedSender<String>,
}

impl Compose<'_> {
    async fn call(&self, args: &[&str]) -> Result<String> {
        let label = stage_label(args, self.name != self.stack.name);
        let _ = self.progress.send(format!("Docker  /  {label}"));
        let mut cmd = Command::new("docker");
        cmd.env_clear();
        for name in [
            "HOME",
            "PATH",
            "DOCKER_HOST",
            "DOCKER_CONFIG",
            "XDG_RUNTIME_DIR",
        ] {
            if let Some(value) = std::env::var_os(name) {
                cmd.env(name, value);
            }
        }
        // The optional service is dormant on up. Include it in teardown
        // even if the test failed before its one-shot container exited.
        if args[0] == "down" {
            cmd.env("COMPOSE_PROFILES", "checks");
        }
        cmd.env("COMPOSE_PARALLEL_LIMIT", "3")
            .args([
                "compose",
                "--ansi",
                "never",
                "--progress",
                "plain",
                "--project-name",
                &self.name,
                "--file",
                "-",
            ])
            .args(args)
            .current_dir(self.dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = cmd.spawn().context("Start Docker Compose")?;
        let mut input = child.stdin.take().unwrap();
        input.write_all(&self.spec).await?;
        drop(input);
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let (status, stdout, stderr) = timeout(Duration::from_secs(1000), async {
            let stages = matches!(args[0], "up" | "build" | "run").then_some(self.progress);
            let service = match args {
                ["build", role] => Some(*role),
                ["up", "--build", .., "postgres"] => Some("postgres"),
                _ => None,
            };
            tokio::try_join!(
                child.wait(),
                tail(out, stages, service),
                tail(err, stages, service)
            )
        })
        .await
        .context("Docker Compose timed out")??;
        let text = format!("{stderr}\n{stdout}").replace(&self.stack.key, "[redacted]");
        ensure!(
            status.success(),
            "Docker {} failed\n{}",
            args[0],
            text.trim()
        );
        Ok(text.trim().to_owned())
    }

    async fn start(&self) -> Result<String> {
        let result = self
            .call(&[
                "up",
                "--build",
                "--wait",
                "--wait-timeout",
                "90",
                "--remove-orphans",
            ])
            .await;
        if let Err(failure) = result {
            let logs = self
                .call(&["logs", "--tail", "36"])
                .await
                .unwrap_or_default();
            bail!("{failure}\n{logs}");
        }
        self.call(&["ps", "--all"]).await
    }

    async fn start_postgres(&self) -> Result<()> {
        self.call(&[
            "up",
            "--build",
            "--wait",
            "--wait-timeout",
            "90",
            "postgres",
        ])
        .await?;
        Ok(())
    }

    async fn check_schema(&self) -> Result<String> {
        self.start_postgres().await?;
        self.call(&["exec", "-T", "postgres", "sh", "-c", CHECK_SCHEMA])
            .await
    }

    async fn upgrade(&self) -> Result<String> {
        // Leave the existing deployment running if the replacement cannot build.
        self.call(&["build"]).await?;
        self.call(&["down", "--remove-orphans"]).await?;
        self.call(&[
            "up",
            "--wait",
            "--no-deps",
            "--wait-timeout",
            "90",
            "postgres",
        ])
        .await?;
        let command = [
            "exec", "-T", "--user", "postgres", "postgres", "sh", "-ec", UPGRADE,
        ];
        self.call(&command).await.context(
            "Upgrade stopped. Application services remain offline. Inspect the last completed step before restarting",
        )
    }

    async fn browser(&self) -> Result<String> {
        // Compose mixes BuildKit stdout with test output on run --build.
        // Keep the full build failure, but only attach tests after a clean build.
        self.call(&["build", "browser"])
            .await
            .context("Failed to build frontend/checks")?;
        self.call(&[
            "run",
            "--rm",
            "--no-deps",
            "--interactive=false",
            "-T",
            "browser",
        ])
        .await
        .context("Failed browser workflows in frontend/checks")
    }

    async fn check(&self, task: Task, tree: &Tree, spec: &serde_json::Value) -> Result<String> {
        self.call(&["down", "--volumes", "--remove-orphans"])
            .await?;
        let mut passed = Vec::<String>::new();
        let result = async {
            if task == Task::Images {
                self.call(&["build"]).await?;
                return Ok("Docker images built. No services started.".to_owned());
            }
            if task == Task::Browser {
                self.start().await?;
                passed.push("service startup".into());
                let output = self.browser().await?;
                return Ok(format!(
                    "Browser checks passed on a fresh Docker stack\n{}\n{output}",
                    suite_summary("browser", &output)
                ));
            }
            let postgres = spec["services"].get("postgres").is_some();
            if task == Task::TestSchema {
                ensure!(postgres, "Dock Postgres before checking the schema");
                return self.check_schema().await.context("Database checks failed");
            }
            let mut report = if postgres && task == Task::Test {
                let schema = self
                    .check_schema()
                    .await
                    .context("Database checks failed")?;
                passed.push("SQL".into());
                schema
            } else {
                String::new()
            };
            let mut units = local_suites(tree, spec["services"].get("worker").is_some());
            if task == Task::TestPublic {
                ensure!(
                    tree.read("backend/check.py").is_some(),
                    "Apply backend/check.py before running public workflows"
                );
                units.clear();
            }
            let only = match task {
                Task::TestApi => Some("api"),
                Task::TestWorker => Some("worker"),
                _ => None,
            };
            if let Some(target) = only {
                units.retain(|&(service, _)| service == target);
                ensure!(
                    !units.is_empty(),
                    "No {target} suite is available in this build"
                );
                if postgres {
                    self.start_postgres().await?;
                }
            }
            if !units.is_empty() && spec["services"].get("redis").is_some() {
                self.call(&["up", "--wait", "--wait-timeout", "90", "redis"])
                    .await?;
            }
            // Only the data services may run during local suites. A listener or
            // a queue consumer could mutate fixtures in another transaction.
            for &(service, script) in &units {
                self.call(&["build", service])
                    .await
                    .with_context(|| format!("Failed to build {service} for {script}"))?;
                let output = self
                    .call(&[
                        "run",
                        "--rm",
                        "--no-deps",
                        "--interactive=false",
                        "-T",
                        "-e",
                        "PYTHONPATH=/app",
                        "--entrypoint",
                        "python",
                        service,
                        "-u",
                        script,
                    ])
                    .await
                    .with_context(|| format!("Failed {service} checks in {script}"))?;
                passed.push(suite_summary(service, &output));
                report.push_str(&format!("\n{service} / {script}\n{output}"));
            }
            if only.is_some() {
                return Ok(format!(
                    "Isolated checks passed on fresh data\n{}\n{report}",
                    passed.join("  /  ")
                ));
            }
            if !units.is_empty() {
                self.call(&["down", "--volumes", "--remove-orphans"])
                    .await?;
            }
            self.start().await?;
            passed.push("service startup".into());
            let public = self
                .call(&[
                    "exec",
                    "-T",
                    "-e",
                    "PYTHONPATH=/app",
                    "api",
                    "python",
                    "-u",
                    "/app/backend/check.py",
                ])
                .await
                .context("Failed public checks in /app/backend/check.py")?;
            report.push_str(&format!("\nPublic workflows\n{public}"));
            passed.push("public workflows".into());
            if spec["services"].get("browser").is_some() {
                let output = self.browser().await?;
                passed.push(suite_summary("browser", &output));
                report.push_str(&format!("\nBrowser workflows\n{output}"));
            }
            Ok::<_, anyhow::Error>(format!(
                "Checks passed on a fresh Docker stack\n{}\n{report}",
                passed.join("  /  ")
            ))
        }
        .await;
        // Preserve progress when the next phase fails, keeping the original
        // diagnostics last so a repair still receives the end of the error.
        let result = result.map_err(|e| {
            if passed.is_empty() {
                e
            } else {
                e.context(format!("Stopped after passing {}", passed.join(", ")))
            }
        });
        let cleanup = self
            .call(&["down", "--volumes", "--remove-orphans", "--rmi", "local"])
            .await;
        match (result, cleanup) {
            (Ok(output), Ok(_)) => Ok(output),
            (Ok(_), Err(err)) => Err(err.context("Checks passed but cleanup failed")),
            (Err(err), Ok(_)) => Err(err),
            (Err(err), Err(clean)) => bail!("Cleanup failed: {clean:#}\nCheck failed: {err:#}"),
        }
    }
}

impl Stack {
    async fn verify_web(&self) -> Result<()> {
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(3))
            .build()?;
        for path in ["/", "/api/health"] {
            let mut ok = false;
            for _ in 0..10 {
                if client
                    .get(format!("{}{path}", self.address()))
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success())
                {
                    ok = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
            ensure!(
                ok,
                "The web service did not serve {path}. Check its listener and API proxy."
            );
        }
        Ok(())
    }

    // Teardown includes volumes for services removed since the last launch.
    fn cleanup_spec(&self) -> Result<serde_json::Value> {
        let mut all = Station::workspace();
        for role in station::project::Role::ALL {
            all.apply(station::Command {
                revision: all.revision,
                edit: station::Edit::Dock(role),
            })
            .map_err(anyhow::Error::msg)?;
        }
        self.spec(&all, false)
    }

    async fn browser_trial(
        &self,
        task: Task,
        city: &Station,
        tree: &Tree,
        root: &Path,
        progress: &UnboundedSender<String>,
    ) -> Result<String> {
        let trial = self.trial();
        let spec = if task == Task::TryApp {
            Some(trial.spec(city, false)?)
        } else {
            None
        };
        let stage = tree.stage(root)?;
        let mut docker = Compose {
            stack: &trial,
            dir: stage.path(),
            spec: serde_json::to_vec(&trial.cleanup_spec()?)?,
            name: trial.name.clone(),
            progress,
        };
        // Replace only the previous browser trial. Live and automated test
        // containers, images, credentials and volumes are independent.
        let stop = ["down", "--volumes", "--remove-orphans"];
        docker.call(&stop).await?;
        let Some(spec) = spec else {
            return Ok("Browser trial and trial data removed.".into());
        };
        docker.spec = serde_json::to_vec(&spec)?;
        let started = async {
            docker.start().await?;
            trial.verify_web().await
        }
        .await;
        if let Err(error) = started {
            docker.call(&stop).await.context("Trial cleanup failed")?;
            return Err(error).context("Browser trial failed to start");
        }
        Ok(format!("Browser trial ready at {}", trial.address()))
    }

    pub async fn execute(
        &self,
        task: Task,
        city: &Station,
        tree: &Tree,
        root: &Path,
        progress: &UnboundedSender<String>,
    ) -> Result<String> {
        ensure!(
            std::env::var("DOCKER_HOST").is_ok_and(|v| v.starts_with("unix://")),
            "Set DOCKER_HOST to a local Docker socket"
        );
        if task.browser_trial() {
            return self.browser_trial(task, city, tree, root, progress).await;
        }
        let test = task.disposable();
        let lifecycle = matches!(task, Task::Stop | Task::Discard | Task::Logs);
        let mut spec = if lifecycle {
            self.cleanup_spec()?
        } else {
            self.spec(city, test)?
        };
        if task == Task::Upgrade {
            add_upgrade_files(&mut spec)?;
        }
        add_browser_suite(&mut spec, task, tree);
        ensure!(
            task != Task::Browser || spec["services"].get("browser").is_some(),
            "Review and apply {BROWSER_IMAGE} before running browser checks"
        );
        let stage = tree.stage(root)?;
        let mut docker = Compose {
            stack: self,
            dir: stage.path(),
            spec: serde_json::to_vec(&spec)?,
            name: if test {
                format!("{}_qa", self.name)
            } else {
                self.name.clone()
            },
            progress,
        };
        match task {
            Task::Build | Task::Upgrade => {
                let details = if task == Task::Upgrade {
                    ensure!(
                        tree.read("backend/db/upgrade.psql")
                            .is_some_and(|s| !s.trim().is_empty()),
                        "Review and apply backend/db/upgrade.psql before upgrading"
                    );
                    docker.upgrade().await? + "\n"
                } else {
                    String::new()
                };
                let ps = async {
                    let ps = docker.start().await?;
                    self.verify_web().await?;
                    Ok::<_, anyhow::Error>(ps)
                }
                .await
                .with_context(|| format!("{details}Application startup failed"))?;
                Ok(format!("Running at {}\n{details}{ps}", self.address()))
            }
            task if task.disposable() => docker.check(task, tree, &spec).await,
            Task::Logs => docker.call(&["logs", "--tail", "70"]).await,
            Task::Stop => {
                docker.call(&["down", "--remove-orphans"]).await?;
                Ok("Stack stopped. Project files and data retained.".into())
            }
            Task::Discard => {
                let down = ["down", "--volumes", "--remove-orphans", "--rmi", "local"];
                docker.call(&down).await?;
                docker.name.push_str("_qa");
                docker.call(&down).await?;
                docker.name = self.trial().name;
                docker.call(&down).await?;
                Ok("Build and its Docker volumes discarded. Architecture and requirements retained.".into())
            }
            _ => bail!("Choose a Docker operation"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expose_only_actions_available_on_the_approved_tree() -> Result<()> {
        let mut tree = Tree::default();
        tree.set("backend/db/tests/example.sql", Some(String::new()))?;
        assert!(available(&tree).is_empty());
        tree.set("backend/db/schema.sql", Some(String::new()))?;
        tree.set(BROWSER_IMAGE, Some(String::new()))?;
        tree.set("backend/unit.py", Some(String::new()))?;
        assert_eq!(
            available(&tree),
            [Task::Browser, Task::TestApi, Task::TestSchema]
        );
        Ok(())
    }
    #[test]
    fn browser_checks_are_opt_in_and_never_part_of_a_deployment() -> Result<()> {
        let mut tree = Tree::default();
        let mut spec = serde_json::json!({"services":{"web":{}}});
        add_browser_suite(&mut spec, Task::Test, &tree);
        assert!(spec["services"].get("browser").is_none());
        tree.set(BROWSER_IMAGE, Some("FROM scratch\n".into()))?;
        for task in [
            Task::Build,
            Task::Images,
            Task::Upgrade,
            Task::Logs,
            Task::Stop,
            Task::Discard,
        ] {
            add_browser_suite(&mut spec, task, &tree);
            assert!(spec["services"].get("browser").is_none());
        }
        add_browser_suite(&mut spec, Task::Test, &tree);
        let service = &spec["services"]["browser"];
        assert_eq!(service["network_mode"], "service:web");
        assert_eq!(service["profiles"][0], "checks");
        assert_eq!(service["environment"].as_object().unwrap().len(), 1);
        assert!(service.get("ports").is_none() && service.get("volumes").is_none());
        assert_eq!(
            stage_label(&["run", "--rm", "browser"], true),
            "Test browser workflows"
        );
        Ok(())
    }

    #[test]
    fn summary_copies_only_the_final_numeric_test_count() {
        assert_eq!(suite_summary("browser", "Ran 1 test"), "browser (1 test)");
        assert_eq!(
            suite_summary("api", "Ran bad tests\nprivate context"),
            "api"
        );
        assert_eq!(
            suite_summary("api", "Ran 3 tests\nRan 16 tests in 3s\nOK"),
            "api (16 tests)"
        );
    }

    #[test]
    fn flight_status_distinguishes_local_and_public_checks_without_echoing_arguments() {
        let down = ["down", "--volumes", "--remove-orphans", "--rmi", "local"];
        assert_eq!(
            stage_label(&down, true),
            "Remove temporary test data and images"
        );
        assert_eq!(
            stage_label(&down, false),
            "Remove deployment volumes and images"
        );
        assert_eq!(
            stage_label(&["build", "browser"], true),
            "Build the browser test image"
        );
        assert_eq!(
            stage_label(&["build", "worker"], true),
            "Build the worker test image"
        );
        assert_eq!(
            stage_label(&["build", "api"], true),
            "Build the API test image"
        );
        assert_eq!(
            stage_label(
                &["run", "--rm", "api", "python", "/app/backend/unit.py"],
                true
            ),
            "Run isolated API tests"
        );
        assert_eq!(
            stage_label(&["run", "worker", "/app/worker/check.py"], true),
            "Run isolated worker tests"
        );
        assert_eq!(
            stage_label(
                &["exec", "-T", "api", "python", "/app/backend/check.py"],
                true
            ),
            "Test public workflows through Web"
        );
        assert_eq!(
            stage_label(&["exec", "-T", "unrecognized"], false),
            "Working"
        );
    }

    #[test]
    fn local_checks_precede_required_public_workflows() {
        let mut tree = Tree::default();
        assert!(local_suites(&tree, true).is_empty());
        tree.set("worker/check.py", Some("pass".into())).unwrap();
        tree.set("backend/unit.py", Some("pass".into())).unwrap();
        let unit = ("api", "/app/backend/unit.py");
        assert_eq!(local_suites(&tree, false), [unit]);
        assert_eq!(
            local_suites(&tree, true),
            [unit, ("worker", "/app/worker/check.py")]
        );
    }

    #[tokio::test]
    async fn bounded_logs_retain_the_actual_error_at_the_end() {
        let msg = "compile\n".repeat(TAIL) + "error\0!";
        let out = tail(msg.as_bytes(), None, None).await.unwrap();
        assert!(out.len() <= TAIL && out.ends_with("error!"));
    }

    #[tokio::test]
    async fn build_activity_exposes_only_known_services_and_step_numbers() {
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let log = format!(
            "{}\n#11 [web build 4/7] RUN arbitrary input\n#9 [api internal] load context\n#3 [private 1/5] COPY file\n",
            "x".repeat(4085)
        );
        tail(log.as_bytes(), Some(&tx), None).await.unwrap();
        assert_eq!(
            rx.try_recv().unwrap(),
            "Docker  /  web  /  4 of 7  /  Running build step"
        );
        assert!(rx.try_recv().is_err());
        let solo = "#10 [stage-1 6/10] RUN never show this\n#13 [7/10] COPY path .\n";
        tail(solo.as_bytes(), Some(&tx), Some("worker"))
            .await
            .unwrap();
        assert_eq!(
            rx.try_recv().unwrap(),
            "Docker  /  worker  /  6 of 10  /  Running build step"
        );
        assert_eq!(
            rx.try_recv().unwrap(),
            "Docker  /  worker  /  7 of 10  /  Copying files"
        );
        assert!(rx.try_recv().is_err());
        assert!(build_step("#1 [1/2] RUN command", Some("private")).is_none());
        assert!(build_step("#2 [stage-1 4/7] RUN command", None).is_none());
    }

    #[tokio::test]
    #[ignore = "Builds two isolated Python fixtures on the configured Docker daemon."]
    async fn browser_trial_uses_private_fresh_storage_beside_live() -> Result<()> {
        use station::project::Role::*;
        let tmp = tempfile::tempdir()?;
        let stack = Stack {
            host: std::net::Ipv4Addr::LOCALHOST,
            name: format!("terran_trial_fixture_{}", std::process::id()),
            key: "fixture".into(),
            port: std::net::TcpListener::bind(("127.0.0.1", 0))?
                .local_addr()?
                .port(),
        };
        let mut city = Station::workspace();
        let mut tree = Tree::default();
        for (role, command) in [
            (
                Api,
                "test ! -e /media/stale && touch /media/stale && python -m http.server 8000",
            ),
            (Web, "python -m http.server 8080"),
        ] {
            city.apply(station::Command {
                revision: city.revision,
                edit: station::Edit::Dock(role),
            })
            .unwrap();
            tree.set(
                &format!("{}/Dockerfile", role.directory()),
                Some(format!(
                    "FROM python:3.13-slim\nWORKDIR /app\nCOPY . .\nCMD {command}\n"
                )),
            )?;
        }
        tree.set("api/health", Some("ok".into()))?;
        tree.set("index.html", Some("first".into()))?;
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let root = tmp.path().join("fixture");
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(4))
            .build()?;
        let live = stack.address();
        let trial = stack.trial().address();
        let result = async {
            stack.execute(Task::Build, &city, &tree, &root, &tx).await?;
            for content in ["candidate", "another"] {
                tree.set("index.html", Some(content.into()))?;
                stack
                    .execute(Task::TryApp, &city, &tree, &root, &tx)
                    .await?;
                ensure!(client.get(&trial).send().await?.text().await? == content);
                ensure!(client.get(&live).send().await?.text().await? == "first");
            }
            stack
                .execute(Task::EndTrial, &city, &tree, &root, &tx)
                .await?;
            ensure!(client.get(&trial).send().await.is_err());
            ensure!(client.get(&live).send().await?.text().await? == "first");
            Ok::<_, anyhow::Error>(())
        }
        .await;
        let cleanup = stack.execute(Task::Discard, &city, &tree, &root, &tx).await;
        result?;
        cleanup?;
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Builds isolated Python and Redis fixtures on the configured Docker daemon."]
    async fn suites_run_without_consumers_and_public_checks_get_fresh_volumes() -> Result<()> {
        use station::project::Role::*;
        let tmp = tempfile::tempdir()?;
        let stack = Stack {
            host: std::net::Ipv4Addr::LOCALHOST,
            name: format!("terran_suite_fixture_{}", std::process::id()),
            key: "suite-fixture".into(),
            port: 7400,
        };
        let mut city = Station::workspace();
        let mut tree = Tree::default();
        for role in [Api, Worker, Web, Redis] {
            city.apply(station::Command {
                revision: city.revision,
                edit: station::Edit::Dock(role),
            })
            .unwrap();
            let command = match role {
                Api => "python -m http.server 8000",
                Web => "python -m http.server 8080",
                Worker => "touch /media/live && sleep 300",
                _ => continue,
            };
            tree.set(
                &format!("{}/Dockerfile", role.directory()),
                Some(format!(
                    "FROM python:3.13-slim\nWORKDIR /app\nCOPY . .\nCMD {command}\n"
                )),
            )?;
        }
        tree.set("api/health", Some("ok".into()))?;
        for (file, script) in [
            (
                "backend/unit.py",
                "import socket\nsocket.gethostbyname('redis')\nassert not live.exists()\nfixture.touch()",
            ),
            (
                "worker/check.py",
                "assert fixture.exists() and not live.exists()\nassert all(r.split()[1]!='00000000' for r in Path('/proc/net/route').read_text().splitlines())",
            ),
            (
                "backend/check.py",
                "assert live.exists() and not fixture.exists()",
            ),
        ] {
            tree.set(file, Some(format!("from pathlib import Path\nlive=Path('/media/live')\nfixture=Path('/media/fixture')\n{script}\nprint('Passed {file}')\n")))?;
        }
        tree.set(BROWSER_IMAGE,Some("FROM python:3.13-slim\nCOPY frontend/checks/probe.py /probe.py\nUSER 10001\nCMD [\"python\", \"/probe.py\"]\n".into()))?;
        tree.set(
            "frontend/checks/probe.py",
            Some(
                r#"import os, urllib.request
assert 'DATABASE_URL' not in os.environ
with open('/proc/net/route') as routes:
    assert all(r.split()[1] != '00000000' for r in routes)
assert not os.path.exists('/media/live')
assert urllib.request.urlopen(os.environ['WEB_URL'] + '/api/health',timeout=4).read() == b'ok'
print('Passed browser fixture')
print('Ran 1 test')
"#
                .into(),
            ),
        )?;
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let root = tmp.path().join("project");
        let build = stack
            .execute(Task::Images, &city, &tree, &root, &tx)
            .await?;
        assert!(build.contains("No services started"));
        let report = stack.execute(Task::Test, &city, &tree, &root, &tx).await?;
        assert_eq!(report.matches("Passed ").count(), 4);
        assert!(report.contains("browser (1 test)"));
        assert!(!report.contains("exporting to image"));
        let api = stack
            .execute(Task::TestApi, &city, &tree, &root, &tx)
            .await?;
        assert!(api.contains("Passed backend/unit.py"));
        assert_eq!(api.matches("Passed ").count(), 1);
        let public = stack
            .execute(Task::TestPublic, &city, &tree, &root, &tx)
            .await?;
        assert!(public.contains("Passed backend/check.py"));
        assert_eq!(public.matches("Passed ").count(), 1);
        tree.set("worker/check.py", Some("from pathlib import Path\nassert not Path('/media/fixture').exists()\nassert not Path('/media/live').exists()\nprint('Passed isolated Worker')".into()))?;
        let worker = stack
            .execute(Task::TestWorker, &city, &tree, &root, &tx)
            .await?;
        assert!(worker.contains("Passed isolated Worker"));
        assert_eq!(worker.matches("Passed ").count(), 1);
        tree.set("worker/check.py", None)?;
        let missing = stack
            .execute(Task::TestWorker, &city, &tree, &root, &tx)
            .await;
        assert!(format!("{:#}", missing.unwrap_err()).contains("No worker suite"));
        let fast = stack
            .execute(Task::Browser, &city, &tree, &root, &tx)
            .await?;
        assert!(fast.contains("Passed browser fixture"));
        assert!(!fast.contains("exporting to image"));
        assert_eq!(fast.matches("Passed ").count(), 1);
        tree.set(BROWSER_IMAGE, None)?;
        let missing = stack.execute(Task::Browser, &city, &tree, &root, &tx).await;
        assert!(missing.unwrap_err().to_string().contains(BROWSER_IMAGE));
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Builds a disposable PostgreSQL 18 fixture on the configured Docker daemon."]
    async fn migration_checks_run_twice_and_catch_drift() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        for dir in ["migrations", "tests"] {
            std::fs::create_dir_all(root.join("backend/db").join(dir))?;
        }
        let ddl = "CREATE TABLE example (id uuid PRIMARY KEY DEFAULT uuidv7(), CHECK (length(id::text) BETWEEN 1 AND 64 AND id IS NOT NULL));\n";
        for file in ["fixture.sql", "migrations/0001.sql"] {
            std::fs::write(root.join("backend/db").join(file), ddl)?;
        }
        std::fs::write(
            root.join("backend/db/tests/insert.sql"),
            "INSERT INTO example DEFAULT VALUES;\n",
        )?;
        let stack = Stack {
            host: std::net::Ipv4Addr::LOCALHOST,
            name: format!("terran_schema_fixture_{}", std::process::id()),
            key: "local-fixture".into(),
            port: 7400,
        };
        let mut city = Station::workspace();
        for role in station::project::Role::ALL {
            city.apply(station::Command {
                revision: city.revision,
                edit: station::Edit::Dock(role),
            })
            .unwrap();
        }
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let docker = Compose {
            stack: &stack,
            dir: root,
            spec: serde_json::to_vec(&stack.spec(&city, true)?)?,
            name: stack.name.clone(),
            progress: &tx,
        };
        let clean = ["down", "--volumes", "--remove-orphans", "--rmi", "local"];
        let report = docker
            .check(
                Task::TestSchema,
                &Tree::default(),
                &stack.spec(&city, true)?,
            )
            .await?;
        assert_eq!(report.matches("tests/insert.sql").count(), 2);
        let db = root.join("backend/db");
        std::fs::write(
            db.join("fixture.sql"),
            ddl.replace("uuidv7()", "uuidv7(), frames bigint"),
        )?;
        std::fs::write(
            db.join("migrations/0002.sql"),
            "ALTER TABLE example ADD COLUMN frames bigint;\n",
        )?;
        std::fs::write(
            db.join("upgrade.psql"),
            "DO $$ BEGIN IF EXISTS(TABLE example) THEN RAISE EXCEPTION 'Unexpected rows'; END IF; END $$;\nALTER TABLE example ADD COLUMN IF NOT EXISTS frames bigint;\n",
        )?;
        std::fs::write(
            db.join("tests/upgrade.psql"),
            "\\ir ../migrations/0001.sql\n\\ir ../upgrade.psql\nSELECT frames FROM example;\n",
        )?;
        std::fs::create_dir(db.join("tests/reject"))?;
        std::fs::write(
            db.join("tests/reject/rows.sql"),
            "-- expect: Unexpected rows\nINSERT INTO example DEFAULT VALUES;\n",
        )?;
        let report = docker.check_schema().await;
        docker.call(&clean).await?;
        let report = report?;
        assert_eq!(report.matches("tests/insert.sql").count(), 4);
        assert!(report.contains("Upgrade from the baseline"));
        assert!(report.contains("Upgrade on a restored baseline"));
        assert!(report.contains("Verified tests/upgrade.psql"));
        assert!(report.contains("Verified refusal without changes / tests/reject/rows.sql"));
        // Any other failure, including a prefix of the error, must fail the check.
        let fixture = db.join("tests/reject/rows.sql");
        let setup = std::fs::read_to_string(&fixture)?;
        std::fs::write(&fixture, setup.replace("Unexpected rows", "Unexpected"))?;
        let failed = docker.check_schema().await;
        docker.call(&clean).await?;
        assert!(
            failed
                .unwrap_err()
                .to_string()
                .contains("Expected upgrade error")
        );
        std::fs::write(&fixture, setup)?;
        // A broken driver can still raise the right error after a bad commit.
        let driver = db.join("upgrade.psql");
        let good = std::fs::read_to_string(&driver)?;
        std::fs::write(&driver, format!("UPDATE example SET id=uuidv7();\n{good}"))?;
        let failed = docker.check_schema().await;
        docker.call(&clean).await?;
        assert!(
            failed
                .unwrap_err()
                .to_string()
                .contains("Rejected upgrade changed")
        );
        std::fs::write(&driver, good)?;
        std::fs::write(
            root.join("backend/db/migrations/0003.sql"),
            "ALTER TABLE example ADD COLUMN drift integer;\n",
        )?;
        let failed = docker.check_schema().await;
        docker.call(&clean).await?;
        assert!(failed.unwrap_err().to_string().contains("drift integer"));
        Ok(())
    }

    #[tokio::test]
    #[ignore = "Checks backup and upgrade against a disposable PostgreSQL 18 volume."]
    async fn upgrade_preserves_rows_and_rejects_a_bad_rehearsal() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = tmp.path().join("backend/db");
        std::fs::create_dir_all(db.join("migrations"))?;
        std::fs::write(
            db.join("migrations/0002.sql"),
            "ALTER TABLE example ADD COLUMN frames bigint;\n",
        )?;
        std::fs::write(
            db.join("schema.sql"),
            "CREATE TABLE example (id integer, frames bigint, CHECK (id BETWEEN 1 AND 50000 AND id > 0));\n",
        )?;
        // The second invocation uses an invalid driver to exercise rollback
        // of the rehearsal. Its changes must never reach the app database.
        std::fs::write(
            db.join("upgrade.psql"),
            r#"SELECT EXISTS (SELECT FROM information_schema.columns WHERE table_name='example' AND column_name='frames') as bad \gset
\if :bad
    DELETE FROM example;
    ALTER TABLE example DROP COLUMN frames;
\else
    \ir migrations/0002.sql
\endif
"#,
        )?;
        let stack = Stack {
            host: std::net::Ipv4Addr::LOCALHOST,
            name: format!("terran_upgrade_fixture_{}", std::process::id()),
            port: 7400,
            key: "local-fixture".into(),
        };
        let mut city = Station::workspace();
        for role in station::project::Role::ALL {
            city.apply(station::Command {
                revision: city.revision,
                edit: station::Edit::Dock(role),
            })
            .unwrap();
        }
        let (tx, _) = tokio::sync::mpsc::unbounded_channel();
        let mut spec = stack.spec(&city, false)?;
        spec["services"]
            .as_object_mut()
            .unwrap()
            .retain(|name, _| name == "postgres");
        add_upgrade_files(&mut spec)?;
        let docker = Compose {
            stack: &stack,
            dir: tmp.path(),
            spec: serde_json::to_vec(&spec)?,
            name: stack.name.clone(),
            progress: &tx,
        };
        let outcome = async {
            docker
                .call(&[
                    "up",
                    "--build",
                    "--wait",
                    "--wait-timeout",
                    "90",
                    "postgres",
                ])
                .await?;
            let seed = "ALTER TABLE example DROP COLUMN frames; INSERT INTO example VALUES (48020)";
            docker
                .call(&[
                    "exec", "-T", "postgres", "psql", "-X", "-U", "app", "-c", seed,
                ])
                .await?;
            let ok = docker.upgrade().await?;
            ensure!(
                ok.contains("Verified the upgraded") && ok.contains("before.dump"),
                "No verified backup"
            );
            let error = docker.upgrade().await.unwrap_err();
            let report = format!("{error:#}");
            ensure!(
                report.contains("Comparing the schema on the restored copy")
                    && report.contains("Schema mismatch")
                    && !report.contains("on the project database")
                    && !report.contains("frames bigint"),
                "Expected a private rehearsal failure with a specific step"
            );
            let check = "SELECT id FROM example WHERE frames IS NULL;
                SELECT count(*) FROM pg_database WHERE datname LIKE 'terran_%'";
            let state = docker
                .call(&[
                    "exec", "-T", "postgres", "psql", "-XAt", "-U", "app", "-c", check,
                ])
                .await?;
            ensure!(
                state.ends_with("48020\n0"),
                "Original data or temporary database mismatch"
            );
            Ok(())
        }
        .await;
        docker
            .call(&["down", "--volumes", "--remove-orphans", "--rmi", "local"])
            .await?;
        outcome
    }

    #[tokio::test]
    #[ignore = "Requires Docker Compose. Validates the generated configuration without running a service."]
    async fn compose_accepts_all_services_without_a_bind_mount() -> Result<()> {
        let root = tempfile::tempdir()?;
        let stack = Stack {
            host: std::net::Ipv4Addr::LOCALHOST,
            name: "terran_spec_check".into(),
            port: 7778,
            key: "testpassword".into(),
        };
        let mut city = Station::workspace();
        for role in station::project::Role::ALL {
            city.apply(station::Command {
                revision: city.revision,
                edit: station::Edit::Dock(role),
            })
            .unwrap();
        }
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let compose = Compose {
            stack: &stack,
            dir: root.path(),
            spec: serde_json::to_vec(&stack.spec(&city, false)?)?,
            name: stack.name.clone(),
            progress: &tx,
        };
        let text = compose.call(&["config"]).await?;
        assert!(!text.contains("type: bind") && !text.contains(&stack.key));
        assert!(text.contains("127.0.0.1"));
        Ok(())
    }
}
