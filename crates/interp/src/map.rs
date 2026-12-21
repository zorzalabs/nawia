//! The contents of a map.
//!
//! A map remembers the order in which its keys were added, so the keys with
//! their values are in a row, in that order. A hash table on the side says
//! where each key is. It is only there for speed: a program never sees it.
//!
//! Taking a key out leaves a hole in the row, so that nothing has to move.
//! When there are more holes than keys, the row is made again without them.

use std::collections::HashMap;
use std::rc::Rc;

use crate::value::{Value, free};

/// A key of a map. Only these three types can be keys, so that it is always
/// clear when two keys are the same.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    /// An `Int`.
    Int(i64),
    /// A `Bool`.
    Bool(bool),
    /// A `String`.
    String(Rc<str>),
}

impl Key {
    pub(crate) fn of(value: &Value) -> Key {
        match value {
            Value::Int(value) => Key::Int(*value),
            Value::Bool(value) => Key::Bool(*value),
            Value::String(text) => Key::String(text.clone()),
            _ => unreachable!("the checker allows only these types as keys"),
        }
    }

    pub(crate) fn value(&self) -> Value {
        match self {
            Key::Int(value) => Value::Int(*value),
            Key::Bool(value) => Value::Bool(*value),
            Key::String(text) => Value::String(text.clone()),
        }
    }
}

/// The keys of a map with their values.
#[derive(Debug, Clone, Default)]
pub struct Table {
    /// In the order in which the keys were added. `None` is a key that was
    /// taken out.
    row: Vec<Option<(Key, Value)>>,
    /// Where each key is in the row.
    places: HashMap<Key, usize>,
}

/// Holes are cleaned up only in rows longer than this, so that a small map
/// that changes all the time isn't made again all the time.
const MIN_CLEANED: usize = 16;

impl Table {
    /// How many keys there are.
    pub fn len(&self) -> usize {
        self.places.len()
    }

    /// Whether there are no keys.
    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    /// The keys with their values, in the order in which the keys were added.
    pub fn entries(&self) -> impl DoubleEndedIterator<Item = (&Key, &Value)> {
        self.row.iter().flatten().map(|(key, value)| (key, value))
    }

    /// The value of a key.
    pub fn get(&self, key: &Key) -> Option<&Value> {
        let place = *self.places.get(key)?;
        self.row[place].as_ref().map(|(_, value)| value)
    }

    pub(crate) fn get_mut(&mut self, key: &Key) -> Option<&mut Value> {
        let place = *self.places.get(key)?;
        self.row[place].as_mut().map(|(_, value)| value)
    }

    /// Gives a key a value. A new key goes to the end, and a known one
    /// stays where it is.
    pub(crate) fn insert(&mut self, key: Key, value: Value) -> &mut Value {
        let place = match self.places.get(&key) {
            Some(&place) => place,
            None => {
                self.places.insert(key.clone(), self.row.len());
                self.row.push(None);
                self.row.len() - 1
            }
        };
        let (_, value) = self.row[place].insert((key, value));
        value
    }

    /// Takes a key and its value out.
    pub(crate) fn remove(&mut self, key: &Key) {
        let Some(place) = self.places.remove(key) else {
            return;
        };
        let old = self.row[place].take();
        let holes = self.row.len() - self.places.len();
        if holes > self.places.len() && self.row.len() > MIN_CLEANED {
            self.row.retain(Option::is_some);
            // A map that shrank gives its room back.
            self.row.shrink_to(2 * self.row.len());
            self.places.shrink_to(2 * self.row.len());
            for (place, entry) in self.row.iter().enumerate() {
                let (key, _) = entry.as_ref().expect("the holes are gone");
                *self.places.get_mut(key).expect("every key has a place") = place;
            }
        }
        drop(old);
    }

    /// Takes the values out, to free them without deep calls.
    pub(crate) fn take(&mut self) -> Vec<Value> {
        let row = std::mem::take(&mut self.row);
        row.into_iter().flatten().map(|(_, value)| value).collect()
    }
}

// See `Items` for why this is needed.
impl Drop for Table {
    fn drop(&mut self) {
        free(self.take());
    }
}

/// The contents of a map, to change them. If another value can see them
/// too, they are copied first, and the number of copied entries is added to
/// `copied`.
pub(crate) fn change<'t>(table: &'t mut Rc<Table>, copied: &mut u64) -> &'t mut Table {
    if Rc::strong_count(table) > 1 {
        *copied += table.len() as u64;
    }
    Rc::make_mut(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Key {
        Key::String(text.into())
    }

    fn keys(table: &Table) -> Vec<Key> {
        table.entries().map(|(key, _)| key.clone()).collect()
    }

    #[test]
    fn keys_stay_in_the_order_in_which_they_came() {
        let mut table = Table::default();
        for (number, name) in ["b", "a", "c"].into_iter().enumerate() {
            table.insert(key(name), Value::Int(number as i64));
        }
        table.insert(key("a"), Value::Int(10));
        assert_eq!(keys(&table), [key("b"), key("a"), key("c")]);
        assert!(table.get(&key("a")).unwrap().equals(&Value::Int(10)));
        table.remove(&key("b"));
        table.remove(&key("nothing"));
        table.insert(key("b"), Value::Int(11));
        assert_eq!(keys(&table), [key("a"), key("c"), key("b")]);
        assert!(table.get(&key("c")).unwrap().equals(&Value::Int(2)));
        assert!(table.get(&key("b")).unwrap().equals(&Value::Int(11)));
        assert_eq!(table.len(), 3);
    }

    #[test]
    fn holes_are_cleaned_up() {
        let mut table = Table::default();
        for number in 0..100 {
            table.insert(Key::Int(number), Value::Int(number));
        }
        for number in 0..90 {
            table.remove(&Key::Int(number));
        }
        assert!(table.row.len() < 40, "{}", table.row.len());
        table.insert(Key::Int(5), Value::Int(-5));
        let keys: Vec<Key> = keys(&table);
        let wanted: Vec<Key> = (90..100).chain([5]).map(Key::Int).collect();
        assert_eq!(keys, wanted);
        assert!(table.get(&Key::Int(95)).unwrap().equals(&Value::Int(95)));
        assert_eq!(table.len(), 11);
    }

    /// Keys that come and go all the time don't make the row grow.
    #[test]
    fn a_map_that_changes_all_the_time_stays_small() {
        let mut table = Table::default();
        for number in 0..100_000 {
            table.insert(Key::Int(number), Value::Int(number));
            if number >= 3 {
                table.remove(&Key::Int(number - 3));
            }
            assert!(table.row.len() <= 2 * MIN_CLEANED, "{}", table.row.len());
        }
        assert_eq!(keys(&table), [99_997, 99_998, 99_999].map(Key::Int));
        for number in 99_997..100_000 {
            table.remove(&Key::Int(number));
        }
        assert!(table.is_empty());
        assert!(
            table.row.capacity() <= 2 * MIN_CLEANED,
            "{}",
            table.row.capacity()
        );
    }

    #[test]
    fn a_shared_table_is_copied_once() {
        let mut copied = 0;
        let mut first = Rc::new(Table::default());
        change(&mut first, &mut copied).insert(Key::Int(1), Value::Unit);
        change(&mut first, &mut copied).insert(Key::Int(2), Value::Unit);
        assert_eq!(copied, 0);
        let mut second = first.clone();
        change(&mut second, &mut copied).insert(Key::Bool(true), Value::Unit);
        change(&mut second, &mut copied).remove(&Key::Int(1));
        assert_eq!(copied, 2);
        assert_eq!((first.len(), second.len()), (2, 2));
    }
}
