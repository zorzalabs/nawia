# The Nawia standard library

Every program has these functions and methods. The rules are in [the specification](SPEC.md), section 8.

This page is written by a test from the table that the compiler uses, so it is always right. Don't change it by hand.

In the types, `T` and `E` are the types inside the value before the dot: the items of an `Array<T>`, the value of an `Option<T>`, the value and the error of a `Result<T, E>`. `K` and `V` are the keys and the values of a `Map<K, V>`. `U` and `F` can be any type. A star marks the methods that change the array or the map in place, so they need a `var`.

## Functions and constants

| Name | Type | What it does |
|---|---|---|
| `print` | `fn(T)` | Writes a value and a newline. It works for every type that holds no function. |
| `panic` | `fn(String) -> Never` | Stops the program with this message. |
| `min` | `fn(T, T) -> T` | The smaller one of two Ints or two Floats. If one is NaN, so is the result. |
| `max` | `fn(T, T) -> T` | The bigger one of two Ints or two Floats. If one is NaN, so is the result. |
| `pi` | `Float` | The number π, 3.141592653589793. |

## Every type

| Method | Type | What it does |
|---|---|---|
| `to_string` | `fn() -> String` | The value as text, the way `print` shows it. |

## Int

| Method | Type | What it does |
|---|---|---|
| `abs` | `fn() -> Int` | The number without its sign. Panics for the smallest Int, which has no positive twin. |
| `pow` | `fn(Int) -> Int` | The number raised to this power: `2.pow(10)` is 1024. Panics if the result doesn't fit or the exponent is negative. |
| `to_float` | `fn() -> Float` | The same number as a Float. |

## Float

| Method | Type | What it does |
|---|---|---|
| `abs` | `fn() -> Float` | The number without its sign. |
| `floor` | `fn() -> Float` | The nearest whole number that is not bigger. |
| `ceil` | `fn() -> Float` | The nearest whole number that is not smaller. |
| `round` | `fn() -> Float` | The nearest whole number. A half goes away from zero. |
| `trunc` | `fn() -> Float` | The number without its fraction. |
| `sqrt` | `fn() -> Float` | The square root. NaN for a negative number. |
| `pow` | `fn(Float) -> Float` | The number raised to this power. |
| `exp` | `fn() -> Float` | The number e raised to this power. |
| `ln` | `fn() -> Float` | The natural logarithm. NaN for a negative number. |
| `sin` | `fn() -> Float` | The sine of an angle in radians. |
| `cos` | `fn() -> Float` | The cosine of an angle in radians. |
| `tan` | `fn() -> Float` | The tangent of an angle in radians. |
| `atan2` | `fn(Float) -> Float` | `y.atan2(x)` is the angle of the point `(x, y)`, in radians from -pi to pi. |
| `is_nan` | `fn() -> Bool` | Whether the number is NaN, the result of maths that has no answer. |
| `to_int` | `fn() -> Int` | The number without its fraction, as an Int. Panics on NaN and on numbers that don't fit. |
| `to_fixed` | `fn(Int) -> String` | The number as text with exactly this many digits behind the point, from 0 to 100. |

## String

| Method | Type | What it does |
|---|---|---|
| `length` | `fn() -> Int` | How many characters the text has. |
| `is_empty` | `fn() -> Bool` | Whether the text has no characters. |
| `chars` | `fn() -> Array<String>` | The characters, each one as a String. |
| `slice` | `fn(Int, Int) -> String` | The characters from the first position up to the second one, which is not included. |
| `contains` | `fn(String) -> Bool` | Whether the other text is somewhere in this one. |
| `starts_with` | `fn(String) -> Bool` | Whether this text starts with the other one. |
| `ends_with` | `fn(String) -> Bool` | Whether this text ends with the other one. |
| `index_of` | `fn(String) -> Option<Int>` | The position of the first place where the other text starts, counted in characters. |
| `split` | `fn(String) -> Array<String>` | The pieces between each separator. An empty separator gives the characters. |
| `trim` | `fn() -> String` | The text without the white space at its start and its end. |
| `replace` | `fn(String, String) -> String` | The text with every first text replaced by the second one. |
| `repeat` | `fn(Int) -> String` | The text this many times in a row. |
| `to_upper` | `fn() -> String` | The text in upper case. |
| `to_lower` | `fn() -> String` | The text in lower case. |
| `lines` | `fn() -> Array<String>` | The lines of the text, without the newlines. |
| `parse_int` | `fn() -> Option<Int>` | The Int that the text spells, or `None` if it isn't one. |
| `parse_float` | `fn() -> Option<Float>` | The Float that the text spells, or `None` if it isn't one. |
| `code_point` | `fn() -> Int` | The Unicode number of the first character. Panics on an empty text. |

## Array<T>

| Method | Type | What it does |
|---|---|---|
| `length` | `fn() -> Int` | How many items the array has. |
| `is_empty` | `fn() -> Bool` | Whether the array has no items. |
| `get` | `fn(Int) -> Option<T>` | The item at this position, or `None` if there is none. |
| `first` | `fn() -> Option<T>` | The first item, or `None` if the array is empty. |
| `last` | `fn() -> Option<T>` | The last item, or `None` if the array is empty. |
| `push`* | `fn(T)` | Adds an item at the end. |
| `pop`* | `fn() -> Option<T>` | Takes the last item off and returns it, or `None` if the array is empty. |
| `insert`* | `fn(Int, T)` | Puts an item at this position. The items behind it move one step back. |
| `remove`* | `fn(Int)` | Takes out the item at this position. Panics if there is none. |
| `clear`* | `fn()` | Takes out all items. |
| `map` | `fn(fn(T) -> U) -> Array<U>` | A new array with the result of the function for each item. |
| `filter` | `fn(fn(T) -> Bool) -> Array<T>` | A new array with the items for which the function says `true`. |
| `each` | `fn(fn(T))` | Calls the function with each item. |
| `fold` | `fn(U, fn(U, T) -> U) -> U` | Starts with a value and lets the function combine it with each item in turn. |
| `any` | `fn(fn(T) -> Bool) -> Bool` | Whether the function says `true` for at least one item. |
| `all` | `fn(fn(T) -> Bool) -> Bool` | Whether the function says `true` for every item. |
| `find` | `fn(fn(T) -> Bool) -> Option<T>` | The first item for which the function says `true`, or `None`. |
| `index_of` | `fn(T) -> Option<Int>` | The position of the first item that is equal to this one, or `None`. |
| `contains` | `fn(T) -> Bool` | Whether an item is equal to this one. |
| `slice` | `fn(Int, Int) -> Array<T>` | The items from the first position up to the second one, which is not included. |
| `concat` | `fn(Array<T>) -> Array<T>` | A new array with the items of both. |
| `reversed` | `fn() -> Array<T>` | A new array with the items in the opposite order. |
| `sorted` | `fn() -> Array<T>` | A new array with the items from small to big. Equal items stay in their order. |
| `sorted_by` | `fn(fn(T, T) -> Bool) -> Array<T>` | A new array in the order of the function, which says whether its first item has to come before its second one. |
| `join` | `fn(String) -> String` | All the texts in a row, with this text between them. |

## Map<K, V>

| Method | Type | What it does |
|---|---|---|
| `length` | `fn() -> Int` | How many keys the map has. |
| `is_empty` | `fn() -> Bool` | Whether the map has no keys. |
| `get` | `fn(K) -> Option<V>` | The value of this key, or `None` if the map doesn't have the key. |
| `contains_key` | `fn(K) -> Bool` | Whether the map has this key. |
| `remove`* | `fn(K)` | Takes the key and its value out. Does nothing if the map doesn't have the key. |
| `clear`* | `fn()` | Takes all keys out. |
| `keys` | `fn() -> Array<K>` | The keys, in the order in which they were added. |
| `values` | `fn() -> Array<V>` | The values, in the order in which their keys were added. |
| `entries` | `fn() -> Array<MapEntry<K, V>>` | Each key with its value, in the order in which they were added. `for (key, value) in map.entries()` walks through them. |
| `each` | `fn(fn(K, V))` | Calls the function with each key and its value, in the order in which they were added. |

## Option<T>

| Method | Type | What it does |
|---|---|---|
| `is_some` | `fn() -> Bool` | Whether there is a value. |
| `is_none` | `fn() -> Bool` | Whether there is no value. |
| `unwrap_or` | `fn(T) -> T` | The value, or this one if there is none. |
| `map` | `fn(fn(T) -> U) -> Option<U>` | The result of the function for the value, if there is one. |
| `and_then` | `fn(fn(T) -> Option<U>) -> Option<U>` | Like `map` for a function that returns an Option itself. |
| `ok_or` | `fn(F) -> Result<T, F>` | `Ok` with the value, or `Err` with this error if there is none. |
| `expect` | `fn(String) -> T` | The value. Panics with this message if there is none. |

## Result<T, E>

| Method | Type | What it does |
|---|---|---|
| `is_ok` | `fn() -> Bool` | Whether it is `Ok`. |
| `is_err` | `fn() -> Bool` | Whether it is `Err`. |
| `unwrap_or` | `fn(T) -> T` | The value, or this one if it is an `Err`. |
| `map` | `fn(fn(T) -> U) -> Result<U, E>` | The result of the function for the value of an `Ok`. An `Err` stays as it is. |
| `map_err` | `fn(fn(E) -> F) -> Result<T, F>` | The result of the function for the error of an `Err`. An `Ok` stays as it is. |
| `and_then` | `fn(fn(T) -> Result<U, E>) -> Result<U, E>` | Like `map` for a function that returns a Result itself. |
| `ok` | `fn() -> Option<T>` | The value as an Option, without the error. |
| `expect` | `fn(String) -> T` | The value. Panics with this message and the error if it is an `Err`. |
