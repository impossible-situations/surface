use crate::{ViewModel, http::Ask, reads::Reading};
use serde_json::Value;
use std::{collections::HashMap, fmt::Display, future::Future, sync::Arc, time::Duration};
use surface_view::{View, kept::Kept};

pub struct Keeping<'a> {
    ask: &'a Ask,
    read: Reading<'a>,
}
impl Ask {
    pub fn keep(&self, name: impl Display) -> Keeping<'_> {
        Keeping {
            ask: self,
            read: self.read(format!("{name} {} {} {}", self.build(), self.reader.language, self.reader.zone_name)).shared(),
        }
    }
    pub fn finish(&self, kept: &Kept, known: &HashMap<&str, Value>) -> View {
        View::kept(&kept.finish(known, &self.reader, u64::MAX).unwrap_or_default())
    }
}
impl Keeping<'_> {
    pub fn told(mut self, topic: impl Display) -> Self {
        self.read = self.read.told(topic);
        self
    }
    pub fn ttl(mut self, long: Duration) -> Self {
        self.read = self.read.ttl(long);
        self
    }
    pub async fn draw<T: ViewModel, E, F: Future<Output = Result<T, E>>>(self, make: impl FnOnce() -> F) -> Result<Arc<Kept>, E> {
        let ask = self.ask;
        self.read.weight(32 * 1024).get(|| async { make().await.map(|m| ask.kept_from(&m)) }).await
    }
}
