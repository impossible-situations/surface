use std::{
    future::Future,
    io::{ErrorKind, Result},
    path::{Path, PathBuf},
    pin::Pin,
};

pub type Soon<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// Where files of older releases are kept. An app gives its own to use a bucket.
pub trait Store: Send + Sync {
    /// `None` means the store does not have it. An error means the store could not say.
    fn get<'a>(&'a self, key: &'a str) -> Soon<'a, Option<Vec<u8>>>;
    fn put<'a>(&'a self, key: &'a str, bytes: &'a [u8]) -> Soon<'a, ()>;
}

pub struct Folder(pub PathBuf);
impl Store for Folder {
    fn get<'a>(&'a self, key: &'a str) -> Soon<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            match tokio::fs::read(self.0.join(key)).await {
                Ok(b) => Ok(Some(b)),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            }
        })
    }
    fn put<'a>(&'a self, key: &'a str, bytes: &'a [u8]) -> Soon<'a, ()> {
        Box::pin(async move {
            let to = self.0.join(key);
            tokio::fs::create_dir_all(to.parent().unwrap_or(Path::new("."))).await?;
            let part = to.with_extension("part");
            tokio::fs::write(&part, bytes).await?;
            tokio::fs::rename(part, to).await
        })
    }
}
