use std::{collections::HashMap, hash::Hash};

pub(crate) struct Shelf<K, V> {
    new: HashMap<K, (V, usize)>,
    old: HashMap<K, (V, usize)>,
    weight: usize,
    most: usize,
}
impl<K: Eq + Hash, V: Clone> Shelf<K, V> {
    pub(crate) fn new(most: usize) -> Shelf<K, V> {
        Shelf { new: HashMap::new(), old: HashMap::new(), weight: 0, most }
    }
    pub(crate) fn find(&self, key: &K) -> Option<V> {
        self.new.get(key).or_else(|| self.old.get(key)).map(|x| x.0.clone())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shelf_forgets_rather_than_grows() {
        let mut s = Shelf::new(40);
        for n in 0..1000 {
            s.keep(n, n, 1)
        }
        assert!((16..=42).contains(&(s.new.len() + s.old.len())));
        assert_eq!((s.find(&999), s.find(&0)), (Some(999), None));
    }
    #[test]
    fn what_is_kept_again_weighs_once() {
        let mut s = Shelf::new(40);
        s.keep("rare", 1, 1);
        for n in 0..1000 {
            s.keep("often", n, 1)
        }
        assert_eq!((s.find(&"rare"), s.find(&"often")), (Some(1), Some(999)));
    }
}
