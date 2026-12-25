use std::{
  collections::HashMap,
  future::Future,
  hash::{BuildHasher, RandomState},
  io,
  pin::Pin,
  time::Duration,
};
use surface::changes::{Batch, Published, Source, Told};
use tokio::{
  io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
  net::TcpStream,
  sync::Mutex,
  time::{Instant, timeout},
};

pub trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> AsyncStream for T {}

pub type Connected<S, E> = Pin<Box<dyn Future<Output = Result<S, E>> + Send>>;

pub trait MakeTls: Clone + Send + Sync + 'static {
  type Stream: AsyncStream;
  type Error: std::error::Error + Send + Sync + 'static;
  fn connect(&self, host: &str, stream: TcpStream) -> Connected<Self::Stream, Self::Error>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NoTls;

impl MakeTls for NoTls {
  type Stream = TcpStream;
  type Error = io::Error;
  fn connect(&self, _host: &str, stream: TcpStream) -> Connected<TcpStream, io::Error> {
    Box::pin(async move { Ok(stream) })
  }
}

#[derive(Clone, Debug)]
pub struct ValkeyConfig {
  pub host: String,
  pub port: u16,
  pub username: Option<String>,
  pub password: Option<String>,
  pub db: u8,
  pub tls: bool,
  pub prefix: String,
  pub max_entries: usize,
  pub connect_timeout: Duration,
}

impl ValkeyConfig {
  pub fn parse(url: &str) -> Result<ValkeyConfig, String> {
    let (tls, rest) = if let Some(rest) = url.strip_prefix("valkeys://").or_else(|| url.strip_prefix("rediss://")) {
      (true, rest)
    } else if let Some(rest) = url.strip_prefix("valkey://").or_else(|| url.strip_prefix("redis://")) {
      (false, rest)
    } else {
      return Err(format!("invalid valkey url `{url}`: expected valkey://, valkeys://, redis://, or rediss://"));
    };
    let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    let (auth, hostport) = authority.rsplit_once('@').map_or((None, authority), |(a, h)| (Some(a), h));
    let (username, password) = match auth {
      None => (None, None),
      Some(a) => match a.split_once(':') {
        Some((u, p)) => (if u.is_empty() { None } else { Some(decode(u)) }, if p.is_empty() { None } else { Some(decode(p)) }),
        None => (None, if a.is_empty() { None } else { Some(decode(a)) }),
      },
    };
    let (host, port) = if let Some(after) = hostport.strip_prefix('[') {
      let (h, tail) = after.split_once(']').ok_or_else(|| format!("invalid IPv6 host in `{url}`"))?;
      let port = match tail.strip_prefix(':') {
        Some(p) => p.parse::<u16>().map_err(|_| format!("invalid port `{p}`"))?,
        None if tail.is_empty() => 6379,
        None => return Err(format!("invalid host `{hostport}`")),
      };
      (h.to_string(), port)
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
      (h.to_string(), p.parse::<u16>().map_err(|_| format!("invalid port `{p}`"))?)
    } else {
      (hostport.to_string(), 6379)
    };
    if host.is_empty() {
      return Err(format!("missing host in `{url}`"));
    }
    let db = if path.is_empty() {
      0
    } else {
      let clean = path.split('?').next().unwrap_or("");
      if clean.is_empty() { 0 } else { clean.parse::<u8>().map_err(|_| format!("invalid db `{clean}`"))? }
    };
    Ok(ValkeyConfig {
      host,
      port,
      username,
      password,
      db,
      tls,
      prefix: "surface".into(),
      max_entries: 50_000,
      connect_timeout: Duration::from_secs(5),
    })
  }
  pub fn prefix(mut self, prefix: impl Into<String>) -> ValkeyConfig {
    self.prefix = prefix.into();
    self
  }
  pub fn max_entries(mut self, max_entries: usize) -> ValkeyConfig {
    self.max_entries = max_entries.max(1);
    self
  }
  pub fn connect_timeout(mut self, timeout: Duration) -> ValkeyConfig {
    self.connect_timeout = timeout;
    self
  }
  fn keys(&self) -> [String; 4] {
    let p = &self.prefix;
    [format!("{{{p}}}:epoch"), format!("{{{p}}}:seq"), format!("{{{p}}}:floor"), format!("{{{p}}}:changes")]
  }
}

fn decode(s: &str) -> String {
  let mut out = Vec::with_capacity(s.len());
  let b = s.as_bytes();
  let mut i = 0;
  while i < b.len() {
    if b[i] == b'%'
      && i + 2 < b.len()
      && let Ok(hex) = std::str::from_utf8(&b[i + 1..i + 3])
      && let Ok(v) = u8::from_str_radix(hex, 16)
    {
      out.push(v);
      i += 3;
      continue;
    }
    out.push(b[i]);
    i += 1;
  }
  String::from_utf8_lossy(&out).into_owned()
}

const MAX_BULK: usize = 16 << 20;
const MAX_ARRAY: usize = 1 << 20;
const MAX_DEPTH: usize = 16;

#[derive(Debug)]
enum Resp {
  Simple(String),
  Int(i64),
  Bulk(Vec<u8>),
  Array(Vec<Resp>),
  Null,
}

impl Resp {
  fn as_str(&self) -> Option<&str> {
    match self {
      Resp::Simple(s) => Some(s),
      Resp::Bulk(b) => std::str::from_utf8(b).ok(),
      _ => None,
    }
  }
  fn as_u64(&self) -> Option<u64> {
    match self {
      Resp::Int(n) => u64::try_from(*n).ok(),
      Resp::Simple(s) => s.parse().ok(),
      Resp::Bulk(b) => std::str::from_utf8(b).ok()?.parse().ok(),
      _ => None,
    }
  }
}

struct Conn<S> {
  io: BufReader<S>,
}

impl<S: AsyncStream> Conn<S> {
  fn new(stream: S) -> Conn<S> {
    Conn { io: BufReader::new(stream) }
  }
  async fn cmd(&mut self, args: &[&[u8]]) -> Result<Resp, String> {
    let mut buf = Vec::with_capacity(64 + args.iter().map(|a| a.len() + 12).sum::<usize>());
    buf.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
    for a in args {
      buf.extend_from_slice(format!("${}\r\n", a.len()).as_bytes());
      buf.extend_from_slice(a);
      buf.extend_from_slice(b"\r\n");
    }
    self.io.get_mut().write_all(&buf).await.map_err(|e| e.to_string())?;
    self.io.get_mut().flush().await.map_err(|e| e.to_string())?;
    self.read_value(0).await
  }
  async fn read_line(&mut self) -> Result<String, String> {
    let mut line = Vec::new();
    let n = self.io.read_until(b'\n', &mut line).await.map_err(|e| e.to_string())?;
    if n == 0 {
      return Err("valkey connection closed".into());
    }
    if line.ends_with(b"\n") {
      line.pop();
    }
    if line.ends_with(b"\r") {
      line.pop();
    }
    String::from_utf8(line).map_err(|e| e.to_string())
  }
  fn read_value(&mut self, depth: usize) -> Pin<Box<dyn Future<Output = Result<Resp, String>> + Send + '_>> {
    Box::pin(async move {
      if depth > MAX_DEPTH {
        return Err("resp nesting too deep".into());
      }
      let mut prefix = [0u8; 1];
      self.io.read_exact(&mut prefix).await.map_err(|e| e.to_string())?;
      match prefix[0] {
        b'+' => Ok(Resp::Simple(self.read_line().await?)),
        b'-' => Err(self.read_line().await?),
        b':' => {
          let line = self.read_line().await?;
          line.parse::<i64>().map(Resp::Int).map_err(|_| format!("invalid resp integer `{line}`"))
        }
        b'$' => {
          let line = self.read_line().await?;
          let len = line.parse::<isize>().map_err(|_| format!("invalid bulk length `{line}`"))?;
          if len < 0 {
            return Ok(Resp::Null);
          }
          let len = len as usize;
          if len > MAX_BULK {
            return Err(format!("resp bulk string too large: {len}"));
          }
          let mut data = vec![0u8; len];
          self.io.read_exact(&mut data).await.map_err(|e| e.to_string())?;
          let mut crlf = [0u8; 2];
          self.io.read_exact(&mut crlf).await.map_err(|e| e.to_string())?;
          Ok(Resp::Bulk(data))
        }
        b'*' | b'~' | b'>' => {
          let line = self.read_line().await?;
          let len = line.parse::<isize>().map_err(|_| format!("invalid array length `{line}`"))?;
          if len < 0 {
            return Ok(Resp::Null);
          }
          let len = len as usize;
          if len > MAX_ARRAY {
            return Err(format!("resp array too large: {len}"));
          }
          let mut items = Vec::with_capacity(len.min(1024));
          for _ in 0..len {
            items.push(self.read_value(depth + 1).await?);
          }
          Ok(Resp::Array(items))
        }
        b'%' => {
          let line = self.read_line().await?;
          let len = line.parse::<usize>().map_err(|_| format!("invalid map length `{line}`"))?;
          if len > MAX_ARRAY / 2 {
            return Err(format!("resp map too large: {len}"));
          }
          let mut items = Vec::with_capacity((len * 2).min(1024));
          for _ in 0..len * 2 {
            items.push(self.read_value(depth + 1).await?);
          }
          Ok(Resp::Array(items))
        }
        b'_' => {
          let _ = self.read_line().await?;
          Ok(Resp::Null)
        }
        b'#' | b',' => Ok(Resp::Simple(self.read_line().await?)),
        other => Err(format!("unexpected resp prefix `{}`", other as char)),
      }
    })
  }
}

const PUBLISH_LUA: &str = "
if redis.call('EXISTS', KEYS[1]) == 0 then
  redis.call('SET', KEYS[1], ARGV[1])
  redis.call('SET', KEYS[2], '0')
  redis.call('SET', KEYS[3], '1')
  redis.call('DEL', KEYS[4])
end
local seq = redis.call('INCR', KEYS[2])
local args = {KEYS[4], 'MAXLEN', ARGV[2], tostring(seq) .. '-0'}
for i = 3, #ARGV do
  args[#args + 1] = tostring(i - 2)
  args[#args + 1] = ARGV[i]
end
redis.call('XADD', unpack(args))
local first = redis.call('XRANGE', KEYS[4], '-', '+', 'COUNT', 1)
if #first > 0 then
  local id = first[1][1]
  local dash = string.find(id, '-', 1, true)
  local fseq = tonumber(string.sub(id, 1, dash - 1))
  local cur = tonumber(redis.call('GET', KEYS[3]) or '1')
  if fseq and fseq > cur then
    redis.call('SET', KEYS[3], tostring(fseq))
  end
end
return {redis.call('GET', KEYS[1]), seq}
";

const READ_LUA: &str = "
local epoch = redis.call('GET', KEYS[1])
if not epoch then
  redis.call('SET', KEYS[1], ARGV[3])
  redis.call('SET', KEYS[2], '0')
  redis.call('SET', KEYS[3], '1')
  redis.call('DEL', KEYS[4])
  return {ARGV[3], 1, 1, {}}
end
local seq = tonumber(redis.call('GET', KEYS[2]) or '0')
local floor = tonumber(redis.call('GET', KEYS[3]) or '1')
local upto = seq + 1
local want_at = tonumber(ARGV[2])
if epoch ~= ARGV[1] or want_at > upto then
  return {epoch, upto, floor, {}}
end
local rows = redis.call('XRANGE', KEYS[4], tostring(math.max(want_at, floor)) .. '-0', '+')
return {epoch, upto, floor, rows}
";

fn fresh_epoch() -> String {
  ((RandomState::new().hash_one(0) >> 16).max(1)).to_string()
}

pub struct Valkey<T: MakeTls = NoTls> {
  config: ValkeyConfig,
  tls: T,
  keys: [String; 4],
  reader: Mutex<Option<Conn<T::Stream>>>,
  writer: Mutex<Option<Conn<T::Stream>>>,
}

impl<T: MakeTls> Valkey<T> {
  pub fn new(url: &str, tls: T) -> Result<Valkey<T>, String> {
    Ok(Valkey::from_config(ValkeyConfig::parse(url)?, tls))
  }
  pub fn from_config(config: ValkeyConfig, tls: T) -> Valkey<T> {
    let keys = config.keys();
    Valkey { config, tls, keys, reader: Mutex::new(None), writer: Mutex::new(None) }
  }

  async fn connect(&self) -> Result<Conn<T::Stream>, String> {
    let addr = (self.config.host.as_str(), self.config.port);
    let tcp = timeout(self.config.connect_timeout, TcpStream::connect(addr))
      .await
      .map_err(|_| format!("valkey connect timed out ({}:{})", self.config.host, self.config.port))?
      .map_err(|e| e.to_string())?;
    let _ = tcp.set_nodelay(true);
    let stream = timeout(self.config.connect_timeout, self.tls.connect(&self.config.host, tcp))
      .await
      .map_err(|_| "valkey TLS handshake timed out".to_string())?
      .map_err(|e| e.to_string())?;
    let mut conn = Conn::new(stream);
    if let Some(pass) = &self.config.password {
      let auth = match &self.config.username {
        Some(user) => timeout(self.config.connect_timeout, conn.cmd(&[b"AUTH", user.as_bytes(), pass.as_bytes()])).await,
        None => timeout(self.config.connect_timeout, conn.cmd(&[b"AUTH", pass.as_bytes()])).await,
      };
      auth.map_err(|_| "valkey AUTH timed out".to_string())??;
    }
    if self.config.db != 0 {
      let db = self.config.db.to_string();
      timeout(self.config.connect_timeout, conn.cmd(&[b"SELECT", db.as_bytes()]))
        .await
        .map_err(|_| "valkey SELECT timed out".to_string())??;
    }
    Ok(conn)
  }

  async fn take(&self, slot: &Mutex<Option<Conn<T::Stream>>>) -> Result<Conn<T::Stream>, String> {
    if let Some(c) = slot.lock().await.take() {
      return Ok(c);
    }
    self.connect().await
  }

  async fn put(slot: &Mutex<Option<Conn<T::Stream>>>, conn: Conn<T::Stream>) {
    *slot.lock().await = Some(conn);
  }

  pub async fn tell(&self, topics: &[String]) -> Result<(), String> {
    if topics.is_empty() {
      return Ok(());
    }
    let epoch = fresh_epoch();
    let max = self.config.max_entries.to_string();
    let mut args: Vec<&[u8]> = Vec::with_capacity(9 + topics.len());
    args.extend_from_slice(&[
      b"EVAL",
      PUBLISH_LUA.as_bytes(),
      b"4",
      self.keys[0].as_bytes(),
      self.keys[1].as_bytes(),
      self.keys[2].as_bytes(),
      self.keys[3].as_bytes(),
      epoch.as_bytes(),
      max.as_bytes(),
    ]);
    for t in topics {
      args.push(t.as_bytes());
    }
    let limit = self.config.connect_timeout;
    let mut guard = self.writer.lock().await;
    let mut conn = match guard.take() {
      Some(c) => c,
      None => self.connect().await?,
    };
    if !matches!(timeout(limit, conn.cmd(&args)).await, Ok(Ok(_))) {
      conn = self.connect().await?;
      timeout(limit, conn.cmd(&args)).await.map_err(|_| "valkey did not answer".to_string())??;
    }
    *guard = Some(conn);
    Ok(())
  }

  async fn read_batch(&self, conn: &mut Conn<T::Stream>, order: u64, at: u64) -> Result<Batch, String> {
    let want_order = order.to_string();
    let want_at = at.to_string();
    let fallback = fresh_epoch();
    let resp = conn
      .cmd(&[
        b"EVAL",
        READ_LUA.as_bytes(),
        b"4",
        self.keys[0].as_bytes(),
        self.keys[1].as_bytes(),
        self.keys[2].as_bytes(),
        self.keys[3].as_bytes(),
        want_order.as_bytes(),
        want_at.as_bytes(),
        fallback.as_bytes(),
      ])
      .await?;
    let Resp::Array(items) = resp else {
      return Err("unexpected valkey read response".into());
    };
    if items.len() < 4 {
      return Err("short valkey read response".into());
    }
    let epoch = items[0].as_u64().ok_or("invalid valkey epoch")?;
    let upto = items[1].as_u64().ok_or("invalid valkey upto")?;
    let from = items[2].as_u64().ok_or("invalid valkey floor")?;
    let mut latest: HashMap<String, u64> = HashMap::new();
    if let Resp::Array(rows) = &items[3] {
      for row in rows {
        let Resp::Array(pair) = row else { continue };
        let Some(id) = pair.first().and_then(Resp::as_str) else { continue };
        let Some(entry_seq) = id.split_once('-').and_then(|(s, _)| s.parse::<u64>().ok()) else { continue };
        if let Some(Resp::Array(fields)) = pair.get(1) {
          for [_, val] in fields.as_chunks::<2>().0 {
            if let Some(topic) = val.as_str() {
              let slot = latest.entry(topic.to_string()).or_default();
              *slot = (*slot).max(entry_seq);
            }
          }
        }
      }
    }
    Ok(Batch { order: epoch, upto, head: upto, from, topics: latest.into_iter().collect() })
  }

  async fn wait_once(&self, conn: &mut Conn<T::Stream>, order: u64, at: u64, wait: Duration) -> Result<Batch, String> {
    let first = self.read_batch(conn, order, at).await?;
    if first.order != order || !first.topics.is_empty() || first.from > at || wait.is_zero() {
      return Ok(first);
    }
    let ms = (wait.as_millis().clamp(1, 30_000) as u64).to_string();
    let after = format!("{}-0", first.upto.saturating_sub(1));
    let resp =
      conn.cmd(&[b"XREAD", b"BLOCK", ms.as_bytes(), b"COUNT", b"1", b"STREAMS", self.keys[3].as_bytes(), after.as_bytes()]).await?;
    if matches!(resp, Resp::Null) {
      return Ok(first);
    }
    self.read_batch(conn, order, at).await
  }

  async fn wait(&self, order: u64, at: u64, wait: Duration) -> Result<Batch, String> {
    let deadline = Instant::now() + wait;
    let mut conn = self.take(&self.reader).await?;
    let batch = match self.wait_once(&mut conn, order, at, wait).await {
      Ok(batch) => batch,
      Err(_) => {
        conn = self.connect().await?;
        let left = deadline.saturating_duration_since(Instant::now());
        self.wait_once(&mut conn, order, at, left).await?
      }
    };
    Self::put(&self.reader, conn).await;
    Ok(batch)
  }
}

impl Valkey<NoTls> {
  pub fn connect_no_tls(url: &str) -> Result<Valkey<NoTls>, String> {
    let config = ValkeyConfig::parse(url)?;
    if config.tls {
      return Err("valkeys:// and rediss:// require TLS; use Valkey::new with a MakeTls connector".into());
    }
    Ok(Valkey::from_config(config, NoTls))
  }
}

impl<T: MakeTls> Source for Valkey<T> {
  fn next(&self, order: u64, at: u64, wait: Duration) -> Told<'_> {
    Box::pin(async move { self.wait(order, at, wait).await })
  }
  fn publish<'a>(&'a self, topics: &'a [String]) -> Published<'a> {
    Box::pin(async move { self.tell(topics).await })
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
  };
  use tokio::net::TcpListener;

  async fn read_cmd(conn: &mut Conn<TcpStream>) -> Option<Vec<String>> {
    let Resp::Array(items) = conn.read_value(0).await.ok()? else { return None };
    Some(items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
  }

  #[test]
  fn parses_valkey_urls() {
    let c = ValkeyConfig::parse("valkey://127.0.0.1:6380/2").unwrap();
    assert_eq!((c.host.as_str(), c.port, c.db, c.tls, c.username, c.password), ("127.0.0.1", 6380, 2, false, None, None));

    let c = ValkeyConfig::parse("redis://alice:s%40cret@[::1]:6379").unwrap();
    assert_eq!(c.host, "::1");
    assert_eq!(c.port, 6379);
    assert!(!c.tls);
    assert_eq!(c.username.as_deref(), Some("alice"));
    assert_eq!(c.password.as_deref(), Some("s@cret"));

    assert!(ValkeyConfig::parse("valkeys://127.0.0.1:6379").unwrap().tls);
    assert!(ValkeyConfig::parse("rediss://127.0.0.1:6379").unwrap().tls);
    assert!(ValkeyConfig::parse("http://127.0.0.1:6379").is_err());
  }

  #[test]
  fn connect_no_tls_rejects_tls_schemes() {
    assert!(Valkey::connect_no_tls("valkeys://127.0.0.1:6379").is_err());
    assert!(Valkey::connect_no_tls("rediss://127.0.0.1:6379").is_err());
    assert!(Valkey::connect_no_tls("valkey://127.0.0.1:6379").is_ok());
    assert!(Valkey::connect_no_tls("redis://127.0.0.1:6379").is_ok());
  }

  #[tokio::test]
  async fn tell_reuses_one_connection_under_concurrent_writes() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let accepted = Arc::new(AtomicUsize::new(0));
    let seen = accepted.clone();
    let server = tokio::spawn(async move {
      loop {
        let Ok((stream, _)) = listener.accept().await else { break };
        seen.fetch_add(1, Relaxed);
        tokio::spawn(async move {
          let mut conn = Conn::new(stream);
          while read_cmd(&mut conn).await.is_some() {
            let _ = conn.io.get_mut().write_all(b"*2\r\n:7\r\n:1\r\n").await;
          }
        });
      }
    });

    let v = Arc::new(Valkey::connect_no_tls(&format!("valkey://{addr}")).unwrap());
    let mut joins = Vec::new();
    for i in 0..8 {
      let v = v.clone();
      joins.push(tokio::spawn(async move { v.tell(&[format!("t{i}")]).await }));
    }
    for j in joins {
      j.await.unwrap().unwrap();
    }
    assert_eq!(accepted.load(Relaxed), 1);
    server.abort();
  }

  #[tokio::test]
  async fn wait_reconnects_closed_reader_and_skips_second_read_on_xread_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let evals = Arc::new(AtomicUsize::new(0));
    let eval_count = evals.clone();
    let server = tokio::spawn(async move {
      let (stream1, _) = listener.accept().await.unwrap();
      let mut c1 = Conn::new(stream1);
      let first = read_cmd(&mut c1).await.unwrap();
      assert_eq!(first[0], "EVAL");
      eval_count.fetch_add(1, Relaxed);
      c1.io.get_mut().write_all(b"*4\r\n:7\r\n:1\r\n:1\r\n*0\r\n").await.unwrap();
      drop(c1);

      let (stream2, _) = listener.accept().await.unwrap();
      let mut c2 = Conn::new(stream2);
      while let Some(cmd) = read_cmd(&mut c2).await {
        match cmd[0].as_str() {
          "EVAL" => {
            eval_count.fetch_add(1, Relaxed);
            c2.io.get_mut().write_all(b"*4\r\n:7\r\n:1\r\n:1\r\n*0\r\n").await.unwrap();
          }
          "XREAD" => {
            c2.io.get_mut().write_all(b"*-1\r\n").await.unwrap();
          }
          other => panic!("unexpected command {other}"),
        }
      }
    });

    let v = Valkey::connect_no_tls(&format!("valkey://{addr}")).unwrap();
    let b1 = v.next(0, 0, Duration::ZERO).await.unwrap();
    assert_eq!((b1.order, b1.upto, b1.from), (7, 1, 1));
    tokio::time::sleep(Duration::from_millis(20)).await;

    let b2 = v.next(7, 1, Duration::from_millis(50)).await.unwrap();
    assert_eq!((b2.order, b2.upto, b2.from), (7, 1, 1));
    assert_eq!(evals.load(Relaxed), 2);
    server.abort();
  }

  #[tokio::test]
  async fn connect_times_out_stalled_auth() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
      let (_stream, _) = listener.accept().await.unwrap();
      tokio::time::sleep(Duration::from_secs(5)).await;
    });

    let cfg = ValkeyConfig::parse(&format!("valkey://:secret@{addr}")).unwrap().connect_timeout(Duration::from_millis(50));
    let v = Valkey::from_config(cfg, NoTls);
    let err = timeout(Duration::from_secs(1), v.tell(&["a".into()])).await.unwrap().unwrap_err();
    assert!(err.contains("AUTH"), "unexpected error: {err}");
    server.abort();
  }
}
