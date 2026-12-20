use super::{Arena, Failure, Inbox, PageSource, Viewport, Worker, CONVERT, HOME};
use lumen::{fixed::Text, text};
use lumen_internet::{AssetPolicy, Page, Protection};

pub(super) struct Document<'a> {
    pub html: &'a str,
    pub policy: Option<Protection>,
    pub assets: Option<&'a AssetPolicy>,
}

#[derive(Default)]
pub(super) struct Source {
    body: Inbox,
    url: Text<480>,
    header: Text<640>,
    pub policy: Option<Protection>,
    assets: Option<AssetPolicy>,
}

impl Source {
    pub fn capacity(&self) -> usize {
        self.body.capacity()
    }

    pub fn clear(&mut self, arena: &mut Arena) {
        self.body.clear(arena);
        *self = Self::default();
    }

    pub fn freeze(
        &mut self,
        arena: &mut Arena,
        url: &str,
        doc: Document<'_>,
    ) -> Result<(), Failure> {
        if url.len() > 480 || doc.html.is_empty() {
            return Err(Failure::Protocol);
        }
        self.body.put(arena, "", doc.html.as_bytes())?;
        self.url = Text::from_str_lossy(url);
        self.policy = doc.policy;
        self.assets = doc.assets.copied();
        Ok(())
    }

    pub fn page(&self, scripts: bool, enabled: bool) -> Page<'_> {
        Page {
            address: self.url.as_str(),
            scripts,
            external: if enabled {
                self.assets.as_ref().zip(self.body.bytes())
            } else {
                None
            },
        }
    }

    pub fn begin(&mut self, view: Viewport, url: &str) -> Result<(), Failure> {
        if !matches!(view.source, PageSource::Home | PageSource::Converter)
            && (self.url.as_str() != url || self.body.bytes().is_none())
        {
            return Err(Failure::Protocol);
        }
        let mode = match view.source {
            PageSource::Home | PageSource::Converter => "LOCAL",
            PageSource::File { scripts } => {
                if scripts {
                    "LOCAL"
                } else {
                    "READ"
                }
            }
            PageSource::Passive { .. } => "STYLED",
            PageSource::Remote { scripts: true } => {
                if self.policy.is_some_and(|p| !p.scripts()) {
                    return Err(Failure::Protocol);
                }
                "ACTIVE"
            }
            PageSource::Remote { scripts: false } => "READ",
        };
        let flags = self.policy.map_or(0, Protection::flags);
        let proof = self.policy.as_ref().map_or("", Protection::proof);

        self.header = text!(
            640,
            "LOAD\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            view.width,
            view.height,
            u8::from(view.dark),
            mode,
            url,
            u8::from(self.policy.is_some()),
            flags,
            proof,
            u8::from(view.external && self.assets.is_some()),
            u8::from(self.assets.is_some()),
            u8::from(
                self.assets
                    .as_ref()
                    .is_some_and(AssetPolicy::external_images)
            ),
            u8::from(view.web_french)
        );
        if !self.header.as_str().ends_with('\n') {
            return Err(Failure::Protocol);
        }
        Ok(())
    }

    pub fn pending(&self) -> bool {
        !self.header.is_empty()
    }

    pub fn deliver(
        &mut self,
        view: Viewport,
        worker: &mut Worker,
        arena: &mut Arena,
    ) -> Result<(), Failure> {
        let body = match view.source {
            PageSource::Home => HOME.as_bytes(),
            PageSource::Converter => CONVERT.as_bytes(),
            _ => self.body.bytes().ok_or(Failure::Protocol)?,
        };
        if worker.deliver_parts(self.header.as_str().as_bytes(), body)? {
            self.header.clear();
            if self.assets.is_none() && matches!(view.source, PageSource::Passive { .. }) {
                self.body.clear(arena);
            }
        }
        Ok(())
    }
}
