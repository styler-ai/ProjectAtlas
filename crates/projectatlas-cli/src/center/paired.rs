//! Short local commands for one supervisor-admitted Center recipient.
//! Credentials are scoped to the child process and never appear in arguments.

mod embedded;

use super::host::reviews::Navigation;
use crate::{
    Cli, CliError, encode_agent_payload, open_atlas_store_read_only_for_project, print_output,
};
use projectatlas_core::graph::ProjectInstanceId;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::PathBuf,
    time::{Duration, Instant},
};

#[cfg_attr(
    not(test),
    expect(
        clippy::missing_docs_in_private_items,
        reason = "Subcommand help preserves the Center description"
    )
)]
#[derive(Debug, clap::Subcommand)]
#[command(defer = true)]
pub(crate) enum CenterCommand {
    /// Serve only the paired selection as an embedded MCP Apps resource on stdio.
    Embed {
        /// Public ID of the explicitly shared window.
        #[arg(long)]
        session: String,
    },
    /// Read the approved selection in a named Center window.
    Context {
        /// Public ID of the explicitly shared window.
        #[arg(long)]
        session: String,
    },
    /// Highlight the approved selection or connection and wait for its window to render it.
    Navigate {
        /// Public ID of the explicitly shared window.
        #[arg(long)]
        session: String,
        /// File containing `request_id`, model, subject and revision, or - for stdin.
        #[arg(long)]
        input: PathBuf,
    },
}

/// Private recipient issued by the trusted local parent. Never expose in errors.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    /// IPv4 loopback only.
    port: u16,
    /// Checkout in the original host.
    slot: u8,
    /// Public lane identity.
    session: String,
    /// Private recipient only, never the parent key.
    key: String,
}

/// A denied or unreachable window must not result in a new launch.
fn unavailable() -> CliError {
    CliError::InvalidInput(
        "Center unavailable. Check this checkout and the named window's sharing permission.".into(),
    )
}

/// One approved checkout and window for the lifetime of a command or stdio session.
struct Pair {
    /// Private child binding.
    binding: Binding,
    /// Explicit public locator.
    window: String,
    /// Observed exact checkout.
    project: ProjectInstanceId,
    /// The restricted resource needs the scoped diagram in addition to the summary.
    embedded: bool,
}

impl Pair {
    /// Never follow redirects, apply proxy environment settings or contact a remote address.
    fn request(&self, nav: Option<&Navigation>, deadline: Instant) -> io::Result<Value> {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, self.binding.port));
        let body = serde_json::to_vec(
            &json!({"op":"reviews","action":"context","slot":self.binding.slot,
            "session":self.binding.session,"window":self.window,"project_instance":self.project,"navigation":nav,"embedded":self.embedded}),
        )?;
        let remaining = || {
            deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(2))
        };
        let mut stream = TcpStream::connect_timeout(&address, remaining())?;
        stream.set_write_timeout(Some(remaining()))?;
        write!(
            stream,
            "POST /host HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.binding.key,
            body.len()
        )?;
        stream.write_all(&body)?;
        let mut response = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            stream.set_read_timeout(Some(remaining()))?;
            let n = stream.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            if response.len() + n > 32768 {
                return Err(io::ErrorKind::InvalidData.into());
            }
            response.extend_from_slice(&buffer[..n]);
        }
        let mut headers = [httparse::EMPTY_HEADER; 24];
        let mut parsed = httparse::Response::new(&mut headers);
        let Ok(httparse::Status::Complete(offset)) = parsed.parse(&response) else {
            return Err(io::ErrorKind::InvalidData.into());
        };
        if parsed.code != Some(200) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(serde_json::from_slice(&response[offset..])?)
    }

    /// A target is acknowledged only after the originating window confirms paint.
    fn perform(&self, nav: Option<&Navigation>) -> Result<Value, CliError> {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let reply = self.request(nav, deadline).map_err(|_e| unavailable())?;
            if nav.is_none() || reply["rendered"] == true {
                return Ok(reply);
            }
            if Instant::now() >= deadline {
                return Err(unavailable());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

/// Check the local project identity without opening an observer or a writer.
pub(crate) fn run(cli: &Cli, command: &CenterCommand) -> Result<(), CliError> {
    let binding: Binding = std::env::var("PROJECTATLAS_CENTER_BINDING")
        .ok()
        .filter(|s| s.len() <= 512)
        .and_then(|s| serde_json::from_str(&s).ok())
        .ok_or_else(unavailable)?;
    let (window, nav) = match command {
        CenterCommand::Context { session } | CenterCommand::Embed { session } => (session, None),
        CenterCommand::Navigate { session, input } => (
            session,
            Some(crate::memory::read_input::<Navigation>(input)?),
        ),
    };
    if binding.slot > 3
        || binding.port == 0
        || [window, &binding.key, &binding.session]
            .into_iter()
            .any(|v| v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(unavailable());
    }
    let project = open_atlas_store_read_only_for_project(&cli.db, &cli.project_root()?)?
        .project_instance_id()?
        .ok_or_else(unavailable)?;
    let pair = Pair {
        binding,
        window: window.clone(),
        project,
        embedded: matches!(command, CenterCommand::Embed { .. }),
    };
    if pair.embedded {
        return embedded::serve(pair);
    }
    let reply = pair.perform(nav.as_ref())?;
    print_output(cli.format, || encode_agent_payload(&reply), &reply)
}
