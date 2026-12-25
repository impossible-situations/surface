use std::{fmt::Display, time::Duration};
use surface::changes::{Batch, Log, Published, Source, Told};

#[derive(Clone)]
pub struct Memory(Log);

impl Memory {
    pub fn new(max_entries: usize) -> Memory {
        Memory(Log::new(max_entries))
    }
    pub fn tell(&self, topics: impl IntoIterator<Item = impl Display>) {
        self.0.tell(topics)
    }
    pub async fn after(&self, order: u64, at: u64, wait: Duration) -> Batch {
        self.0.after(order, at, wait).await
    }
}

impl Default for Memory {
    fn default() -> Memory {
        Memory::new(10_000)
    }
}

impl Source for Memory {
    fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_> {
        self.0.next(order, at, wait)
    }
    fn publish<'a>(&'a self, topics: &'a [String]) -> Published<'a> {
        self.0.publish(topics)
    }
}
