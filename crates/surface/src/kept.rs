use crate::{Drawn, http::Ask, reads::Reading};
use serde_json::Value;
use std::{collections::HashMap, fmt::Display, future::Future, sync::Arc, time::Duration};
use surface_view::{View, kept::Kept};

/// A page being drawn once for everyone, with its `Later` values left to be finished for each request.
pub struct Keeping<'a> {
    ask: &'a Ask,
    read: Reading<'a>,
}
impl Ask {
    /// Name it by what it shows, such as `product/mug`. It is kept until a topic it was told of changes.
    pub fn keep(&self, name: impl Display) -> Keeping<'_> {
        Keeping { ask: self, read: self.read(format!("{name} {} {}", self.build(), self.reader.language)).shared() }
    }
    /// `known` holds the values the page waits for, by the names it gave them. One that is missing prints nothing.
    pub fn finish(&self, kept: &Kept, known: &HashMap<&str, Value>) -> View {
        View::kept(&kept.finish(known, &self.reader, u64::MAX).unwrap_or_default())
    }
}
impl Keeping<'_> {
    pub fn told(mut self, topic: impl Display) -> Self {
        self.read = self.read.told(topic);
        self
    }
    pub fn kept(mut self, long: Duration) -> Self {
        self.read = self.read.kept(long);
        self
    }
    pub async fn draw<T: Drawn, E, F: Future<Output = Result<T, E>>>(self, make: impl FnOnce() -> F) -> Result<Arc<Kept>, E> {
        let ask = self.ask;
        self.read.weighs(32 * 1024).get(|| async { make().await.map(|m| ask.kept_from(&m)) }).await
    }
}
