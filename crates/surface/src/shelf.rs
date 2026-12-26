use std::{
  collections::HashMap,
  hash::{BuildHasher, Hash, Hasher, RandomState},
  sync::RwLock,
};

#[derive(Clone, Default)]
pub(crate) struct Identity;

pub(crate) struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
  fn write(&mut self, bytes: &[u8]) {
    let mut out = self.0;
    for &b in bytes {
      out = out.rotate_left(8) ^ b as u64;
    }
    self.0 = out;
  }
  fn write_u64(&mut self, i: u64) {
    self.0 = i;
  }
  fn write_u128(&mut self, i: u128) {
    self.0 = (i as u64) ^ ((i >> 64) as u64);
  }
  fn finish(&self) -> u64 {
    self.0
  }
}

impl BuildHasher for Identity {
  type Hasher = IdentityHasher;
  fn build_hasher(&self) -> IdentityHasher {
    IdentityHasher(0)
  }
}

pub(crate) struct Shelf<K, V, S = RandomState> {
  new: HashMap<K, (V, usize), S>,
  old: HashMap<K, (V, usize), S>,
  weight: usize,
  most: usize,
}
impl<K: Eq + Hash, V: Clone, S: BuildHasher + Default> Shelf<K, V, S> {
  pub(crate) fn new(most: usize) -> Shelf<K, V, S> {
    Shelf { new: HashMap::with_hasher(S::default()), old: HashMap::with_hasher(S::default()), weight: 0, most }
  }
  pub(crate) fn find(&self, key: &K) -> Option<V> {
    self.new.get(key).or_else(|| self.old.get(key)).map(|x| x.0.clone())
  }
  pub(crate) fn is_fresh(&self, key: &K) -> bool {
    self.new.contains_key(key)
  }
  pub(crate) fn keep(&mut self, key: K, value: V, weight: usize) {
    if self.most == 0 || weight > self.most {
      return;
    }
    let weight = weight.max(1);
    self.old.remove(&key);
    let was = self.new.insert(key, (value, weight)).map_or(0, |x| x.1);
    self.weight = self.weight.saturating_sub(was).saturating_add(weight);
    if self.weight > self.most / 2 {
      self.old = std::mem::take(&mut self.new);
      self.weight = 0
    }
  }
}

pub(crate) trait ShardKey: Copy + Eq + Hash {
  fn shard(self) -> usize;
}
impl ShardKey for u64 {
  fn shard(self) -> usize {
    ((self >> 48) as usize) & 15
  }
}
impl ShardKey for u128 {
  fn shard(self) -> usize {
    ((self >> 48) as usize) & 15
  }
}

pub(crate) struct Sharded<K, V> {
  shards: [RwLock<Shelf<K, V, Identity>>; 16],
  mask: usize,
}
impl<K: ShardKey, V: Clone> Sharded<K, V> {
  pub(crate) fn new(most: usize) -> Sharded<K, V> {
    if most >= 128 {
      Sharded { shards: std::array::from_fn(|_| RwLock::new(Shelf::new(most / 16))), mask: 15 }
    } else {
      Sharded { shards: std::array::from_fn(|i| RwLock::new(Shelf::new(if i == 0 { most } else { 0 }))), mask: 0 }
    }
  }
  pub(crate) fn shard(&self, key: K) -> &RwLock<Shelf<K, V, Identity>> {
    &self.shards[key.shard() & self.mask]
  }
  pub(crate) fn find(&self, key: K) -> Option<V> {
    self.shard(key).read().unwrap().find(&key)
  }
  pub(crate) fn keep(&self, key: K, value: V, weight: usize) {
    self.shard(key).write().unwrap().keep(key, value, weight)
  }
  pub(crate) fn keep_if_stale(&self, key: K, value: V, weight: usize) {
    let shard = self.shard(key);
    if shard.read().unwrap().is_fresh(&key) {
      return;
    }
    shard.write().unwrap().keep(key, value, weight)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_shelf_forgets_rather_than_grows() {
    let mut s: Shelf<i32, i32> = Shelf::new(40);
    for n in 0..1000 {
      s.keep(n, n, 1)
    }
    assert!((16..=42).contains(&(s.new.len() + s.old.len())));
    assert_eq!((s.find(&999), s.find(&0)), (Some(999), None));
  }
  #[test]
  fn what_is_kept_again_weighs_once() {
    let mut s: Shelf<&str, i32> = Shelf::new(40);
    s.keep("rare", 1, 1);
    for n in 0..1000 {
      s.keep("often", n, 1)
    }
    assert_eq!((s.find(&"rare"), s.find(&"often")), (Some(1), Some(999)));
  }
}
