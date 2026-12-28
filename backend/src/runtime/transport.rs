//! An ephemeral home and workspace per agent turn. Only the trusted CLI
//! needs network access. Each provider disables its model-facing tools.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
};

pub(super) fn isolated() -> Command {
    let mut command = Command::new("/usr/bin/bwrap");
    command
        .env_clear()
        .env("HOME", "/home/agent")
        .env("PATH", "/usr/bin")
        .env("LANG", "C.UTF-8")
        .args([
            "--die-with-parent",
            "--new-session",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/bin",
            "/bin",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib",
            "/lib64",
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--dir",
            "/home/agent",
            "--dir",
            "/work",
            "--chdir",
            "/work",
        ]);
    for path in [
        "/etc/ssl",
        "/etc/ca-certificates",
        "/etc/resolv.conf",
        "/etc/nsswitch.conf",
        "/etc/hosts",
    ] {
        command.args(["--ro-bind-try", path, path]);
    }
    command
}

pub(super) struct Rpc {
    // Keep ownership inside the future. On cancellation kill_on_drop kills
    // bubblewrap and the private PID namespace rather than detaching a job.
    _process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    id: u64,
}

pub(super) enum Frame {
    Reply(Value),
    Notification(Value),
}

impl Rpc {
    pub(super) fn spawn(mut command: Command) -> Result<Self> {
        let mut process = command
            .kill_on_drop(true)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Cannot launch the isolated agent. Check /usr/bin/bwrap")?;
        Ok(Self {
            input: process.stdin.take().context("Missing agent input")?,
            output: BufReader::new(process.stdout.take().context("Missing agent output")?),
            _process: process,
            id: 0,
        })
    }

    pub(super) async fn send(&mut self, message: Value) -> Result<()> {
        let mut bytes = serde_json::to_vec(&message)?;
        bytes.push(b'\n');
        self.input.write_all(&bytes).await?;
        self.input.flush().await?;
        Ok(())
    }

    pub(super) async fn request(&mut self, method: &str, params: Value) -> Result<()> {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0", "id":self.id, "method":method, "params":params}))
            .await
    }

    pub(super) async fn next(&mut self) -> Result<Frame> {
        // A final turn can contain the original input, repeated events and
        // escaped output. Bound the line before allocating/parsing untrusted JSON.
        let mut bytes = Vec::new();
        let mut limited = (&mut self.output).take(16 * 1024 * 1024);
        limited.read_until(b'\n', &mut bytes).await?;
        ensure!(
            !bytes.is_empty(),
            "Agent disconnected. Check bubblewrap, provider installation and login"
        );
        ensure!(
            bytes.last() == Some(&b'\n'),
            "Oversized or incomplete agent frame"
        );
        let message = serde_json::from_slice(&bytes).context("Invalid agent protocol frame")?;
        decode(message, self.id)
    }

    // Setup is sequential. Notifications carry no response to these requests.
    pub(super) async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.request(method, params).await?;
        loop {
            if let Frame::Reply(result) = self.next().await? {
                return Ok(result);
            }
        }
    }
}

fn decode(mut message: Value, expected: u64) -> Result<Frame> {
    if message.get("id").is_none() {
        ensure!(
            message["method"].is_string(),
            "Malformed agent notification"
        );
        return Ok(Frame::Notification(message));
    }
    // Do not respond to permission requests, elicitation, tools or callbacks.
    ensure!(
        message.get("method").is_none(),
        "Agent requested a forbidden tool or permission"
    );
    ensure!(
        message["id"] == expected,
        "Unexpected response ID from agent"
    );
    if let Some(error) = message.get("error") {
        bail!("{}", failure(error));
    }
    let reply = message.get_mut("result").context("Missing agent reply")?;
    Ok(Frame::Reply(reply.take()))
}

// Raw RPC errors and stderr can contain prompts or credentials.
pub(super) fn failure(error: &Value) -> &'static str {
    let message = error.to_string().to_ascii_lowercase();
    if message.contains("rate limit") || message.contains("429") || message.contains("quota") {
        "Provider rate or usage limit reached"
    } else if message.contains("auth") || message.contains("401") || message.contains("api key") {
        "Provider login failed. Check the CLI login or API key"
    } else if message.contains("schema") {
        "Provider rejected the response schema"
    } else if message.contains("model") {
        "Provider rejected the configured model"
    } else {
        "Agent could not complete the request"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_accept_callbacks_as_replies() {
        assert!(decode(json!({"method":"session/request_permission","id":1}), 1).is_err());
        assert!(decode(json!({"method":"item/tool/call","id":1}), 1).is_err());
        assert!(decode(json!({"id":3,"result":{}}), 2).is_err());
        assert!(matches!(
            decode(json!({"method":"session/update"}), 2),
            Ok(Frame::Notification(_))
        ));
        assert!(matches!(
            decode(json!({"id":2,"result":{}}), 2),
            Ok(Frame::Reply(_))
        ));
    }

    #[test]
    fn errors_do_not_echo_provider_data() {
        let error = json!({"message":"401 private-value"});
        assert!(!failure(&error).contains("private-value"));
    }
}
