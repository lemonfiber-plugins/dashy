//! Dashy, told what it shows through the page it reads in its configuration directory,
//! `conf.yml`: its sections, each entry's link and status check, and its widgets.
//!
//! The page is written as YAML: a comment above JSON, so serde quotes every value and what
//! is written reads back exactly. Every value is held to its grammar
//! before anything is written. The panel list each write came from is kept beside the
//! page, and a page that is neither the one last written nor the one the plugin ships is
//! someone's own: it is named in the refusal and never written over.

pub mod page;

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use lemonfiber_adapter_kit::endpoint::Endpoint;
use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_ports::http::{Method, Request};
use lemonfiber_ports::service::{Failure, Panels, Showing};

use self::page::{Refused, PAGE};

/// What a failure names Dashy as.
pub const SERVICE: &str = "Dashy";

/// Where Dashy says it serves, which its health check asks.
pub const HEALTH: &str = "/healthz";

/// The mode every file is written with: Dashy reads it, and only the adapter writes it.
const MODE: u32 = 0o644;

/// The panel list the files were last written from, beside them.
pub const WRITTEN: &str = "lemonfiber-panels.json";

const READ_AS_ANOTHER: &str = "the panel list written reads back as another";

/// The page the plugin ships, which lemonfiber writes before Dashy first starts.
const SHIPPED: &str = include_str!("../config/dashy/conf.yml");

/// One Dashy, told what to show through its configuration directory.
pub struct Dashy {
    directory: PathBuf,
    serving: Endpoint,
}

impl Dashy {
    /// The Dashy whose configuration directory is shared at `directory`, serving HTTP at
    /// `serving`.
    #[must_use]
    pub fn at(directory: &Path, serving: Endpoint) -> Self {
        Self {
            directory: directory.to_path_buf(),
            serving,
        }
    }

    /// Whether Dashy's configuration directory is there to write and Dashy answers its health check
    /// with a success.
    pub async fn answers(&self) -> bool {
        let held = tokio::fs::metadata(&self.directory)
            .await
            .is_ok_and(|held| held.is_dir());
        held && self
            .serving
            .send(&asked(&self.serving))
            .await
            .is_ok_and(|answer| answer.is_success())
    }

    /// What `file` holds, or none where it is not there.
    async fn read(&self, file: &'static str) -> Result<Option<String>, Failure> {
        let directory = Shared::at(&self.directory);
        let reading = async { directory.read(&SharedName::new(file)?).await };
        reading
            .await
            .map_err(|why| self.unshared(file, &why))?
            .map(|bytes| {
                String::from_utf8(bytes)
                    .map_err(|_| self.serving.refused_in_parts(&[file, " is not text"]))
            })
            .transpose()
    }

    /// Write `contents` to `file` in Dashy's configuration directory, in one step.
    async fn put(&self, file: &'static str, contents: String) -> Result<(), Failure> {
        let directory = Shared::at(&self.directory);
        let writing = async {
            let name = SharedName::new(file)?;
            directory.write(&name, contents.into_bytes(), MODE).await
        };
        writing.await.map_err(|why| self.unshared(file, &why))
    }

    /// The panel list last written, or none where nothing was.
    async fn written(&self) -> Result<Option<Panels>, Failure> {
        self.read(WRITTEN)
            .await?
            .map(|text| {
                serde_json::from_str(&text).map_err(|_| {
                    self.serving
                        .refused_itself("the panel list written could not be read")
                })
            })
            .transpose()
    }

    /// Write lemonfiber's own page again where it is held in a form lemonfiber wrote before,
    /// which Dashy's page draws nothing from, which names nothing the plugin's proofs ask, or
    /// which names a picture at another host.
    /// Any other page is left as it is.
    ///
    /// # Errors
    ///
    /// [`Failure`] where Dashy's configuration directory cannot be read or written.
    pub async fn brought_over(&self) -> Result<(), Failure> {
        let Some(held) = self.read(PAGE).await? else {
            return Ok(());
        };
        if page::earlier_shipped(SHIPPED).contains(&held) {
            return self.put(PAGE, SHIPPED.to_owned()).await;
        }
        let Some(written) = self.written().await? else {
            return Ok(());
        };
        let earlier = page::earlier(&written).map_err(|why| self.uncarried(&why))?;
        if earlier.contains(&held) {
            return self.put(PAGE, self.rendered(&written)?).await;
        }
        Ok(())
    }

    /// Whether the page is someone's own: neither the one last written from `written`,
    /// nor the one the plugin ships, nor absent.
    async fn edited(&self, written: Option<&Panels>) -> Result<bool, Failure> {
        let ours = written.map(|panels| self.rendered(panels)).transpose()?;
        Ok(self
            .read(PAGE)
            .await?
            .is_some_and(|held| held != SHIPPED && Some(&held) != ours.as_ref()))
    }

    /// The page Dashy reads for `panels`, or the refusal saying what of them no page carries.
    fn rendered(&self, panels: &Panels) -> Result<String, Failure> {
        page::rendered(panels).map_err(|why| self.uncarried(&why))
    }

    /// A panel list holding what no page could carry, refused saying what it is.
    fn uncarried(&self, why: &Refused) -> Failure {
        self.serving.refused_itself(match why {
            Refused::Address(_) => {
                "an address in the panel list is not an http or https address, or carries a part its place does not"
            }
            Refused::Icon(_) => {
                "an icon in the panel list is not an icon's name or address"
            }
            Refused::Unreached(_) => {
                "an address in the panel list is not on a host the list names, the services on the stack's network Dashy's server alone is let reach"
            }
            Refused::Text(_) => {
                "a text in the panel list holds what Dashy would expand, markup, or a character no label carries"
            }
        })
    }

    /// Why `file` in Dashy's configuration directory could not be reached: a link or a file that
    /// is not plain is refused by name, and a directory that is not there to read or write leaves
    /// Dashy unavailable.
    fn unshared(&self, file: &'static str, why: &Unshared) -> Failure {
        let why = match why {
            Unshared::Failed(..) => {
                return Failure::Unavailable {
                    service: SERVICE.to_owned(),
                }
            }
            Unshared::Named(_) | Unshared::Linked(_) => " is a link or not a plain file",
            Unshared::Large(_) => " is larger than any this adapter reads",
        };
        self.serving.refused_in_parts(&[file, why])
    }
}

/// A plain `GET` of its health check, which Dashy answers once it serves.
fn asked(serving: &Endpoint) -> Request {
    Request {
        method: Method::Get,
        url: serving.url(HEALTH),
        headers: Vec::new(),
        body: None,
        pinned: None,
        deadline: None,
    }
}

#[async_trait]
impl Showing for Dashy {
    async fn apply(&self, panels: &Panels) -> Result<(), Failure> {
        let rendered = self.rendered(panels)?;
        let written = self.written().await?;
        if self.edited(written.as_ref()).await? {
            return Err(self
                .serving
                .refused_in_parts(&[PAGE, " was changed by hand, so it is left as it is"]));
        }
        let record = serde_json::to_string(panels).unwrap_or_default();
        self.put(WRITTEN, record).await?;
        self.put(PAGE, rendered).await?;
        let is_kept = self.panels().await? == *panels;
        is_kept
            .then_some(())
            .ok_or_else(|| self.serving.refused_itself(READ_AS_ANOTHER))
    }

    async fn panels(&self) -> Result<Panels, Failure> {
        let written = self.written().await?;
        if self.edited(written.as_ref()).await? {
            return Err(self.serving.refused_in_parts(&[
                PAGE,
                " was changed by hand, so what it shows is not lemonfiber's",
            ]));
        }
        Ok(written.unwrap_or(Panels {
            groups: Vec::new(),
            widgets: Vec::new(),
            hosts: Vec::new(),
        }))
    }
}

#[cfg(test)]
pub(crate) mod tests;
