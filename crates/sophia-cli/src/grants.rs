//! Local issuer commands run before Session option and tracing setup.
//! Everything after the separator belongs to the replacement executable.
use sophia_namespace_client::{
    DIRECTORY_ENV, Namespace,
    provision::{Error, ISSUER_ENV, Request, ResultRecord},
};
use std::{
    env,
    ffi::OsStr,
    os::{fd::AsRawFd, unix::process::CommandExt},
    process::Command,
};

const USAGE: &str =
    "sophia run --recipe NAME -- PROGRAM [ARG...]\nsophia grants [renew ID|revoke ID|reset]";
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn number(s: &OsStr) -> Result<u64> {
    let n = s
        .to_str()
        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
        .filter(|v| *v != 0)
        .ok_or(USAGE)?;
    Ok(n)
}

pub(super) fn dispatch() -> Result<bool> {
    let mut args = env::args_os().skip(1);
    let Some(name) = args.next() else {
        return Ok(false);
    };
    if name != "run" && name != "grants" {
        return Ok(false);
    }
    let args = args.collect::<Vec<_>>();
    if matches!(args.as_slice(),[s] if s=="--help" || s=="-h") {
        println!("{USAGE}");
        return Ok(true);
    }
    let request = match (name.to_str(), args.as_slice()) {
        (Some("run"), [key, recipe, separator, program, ..])
            if key == "--recipe" && separator == "--" && !program.is_empty() =>
        {
            Request::Issue(recipe.to_str().ok_or(USAGE)?)
        }
        (Some("grants"), []) => Request::List,
        (Some("grants"), [s]) if s == "reset" => Request::Reset,
        (Some("grants"), [s, id]) if s == "renew" => Request::Renew(number(id)?),
        (Some("grants"), [s, id]) if s == "revoke" => Request::Revoke(number(id)?),
        _ => return Err(USAGE.into()),
    };
    let raw = env::var(ISSUER_ENV)
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|n| *n >= 3)
        .ok_or("this launch has no grant issuer")?;
    let issuer = sophia_linux_peer::duplicate_inherited_fd(raw)?;
    if rustix::net::sockopt::socket_type(&issuer)? != rustix::net::SocketType::SEQPACKET {
        return Err("invalid grant issuer descriptor".into());
    }
    let result = Namespace::from_env()?
        .provision(issuer, request)
        .map_err(|e| match e {
            Error::Denied => "issuer policy refused the request",
            Error::Unknown => "unknown grant",
            Error::Unavailable => "grant service unavailable",
            Error::Invalid => "invalid provisioning request or reply",
            Error::Io(_) | Error::Wire(_) => "provisioning transport failed",
        })?;
    match result {
        ResultRecord::Done => println!("done"),
        ResultRecord::List(rows) => {
            for entry in rows {
                println!("{}\t{}\t{}s", entry.grant, entry.recipe, entry.lifetime);
            }
        }
        ResultRecord::Granted {
            relay, directory, ..
        } => {
            let mut cmd = Command::new(&args[3]);
            cmd.args(&args[4..])
                .env_remove(ISSUER_ENV)
                .env(DIRECTORY_ENV, directory)
                .env(
                    sophia_runtime::LAUNCH_AUTH_FD_ENV,
                    relay.as_raw_fd().to_string(),
                );
            // The hook makes all inherited descriptors above stdio close on
            // exec, including the original issuer and the terminal's relay.
            sophia_linux_peer::inherit_one_fd_on_exec(&mut cmd, relay.into())?;
            return Err(cmd.exec().into());
        }
    }
    Ok(true)
}
