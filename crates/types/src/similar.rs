//! Finds the name that was probably meant.

/// The candidate that is most like `name`, if one is close enough.
pub(crate) fn similar<'a>(
    name: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let simple = simplified(name);
    // Longer names may have more typos. In very short ones a single change
    // gives a completely different name, so there only the case may differ.
    let limit = match simple.len() {
        0..=2 => 0,
        3..=5 => 1,
        6..=8 => 2,
        _ => 3,
    };
    (candidates.into_iter())
        .filter(|candidate| *candidate != name)
        .filter_map(|candidate| {
            let distance = distance(&simple, &simplified(candidate), limit)?;
            Some((distance, candidate))
        })
        // On a tie the alphabet decides, so that the answer is always the same.
        .min()
        .map(|(_, candidate)| candidate)
}

/// `to_string`, `toString` and `ToString` are the same name in other clothes.
fn simplified(name: &str) -> Vec<char> {
    (name.chars().filter(|&c| c != '_'))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// How many letters have to be added, removed, replaced or swapped with their
/// neighbour to turn `a` into `b`. `None` if it is more than `limit`.
///
/// This is the edit distance of Damerau and Levenshtein. Cell `j` of row `i` is
/// the distance between the first `i` letters of `a` and the first `j` letters
/// of `b`. It follows from the cells to the left and above, so the last cell of
/// the last row is the answer. Only three rows are needed at a time.
fn distance(a: &[char], b: &[char], limit: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > limit {
        return None;
    }
    let mut before_last: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let replace = last[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = replace.min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before_last[j - 2] + 1);
            }
            row.push(best);
        }
        before_last = std::mem::replace(&mut last, row);
    }
    last.pop().filter(|&distance| distance <= limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances() {
        let between = |a: &str, b: &str| distance(&simplified(a), &simplified(b), 9);
        assert_eq!(between("length", "length"), Some(0));
        assert_eq!(between("lenght", "length"), Some(1), "two letters swapped");
        assert_eq!(between("lngth", "length"), Some(1));
        assert_eq!(between("kitten", "sitting"), Some(3));
        assert_eq!(between("", "abc"), Some(3));
        assert_eq!(distance(&['a'; 20], &['b'; 20], 3), None);
    }

    #[test]
    fn suggestions() {
        let names = ["count", "total", "to_string", "x", "id"];
        assert_eq!(similar("cuont", names), Some("count"));
        assert_eq!(similar("toString", names), Some("to_string"));
        assert_eq!(similar("y", names), None);
        assert_eq!(similar("ID", names), Some("id"));
        assert_eq!(similar("banana", names), None);
    }
}
