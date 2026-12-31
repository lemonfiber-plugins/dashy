//! What this adapter says it is, and the kit that serves its contract.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release, Statement};
use lemonfiber_contract::capabilities::dashboard;
use lemonfiber_contract::Spoken;

use crate::dashy::Dashy;

/// Where Dashy's configuration directory is, in the adapter's container, which the
/// adapter shares.
pub const ADDRESS: &str = "/dashy";

/// Where Dashy answers HTTP, by its service id and the port it listens on.
pub const SERVING: &str = "http://dashy:8080";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "Dashy";

/// The Dashy release this adapter's recordings were taken from.
pub const RELEASE: &str = "4.10.4";

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// The minor of `dashboard.show` this adapter knows every operation and field up to.
const DASHBOARD_SHOW_MINOR: u32 = 0;

/// Each contract this adapter speaks, offering every operation of it.
const SPEAKS: &[Spoken] = &[dashboard::show::speaking(DASHBOARD_SHOW_MINOR)];

/// What this adapter states of itself: what it speaks and offers, and the release it supports.
fn statement() -> Statement {
    Statement {
        speaks: SPEAKS,
        upstream: UPSTREAM,
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// What this adapter says it is.
#[must_use]
pub fn about() -> About {
    statement().about()
}

/// The contract, served from `dashy` under `key`, ready while Dashy's configuration
/// directory is there to write and Dashy answers.
#[must_use]
pub fn kit(key: String, dashy: Arc<Dashy>) -> Kit {
    let asked = Arc::clone(&dashy);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, statement())
        .ready_when(ready)
        .serving(dashboard::show::served(dashy))
}

#[cfg(test)]
mod tests;
