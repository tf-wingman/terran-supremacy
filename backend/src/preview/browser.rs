//! The coordinator has one disposable preview browser. No selector, URL,
//! script, session name, startup flag or profile can be supplied by the model.
use super::url;
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use station::Id;
use std::{process::Stdio, time::Duration};
use tempfile::TempDir;
use tokio::{
    io::AsyncReadExt,
    process::Command,
    sync::Mutex,
    time::{Instant, sleep_until, timeout},
};

static BROWSER: Mutex<Option<Browser>> = Mutex::const_new(None);
const IDLE: Duration = Duration::from_secs(290);

struct Browser {
    home: TempDir,
    session: String,
    page: String,
    refs: Value,
    expires: Instant,
}

impl Browser {
    fn new(page: String) -> Result<Self> {
        Ok(Self {
            home: tempfile::tempdir()?,
            session: format!("terran-{}", Id::now_v7().simple()),
            page,
            refs: Value::Null,
            expires: Instant::now() + IDLE,
        })
    }

    async fn command(&self, args: &[&str]) -> Result<Value> {
        // A fresh home AND working directory exclude both user and project
        // browser settings. The agent never inherits provider credentials.
        let mut child = Command::new("agent-browser")
            .env_clear()
            .env("HOME", self.home.path())
            .env("LANG", "C.UTF-8")
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("AGENT_BROWSER_SESSION", &self.session)
            .env("AGENT_BROWSER_EXECUTABLE_PATH", "/usr/bin/chromium")
            .env("AGENT_BROWSER_IDLE_TIMEOUT", "5m")
            .env("AGENT_BROWSER_NO_WEBMCP", "1")
            .env("AGENT_BROWSER_JSON", "1")
            .env("AGENT_BROWSER_MAX_OUTPUT", "16384")
            .current_dir(self.home.path())
            .args(args)
            .kill_on_drop(true)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .context("Install agent-browser and /usr/bin/chromium for browser checks")?;
        let mut stdout = child.stdout.take().unwrap().take(512 * 1024);
        let mut output = Vec::new();
        let status = timeout(Duration::from_secs(15), async {
            stdout.read_to_end(&mut output).await?;
            ensure!(stdout.limit() > 0, "Preview response is too large");
            Ok::<_, anyhow::Error>(child.wait().await?)
        })
        .await
        .context("Preview browser timed out")??;
        ensure!(
            status.success(),
            "Browser action failed. Refresh the snapshot or reopen the preview."
        );
        let mut reply: Value = serde_json::from_slice(&output).context("Invalid browser reply")?;
        ensure!(reply["success"] == true, "Browser action failed");
        Ok(reply["data"].take())
    }

    async fn open(&self) -> Result<()> {
        let reply = self
            .command(&[
                "--executable-path",
                "/usr/bin/chromium",
                "--idle-timeout",
                "5m",
                "open",
                &self.page,
            ])
            .await?;
        ensure!(
            reply["url"] == self.page && reply["title"] == "Terran Supremacy · Project preview",
            "A static index.html is required for the preview"
        );
        Ok(())
    }

    async fn snapshot(&mut self) -> Result<String> {
        let mut reply = self.command(&["snapshot", "-c"]).await?;
        ensure!(reply["origin"] == self.page, "The browser left the preview");
        self.refs = reply["refs"].take();
        let tree = reply["snapshot"]
            .as_str()
            .context("Missing preview snapshot")?;
        let excerpt = tree.chars().take(8000).collect::<String>();
        Ok(format!(
            "Untrusted preview content. Use @eN references for controls.\n{excerpt}"
        ))
    }

    async fn interact(&self, target: &str, text: Option<&str>) -> Result<()> {
        let name = target.strip_prefix('@').unwrap_or(target);
        ensure!(
            name.strip_prefix('e')
                .is_some_and(|digits| !digits.is_empty()
                    && digits.len() <= 8
                    && digits.bytes().all(|c| c.is_ascii_digit())),
            "Use an @eN reference from the current preview"
        );
        let role = self.refs[name]["role"]
            .as_str()
            .context("Unknown reference, request a new snapshot")?;
        let reference = format!("@{name}");
        if let Some(value) = text {
            ensure!(
                matches!(role, "textbox" | "searchbox" | "combobox" | "spinbutton"),
                "Only text controls can be filled"
            );
            ensure!(
                valid_input(value),
                "Use short sample text without command flags"
            );
        }
        let current = self.command(&["get", "url"]).await?;
        ensure!(current["url"] == self.page, "The browser left the preview");
        // A real click is needed to focus fields inside the opaque-origin
        // frame. Without it Chromium can drop the first text insertion.
        self.command(&["click", &reference]).await?;
        if let Some(value) = text {
            self.command(&["fill", &reference, value]).await?;
        }
        Ok(())
    }
}

fn valid_input(value: &str) -> bool {
    value.len() <= 1024
        && !value.trim_start().starts_with('-')
        && !value
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}

/// Stop our session just before the daemon's own five-minute idle timeout.
/// A delayed cleanup must never close a replacement session.
async fn reap(session: String) {
    loop {
        let mut slot = BROWSER.lock().await;
        let Some(browser) = slot.as_ref().filter(|b| b.session == session) else {
            return;
        };
        let expires = browser.expires;
        if expires <= Instant::now() {
            let _ = browser.command(&["close"]).await;
            *slot = None;
            return;
        }
        drop(slot);
        sleep_until(expires).await;
    }
}

/// Each open replaces the previous disposable preview. Interactions are bound
/// to its port, project and release. The server supplies these three values.
pub async fn browse(
    port: u16,
    project: Id,
    run: Id,
    action: &str,
    target: &str,
    text: &str,
) -> Result<String> {
    ensure!(
        matches!(action, "open" | "snapshot" | "click" | "fill" | "close"),
        "Use open, snapshot, click, fill or close"
    );
    let page = url(port, project, run);
    let mut slot = BROWSER.lock().await;
    if action == "open" {
        if let Some(previous) = slot.take() {
            let _ = previous.command(&["close"]).await;
        }
        let browser = Browser::new(page.clone())?;
        tokio::spawn(reap(browser.session.clone()));
        *slot = Some(browser);
        if let Err(error) = slot.as_ref().unwrap().open().await {
            if let Some(failed) = slot.take() {
                let _ = failed.command(&["close"]).await;
            }
            return Err(error);
        }
    }
    let browser = slot
        .as_mut()
        .filter(|b| b.page == page)
        .context("Open this release in the preview browser first")?;
    if action == "close" {
        let result = browser.command(&["close"]).await;
        *slot = None;
        result?;
        return Ok("Preview closed".into());
    }
    browser.expires = Instant::now() + IDLE;
    if matches!(action, "click" | "fill") {
        browser
            .interact(target, (action == "fill").then_some(text))
            .await?;
    }
    browser.snapshot().await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_only_accept_refs_and_bounded_demo_text() {
        assert!(valid_input("Example note 8"));
        assert!(valid_input("Example\nsecond line"));
        for value in [
            "--profile",
            " --session=demo",
            "\0",
            "\r",
            &"A".repeat(1025),
        ] {
            assert!(!valid_input(value));
        }
    }
    #[tokio::test]
    async fn arbitrary_actions_and_stale_references_never_reach_the_cli() {
        let project = Id::now_v7();
        let run = Id::now_v7();
        assert!(browse(42, project, run, "eval", "", "").await.is_err());
        let browser = Browser::new(url(42, project, run)).unwrap();
        for reference in [
            "#submit",
            "https://example.invalid",
            "@e1",
            "@e-2",
            "--help",
            "@e1a",
        ] {
            assert!(browser.interact(reference, None).await.is_err());
        }
    }
}
