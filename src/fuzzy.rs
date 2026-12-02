//! Typo-tolerant search over short names.

/// How many query characters buy one tolerated edit.
const CHARS_PER_EDIT: usize = 4;

/// The indices of the `names` that `query` matches, closest match first, with
/// ties in their order in `names`.
///
/// A name matches when, ignoring case, `query` is at most one edit per
/// [`CHARS_PER_EDIT`] of its characters away from some run of consecutive
/// characters in the name. An empty query matches every name.
#[cfg_attr(not(test), expect(unused))]
pub fn matches(query: &str, names: &[&str]) -> Vec<usize> {
    let max_edits = query.chars().count() / CHARS_PER_EDIT;
    let mut found: Vec<_> = names
        .iter()
        .enumerate()
        .filter_map(|(index, name)| {
            let edits = substring_edit_distance(query, name);
            (edits <= max_edits).then_some((edits, index))
        })
        .collect();
    found.sort_by_key(|&(edits, _)| edits);
    found.into_iter().map(|(_, index)| index).collect()
}

/// The fewest single-character edits (substitute, insert, delete, or swap two
/// adjacent characters) that turn `query` into some run of consecutive
/// characters in `text`, ignoring case.
fn substring_edit_distance(query: &str, text: &str) -> usize {
    let query: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let text: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();

    // Row `r` holds, for each prefix of `text`, the fewest edits that turn the
    // first `r` query characters into a run ending where that prefix ends.
    // Row 0 is all zeros, since a run may start anywhere.
    let mut two_rows_up = vec![0; text.len() + 1];
    let mut row_above = vec![0; text.len() + 1];
    let mut distance = 0;
    let mut prev_q = None;
    for (r, &q) in query.iter().enumerate() {
        let mut left = r + 1;
        let mut row = Vec::with_capacity(text.len() + 1);
        row.push(left);
        let mut row_min = left;
        let mut prev_t = None;
        let above = row_above.iter().zip(row_above.iter().skip(1));
        let two_up_diagonal = std::iter::once(None).chain(two_rows_up.iter().map(Some));
        for ((&t, (&diagonal, &up)), two_up_diagonal) in text.iter().zip(above).zip(two_up_diagonal)
        {
            let mut edits = (diagonal + usize::from(q != t)).min(up + 1).min(left + 1);
            if let (Some(pq), Some(pt), Some(&before_swap)) = (prev_q, prev_t, two_up_diagonal)
                && pq == t
                && q == pt
            {
                edits = edits.min(before_swap + 1);
            }
            row.push(edits);
            row_min = row_min.min(edits);
            left = edits;
            prev_t = Some(t);
        }
        // A run may end anywhere, so the distance is the best of the last row.
        distance = row_min;
        prev_q = Some(q);
        two_rows_up = std::mem::replace(&mut row_above, row);
    }
    distance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substring_edit_distance_counts_each_kind_of_edit() {
        for (query, text, edits) in [
            ("", "Light", 0),
            ("light", "Searchlight", 0),
            ("lighr", "Light", 1),
            ("lihgt", "Light", 1),
            ("lght", "Light", 1),
            ("liight", "Light", 1),
            ("lights", "Light", 1),
            ("lihgr", "Light", 2),
            ("xyz", "Light", 3),
        ] {
            assert_eq!(
                substring_edit_distance(query, text),
                edits,
                "{query:?} in {text:?}"
            );
        }
    }

    #[test]
    fn matches_rank_closest_first_within_the_edit_budget() {
        let names = ["Flight", "Night", "Light"];
        for (query, expected) in [
            ("", vec![0, 1, 2]),
            ("light", vec![0, 2, 1]),
            ("lihgt", vec![0, 2]),
            ("lit", vec![]),
        ] {
            assert_eq!(matches(query, &names), expected, "{query:?}");
        }
    }
}
