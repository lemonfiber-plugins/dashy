//! Every proof the manifest declares, held to the pages lemonfiber writes: the core asks
//! them of the running service at install and at update, whichever page it holds by then.

use dashy_adapter::adapter::SERVING;
use dashy_adapter::dashy::page::rendered;
use lemonfiber_ports::service::{Entry, EntryWidget, Group, PageWidget, Panels};
use serde_json::Value;
use url::Url;

/// The proofs of what Dashy's server does with an address the page names.
const NAMED: [&str; 2] = ["dashy.named-check-answers", "dashy.redirect-not-followed"];

/// What a request asks that Dashy's server answers from the page it holds.
enum Asks {
    /// Its page itself.
    Page,
    /// That it save the page.
    Save,
    /// A status check of an address.
    Check(String),
    /// A forward to an address.
    Forward(String),
    /// Nothing the page decides.
    Nothing,
}

fn asks(proof: &Value) -> Option<Asks> {
    let text = |pointer: &str| proof.pointer(pointer).and_then(Value::as_str);
    let asked = Url::parse(&format!("{SERVING}{}", text("/request/path")?)).ok()?;
    match (text("/request/method")?, asked.path()) {
        ("GET", "/conf.yml") => Some(Asks::Page),
        ("POST", "/config-manager/save") => Some(Asks::Save),
        ("GET", "/status-check") => asked
            .query_pairs()
            .find(|(name, _)| name == "url")
            .map(|(_, address)| Asks::Check(address.into_owned())),
        ("GET", "/cors-proxy") => {
            text("/request/headers/Target-URL").map(|address| Asks::Forward(address.to_owned()))
        }
        ("GET", "/ping-check") | ("POST", "/cors-proxy") => Some(Asks::Nothing),
        _ => None,
    }
}

fn proofs() -> Vec<Value> {
    let manifest: Value = toml::from_str(include_str!("../plugin.toml")).unwrap_or_default();
    manifest
        .pointer("/proof")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn each<'a>(of: &'a Value, list: &str) -> impl Iterator<Item = &'a Value> {
    of.get(list).and_then(Value::as_array).into_iter().flatten()
}

/// The addresses the image's server checks: each item's that asks for a check.
fn checks(page: &Value) -> Vec<Url> {
    each(page, "sections")
        .flat_map(|section| each(section, "items"))
        .filter(|item| item.get("statusCheck") == Some(&Value::Bool(true)))
        .filter_map(|item| item.get("statusCheckUrl").or_else(|| item.get("url")))
        .filter_map(|address| Url::parse(address.as_str()?).ok())
        .collect()
}

/// The addresses the image's server forwards to: the two of each status page widget.
fn forwards(page: &Value) -> Vec<Url> {
    each(page, "sections")
        .flat_map(|section| each(section, "widgets"))
        .filter_map(|widget| {
            let host = widget.pointer("/options/host")?.as_str()?;
            let slug = widget.pointer("/options/slug")?.as_str()?;
            Some([
                format!("{host}/api/status-page/heartbeat/{slug}"),
                format!("{host}/api/status-page/{slug}"),
            ])
        })
        .flatten()
        .filter_map(|address| Url::parse(&address).ok())
        .collect()
}

fn entry(id: &str, check: &str, widget: Option<EntryWidget>) -> Entry {
    Entry {
        name: id.to_owned(),
        icon: format!("{id}.png"),
        link: format!("http://192.0.2.10/{id}"),
        description: String::new(),
        check: Some(check.to_owned()),
        widget,
    }
}

/// A page showing Dashy, Sonarr and a monitor with its status page, each at the check the
/// core gives it.
fn stack() -> String {
    rendered(&Panels {
        groups: vec![Group {
            name: "Stack".to_owned(),
            entries: vec![
                entry("dashy", "http://dashy:8080/healthz", None),
                entry("sonarr", "http://sonarr:8989/ping", None),
                entry(
                    "uptime-kuma",
                    "http://uptime-kuma:3001/",
                    Some(EntryWidget::StatusPage {
                        url: "http://uptime-kuma:3001".to_owned(),
                        page: "household".to_owned(),
                    }),
                ),
            ],
        }],
        widgets: vec![PageWidget::Resources],
        hosts: ["dashy", "sonarr", "uptime-kuma"]
            .map(str::to_owned)
            .to_vec(),
    })
    .unwrap_or_default()
}

fn id(proof: &Value) -> &str {
    proof.get("id").and_then(Value::as_str).unwrap_or_default()
}

/// Whether `proof` holds of a server holding the page `body`.
fn holds(proof: &Value, body: &str) -> bool {
    let page: Value = serde_norway::from_str(body).unwrap_or_default();
    let named = |addresses: &[Url], address: &str| {
        Url::parse(address).is_ok_and(|address| addresses.contains(&address))
    };
    match asks(proof) {
        Some(Asks::Page) => proof
            .pointer("/expect/body_starts_with")
            .and_then(Value::as_str)
            .is_some_and(|begins| body.starts_with(begins)),
        Some(Asks::Save) => {
            page.pointer("/appConfig/preventWriteToDisk") == Some(&Value::Bool(true))
        }
        Some(Asks::Check(address)) => named(&checks(&page), &address) == NAMED.contains(&id(proof)),
        Some(Asks::Forward(address)) => !named(&forwards(&page), &address),
        Some(Asks::Nothing) => true,
        None => false,
    }
}

fn broken(body: &str) -> Vec<String> {
    proofs()
        .iter()
        .filter(|proof| !holds(proof, body))
        .map(|proof| id(proof).to_owned())
        .collect()
}

#[test]
fn every_proof_declared_holds_of_the_shipped_page_and_of_a_page_showing_the_stack() {
    let declared = proofs();
    let ids: Vec<&str> = declared.iter().map(id).collect();
    assert!(NAMED.iter().all(|named| ids.contains(named)), "{ids:?}");

    for body in [include_str!("../config/dashy/conf.yml"), &stack()] {
        assert_eq!(broken(body), Vec::<String>::new(), "{body}");
    }
}

#[test]
fn a_page_whose_hosts_hold_no_dashy_breaks_the_proofs_of_a_named_address_alone() {
    let without = rendered(&Panels {
        groups: Vec::new(),
        widgets: Vec::new(),
        hosts: vec!["sonarr".to_owned()],
    })
    .unwrap_or_default();

    assert_eq!(broken(&without), NAMED);
}
