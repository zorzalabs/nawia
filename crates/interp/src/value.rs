//! The values of a running program.
//!
//! Every value acts as if it was copied when it is assigned or passed on. The
//! contents of arrays, structs and the like are in an [`Rc`], so that such a
//! copy costs almost nothing. They are really copied only when one side changes
//! while the other one can still see them: copy on write.

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::Rc;

use nawia_types::{BuiltIn, EnumId, FunctionId, LocalId, StructId, tree};

use crate::map::Table;

/// A value.
#[derive(Debug, Clone)]
pub enum Value {
    /// `()`
    Unit,
    /// An `Int`.
    Int(i64),
    /// A `Float`.
    Float(f64),
    /// A `Bool`.
    Bool(bool),
    /// A `String`.
    String(Rc<str>),
    /// An array.
    Array(Items),
    /// A map.
    Map(Rc<Table>),
    /// One key of a map with its value, in this order.
    Entry(Items),
    /// A struct with its fields, in the order of the declaration.
    Struct(StructId, Items),
    /// A variant: what it belongs to, its number there, and the values in it.
    Variant(Owner, u32, Items),
    /// A function or a closure.
    Function(Rc<Function>),
}

/// What a variant belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// `Some` is 0, `None` is 1.
    Option,
    /// `Ok` is 0, `Err` is 1.
    Result,
    /// An enum of the program, by its number.
    Enum(u32),
}

/// Something that can be called.
#[derive(Debug)]
pub enum Function {
    /// A function of the program.
    Named(FunctionId),
    /// A function that every program has.
    BuiltIn(BuiltIn),
    /// A variant, which is also a function that builds it.
    Variant(Owner, u32),
    /// A closure with the variables that it captured.
    Closure(Closure),
}

/// The place of a variable that a closure shares with the code around it.
pub(crate) type Shared = Rc<RefCell<Value>>;

/// A closure as a value.
#[derive(Debug)]
pub struct Closure {
    pub(crate) code: Rc<tree::Closure>,
    /// How many variables the function around it has. The closure counts its
    /// own variables in the same row.
    pub(crate) frame_size: usize,
    pub(crate) captures: Vec<(LocalId, Shared)>,
}

impl Value {
    /// Text.
    pub fn string(text: impl Into<Rc<str>>) -> Self {
        Value::String(text.into())
    }

    /// An array.
    pub fn array(items: Vec<Value>) -> Self {
        Value::Array(Items::new(items))
    }

    /// An `Option`.
    pub fn option(value: Option<Value>) -> Self {
        match value {
            Some(value) => Value::Variant(Owner::Option, 0, Items::new(vec![value])),
            None => Value::Variant(Owner::Option, 1, Items::new(Vec::new())),
        }
    }

    /// A `Result`.
    pub fn result(value: Result<Value, Value>) -> Self {
        let (index, value) = match value {
            Ok(value) => (0, value),
            Err(error) => (1, error),
        };
        Value::Variant(Owner::Result, index, Items::new(vec![value]))
    }

    pub(crate) fn variant(owner: Owner, index: usize, values: Vec<Value>) -> Self {
        Value::Variant(owner, variant_index(index), Items::new(values))
    }

    pub(crate) fn function(function: Function) -> Self {
        Value::Function(Rc::new(function))
    }

    /// What `==` says. It uses a list of pairs instead of recursion, because
    /// values can be nested deeper than the call stack allows.
    pub(crate) fn equals(&self, other: &Value) -> bool {
        let mut todo = vec![(self, other)];
        while let Some(pair) = todo.pop() {
            let (left, right) = match pair {
                (Value::Unit, Value::Unit) => continue,
                (Value::Int(a), Value::Int(b)) if a == b => continue,
                (Value::Float(a), Value::Float(b)) if a == b => continue,
                (Value::Bool(a), Value::Bool(b)) if a == b => continue,
                (Value::String(a), Value::String(b)) if a == b => continue,
                (Value::Array(a), Value::Array(b)) => (a, b),
                (Value::Struct(_, a), Value::Struct(_, b)) => (a, b),
                (Value::Entry(a), Value::Entry(b)) => (a, b),
                // The order of the keys doesn't count.
                (Value::Map(a), Value::Map(b)) => {
                    if a.len() != b.len() {
                        return false;
                    }
                    for (key, value) in a.entries() {
                        match b.get(key) {
                            Some(other) => todo.push((value, other)),
                            None => return false,
                        }
                    }
                    continue;
                }
                (Value::Variant(_, i, a), Value::Variant(_, j, b)) if i == j => (a, b),
                _ => return false,
            };
            if left.len() != right.len() {
                return false;
            }
            todo.extend(left.iter().zip(right.iter()));
        }
        true
    }
}

fn variant_index(index: usize) -> u32 {
    u32::try_from(index).expect("no enum has so many variants")
}

impl Function {
    /// A variant as a function that builds it.
    pub(crate) fn of_variant(owner: Owner, index: usize) -> Self {
        Function::Variant(owner, variant_index(index))
    }
}

impl Owner {
    pub(crate) fn of_enum(id: EnumId) -> Self {
        Owner::Enum(u32::try_from(id.0).expect("no program has so many enums"))
    }
}

/// The contents of an array, a struct or a variant, with copy on write.
/// Without contents there is nothing in memory.
#[derive(Debug, Clone)]
pub struct Items(Option<Rc<Vec<Value>>>);

impl Items {
    pub(crate) fn new(items: Vec<Value>) -> Self {
        Items((!items.is_empty()).then(|| Rc::new(items)))
    }

    /// The contents, to change them. If another value can see them too, they
    /// are copied first, and the number of copied items is added to `copied`.
    pub(crate) fn change(&mut self, copied: &mut u64) -> &mut Vec<Value> {
        let items = self.0.get_or_insert_default();
        if Rc::strong_count(items) > 1 {
            *copied += items.len() as u64;
        }
        Rc::make_mut(items)
    }

    /// Takes the contents out, if nothing else can see them.
    fn take(&mut self) -> Vec<Value> {
        match self.0.as_mut().and_then(Rc::get_mut) {
            Some(items) => std::mem::take(items),
            None => Vec::new(),
        }
    }
}

impl Deref for Items {
    type Target = [Value];

    fn deref(&self) -> &[Value] {
        match &self.0 {
            Some(items) => items,
            None => &[],
        }
    }
}

// A list such as `Node(1, Node(2, ...))` can be a million steps deep. By
// itself, Rust would free it with one nested call for each step, which is too
// much for the call stack. So everything inside is moved to a list first.

impl Drop for Items {
    fn drop(&mut self) {
        free(self.take());
    }
}

impl Drop for Closure {
    fn drop(&mut self) {
        free(self.take());
    }
}

impl Closure {
    /// Takes out the values of the variables that nothing else can see.
    fn take(&mut self) -> Vec<Value> {
        let captures = std::mem::take(&mut self.captures);
        let values = captures.into_iter().filter_map(|(_, place)| {
            let place = Rc::into_inner(place)?;
            Some(place.into_inner())
        });
        values.collect()
    }
}

/// Frees values, however deep they are.
pub(crate) fn free(mut todo: Vec<Value>) {
    while let Some(mut value) = todo.pop() {
        match &mut value {
            Value::Array(items)
            | Value::Struct(_, items)
            | Value::Entry(items)
            | Value::Variant(_, _, items) => {
                todo.append(&mut items.take());
            }
            Value::Map(table) => {
                if let Some(table) = Rc::get_mut(table) {
                    todo.append(&mut table.take());
                }
            }
            Value::Function(function) => {
                if let Some(Function::Closure(closure)) = Rc::get_mut(function) {
                    todo.append(&mut closure.take());
                }
            }
            _ => {}
        }
        // Now `value` holds nothing that goes deeper.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ints(count: i64) -> Value {
        Value::array((0..count).map(Value::Int).collect())
    }

    fn change<'v>(value: &'v mut Value, copied: &mut u64) -> &'v mut Vec<Value> {
        match value {
            Value::Array(items) => items.change(copied),
            _ => panic!("not an array"),
        }
    }

    #[test]
    fn contents_are_copied_only_when_they_change_and_are_shared() {
        let mut copied = 0;
        let mut first = ints(10);
        change(&mut first, &mut copied).push(Value::Int(10));
        assert_eq!(copied, 0, "nobody else sees it");
        let mut second = first.clone();
        assert_eq!(copied, 0, "only a reference was copied");
        change(&mut second, &mut copied).push(Value::Int(11));
        change(&mut second, &mut copied).push(Value::Int(12));
        assert_eq!(copied, 11, "copied once");
        assert!(!first.equals(&second));
        change(&mut first, &mut copied).pop();
        assert_eq!(copied, 11, "the other side has its own now");
        assert!(first.equals(&ints(10)));
    }

    #[test]
    fn equality_follows_the_contents() {
        assert!(Value::option(Some(ints(3))).equals(&Value::option(Some(ints(3)))));
        assert!(!Value::option(Some(ints(3))).equals(&Value::option(None)));
        assert!(!Value::result(Ok(Value::Unit)).equals(&Value::result(Err(Value::Unit))));
        assert!(!ints(2).equals(&ints(3)));
        assert!(!Value::Float(f64::NAN).equals(&Value::Float(f64::NAN)));
        assert!(Value::Float(0.0).equals(&Value::Float(-0.0)));
    }

    /// Test threads have 2 MB of stack.
    #[test]
    fn very_deep_values() {
        let deep = || (0..1_000_000).fold(ints(0), |inner, _| Value::array(vec![inner]));
        let (a, b) = (deep(), deep());
        assert!(a.equals(&b));
        drop(a);
        drop(b);
    }

    #[test]
    fn a_value_is_small() {
        assert!(size_of::<Value>() <= 24);
    }
}
