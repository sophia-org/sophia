//! `cargo xtask check xtest-menu`: a grabbed menu, its submenu, a reused
//! dialog and a drag, driven by XTEST through a headless production session.
//!
//! WHAT IT PROVES. Menus map where the application placed them, hold the
//! pixels it drew, take their own clicks and are gone once dismissed. The
//! menu's grab goes through the session and brings it a press aimed at another
//! client. A dialog can be unmapped and shown again. A drag stays with the
//! window that took the press after it leaves that window.
//!
//! WHAT IT DOES NOT. XTEST names its own target, so physical hit testing and
//! grab routing are not exercised. There is no window manager, real toolkit,
//! XInput2 selection or scanout, and pixels are read from the frontend rather
//! than the composed output. It is not physical evidence and does not cover an
//! agent's 9P input, which refuses while a grab is held.
//!
//! `--self-test` runs four mutations that must each fail.

use std::path::Path;

use crate::headless_client_gate::{
    ClientRun, ClientSession, admitted_xtest_record, build, client_verdict, evidence_directory,
    number, require_completed, run_client_session,
};

const EXAMPLE: &str = "xtest_menu_driver";
const PASS_LINE: &str =
    "sophia_xtest_menu schema=1 status=pass menus=2 submenus=2 dialogs=2 drag=true";

/// Each mutation and the driver's finding that must end it.
const MUTATIONS: [(&str, &str); 4] = [
    ("no-grab", "dismiss_press_misrouted"),
    ("no-paint", "menu_unpainted"),
    ("misplace", "menu_misplaced"),
    ("no-admission", "xtest_absent"),
];

pub fn run(repo: &Path, arguments: &[String]) -> Result<Vec<String>, String> {
    let self_test = match arguments {
        [] => false,
        [flag] if flag == "--self-test" => true,
        [help] if help == "--help" => {
            return Ok(vec!["cargo xtask check xtest-menu [--self-test]".into()]);
        }
        _ => return Err("xtest-menu accepts only --self-test".into()),
    };
    build(repo, EXAMPLE)?;
    let output = evidence_directory(repo, "xtest-menu", self_test)?;
    let mut lines = vec![format!("evidence: {}", output.display())];
    if !self_test {
        let summary = judge(&session(repo, &output, "pass")?)
            .map_err(|reason| format!("xtest-menu failed: {reason}"))?;
        lines.push(format!("xtest-menu: pass ({summary})"));
        return Ok(lines);
    }
    for (name, finding) in MUTATIONS {
        let session = session(repo, &output, name)?;
        let verdict = client_verdict(&session.text, EXAMPLE);
        if judge(&session).is_ok() || !verdict.ends_with(&format!("reason={finding}")) {
            return Err(format!(
                "mutation {name} did not fail as {finding}: {verdict}"
            ));
        }
        lines.push(format!("mutation {name}: failed as required ({finding})"));
    }
    Ok(lines)
}

fn session(repo: &Path, output: &Path, name: &str) -> Result<ClientSession, String> {
    let client_args = match name {
        "pass" | "no-admission" => Vec::new(),
        mutation => vec![format!("--{mutation}")],
    };
    run_client_session(
        repo,
        &ClientRun {
            example: EXAMPLE,
            pass_line: PASS_LINE,
            client_args: &client_args,
            admit_xtest: name != "no-admission",
            log_path: &output.join(format!("{name}.log")),
        },
    )
}

/// Every obligation, or the first one missed.
fn judge(session: &ClientSession) -> Result<String, String> {
    require_completed(session, EXAMPLE)?;
    let grabs = |field: &str| {
        session
            .text
            .lines()
            .filter(|line| line.contains("sophia_live_explicit_pointer_grab "))
            .filter(|line| line.split_whitespace().any(|f| f == field))
            .count()
    };
    let (activated, released) = (grabs("activated=1"), grabs("released=1"));
    if (activated, released) != (2, 2) {
        return Err(format!(
            "grabs activated={activated} released={released}, not two each"
        ));
    }
    // Eight per menu, four per dialog and two for the drag.
    let buttons = number(&admitted_xtest_record(&session.text)?, "injected_buttons");
    if buttons != Some(26) {
        return Err(format!("injected_buttons={buttons:?}, not 26"));
    }
    Ok("grabs=2 injected_buttons=26".into())
}
