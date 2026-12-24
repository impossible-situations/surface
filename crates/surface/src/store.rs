use std::{
    future::Future,
    io::{Error, ErrorKind, Result},
    path::{Component, Path, PathBuf},
    pin::Pin,
    sync::atomic::{AtomicU64, Ordering},
};

pub type Soon<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

pub trait Store: Send + Sync {
    fn get<'a>(&'a self, key: &'a str) -> Soon<'a, Option<Vec<u8>>>;
    fn put<'a>(&'a self, key: &'a str, bytes: &'a [u8]) -> Soon<'a, ()>;
}

static PART_ID: AtomicU64 = AtomicU64::new(0);

fn safe_path(root: &Path, key: &str) -> Result<PathBuf> {
    let rel = Path::new(key);
    if key.is_empty() || key.contains('\\') || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(Error::new(ErrorKind::InvalidInput, format!("invalid store key `{key}`")));
    }
    Ok(root.join(rel))
}

pub struct Folder(pub PathBuf);
impl Store for Folder {
    fn get<'a>(&'a self, key: &'a str) -> Soon<'a, Option<Vec<u8>>> {
        Box::pin(async move {
            let path = safe_path(&self.0, key)?;
            match tokio::fs::read(path).await {
                Ok(b) => Ok(Some(b)),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e),
            }
        })
    }
    fn put<'a>(&'a self, key: &'a str, bytes: &'a [u8]) -> Soon<'a, ()> {
        Box::pin(async move {
            let to = safe_path(&self.0, key)?;
            let parent = to.parent().unwrap_or(Path::new("."));
            tokio::fs::create_dir_all(parent).await?;
            let name = to.file_name().and_then(|n| n.to_str()).unwrap_or("file");
            let id = PART_ID.fetch_add(1, Ordering::Relaxed);
            let part = parent.join(format!(".{name}.{}.{id}.part", std::process::id()));
            tokio::fs::write(&part, bytes).await?;
            tokio::fs::rename(part, to).await
        })
    }
}
