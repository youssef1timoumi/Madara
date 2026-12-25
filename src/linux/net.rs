//! HTTPS, in a process of its own: see [`crate::lyrics::ask`].

use std::io::{Read, Write};
use std::time::Duration;

const MOST: u64 = 24 << 20;

fn fetch(url: &str) -> Result<Option<Vec<u8>>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent("lyrics/1")
        .build()
        .into();
    let mut answer = agent.get(url).call().map_err(|e| e.to_string())?;
    match answer.status().as_u16() {
        200 => {}
        404 => return Ok(None),
        status => return Err(format!("{url} answered {status}")),
    }
    let mut body = Vec::new();
    answer.body_mut().as_reader().take(MOST).read_to_end(&mut body).map_err(|e| e.to_string())?;
    Ok(Some(body))
}

pub fn get(host: &str, path: &str) -> Result<Option<String>, String> {
    let body = fetch(&format!("https://{host}{path}"))?;
    Ok(body.map(|b| String::from_utf8_lossy(&b).into_owned()))
}

const HELPER: &str = "--fetch";

/// Gets a cover, which some players only have a link to.
pub fn cover(url: &str) -> Option<Vec<u8>> {
    let mut command = std::process::Command::new(std::env::current_exe().ok()?);
    let out = command.args([HELPER, url]).output().ok()?;
    out.status.success().then_some(out.stdout)
}

/// That process: its exit code, if this is one.
pub fn helper() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next()? != HELPER {
        return None;
    }
    let body = fetch(&args.next().unwrap_or_default()).ok().flatten();
    Some(body.is_none_or(|b| std::io::stdout().write_all(&b).is_err()) as i32)
}
