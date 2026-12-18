//! Reordering helpers shared by every front end.

/// Move the item at `from` so that it ends up at index `to` (indices refer to
/// the list *after* removal, i.e. the final position). Out-of-range indices
/// are clamped; returns the final index of the moved item, or `None` if the
/// list is empty or `from` is out of range.
pub fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) -> Option<usize> {
    if from >= items.len() {
        return None;
    }
    let item = items.remove(from);
    let to = to.min(items.len());
    items.insert(to, item);
    Some(to)
}

/// Convert an "insert before slot `slot`" drop position (where `slot` ranges
/// over `0..=len` in the list *before* removal, as a user sees gaps between
/// thumbnails) into the final index for [`move_item`].
pub fn drop_slot_to_index(from: usize, slot: usize) -> usize {
    if slot > from { slot - 1 } else { slot }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_forward_and_back() {
        let mut v = vec!['a', 'b', 'c', 'd'];
        assert_eq!(move_item(&mut v, 0, 2), Some(2));
        assert_eq!(v, ['b', 'c', 'a', 'd']);
        assert_eq!(move_item(&mut v, 3, 0), Some(0));
        assert_eq!(v, ['d', 'b', 'c', 'a']);
    }

    #[test]
    fn clamps_and_rejects() {
        let mut v = vec![1, 2, 3];
        assert_eq!(move_item(&mut v, 0, 99), Some(2));
        assert_eq!(v, [2, 3, 1]);
        assert_eq!(move_item(&mut v, 3, 0), None);
        let mut empty: Vec<i32> = vec![];
        assert_eq!(move_item(&mut empty, 0, 0), None);
    }

    #[test]
    fn drop_slots() {
        // Dragging 'a' (index 0) into each gap of [a b c d].
        let cases = [
            (0, "abcd"),
            (1, "abcd"),
            (2, "bacd"),
            (3, "bcad"),
            (4, "bcda"),
        ];
        for (slot, expected) in cases {
            let mut v: Vec<char> = "abcd".chars().collect();
            move_item(&mut v, 0, drop_slot_to_index(0, slot));
            assert_eq!(v.iter().collect::<String>(), expected, "slot {slot}");
        }
        // Dragging 'd' (index 3) into each gap.
        let cases = [
            (0, "dabc"),
            (1, "adbc"),
            (2, "abdc"),
            (3, "abcd"),
            (4, "abcd"),
        ];
        for (slot, expected) in cases {
            let mut v: Vec<char> = "abcd".chars().collect();
            move_item(&mut v, 3, drop_slot_to_index(3, slot));
            assert_eq!(v.iter().collect::<String>(), expected, "slot {slot}");
        }
    }
}

/// How many images the site shows on one page.
pub const PAGE_SIZE: usize = 90;

/// Number of pages needed for `count` images (at least one, even if empty).
pub fn page_count(count: usize) -> usize {
    count.div_ceil(PAGE_SIZE).max(1)
}

/// Positions of the images on page `page` (counting from 0).
pub fn page_range(page: usize, count: usize) -> std::ops::Range<usize> {
    (page * PAGE_SIZE).min(count)..((page + 1) * PAGE_SIZE).min(count)
}

#[cfg(test)]
mod order_tests {
    use super::*;

    #[test]
    fn pages() {
        assert_eq!(page_count(0), 1);
        assert_eq!(page_count(90), 1);
        assert_eq!(page_count(91), 2);
        assert_eq!(page_count(180), 2);
        assert_eq!(page_range(0, 84), 0..84);
        assert_eq!(page_range(1, 84), 84..84);
        assert_eq!(page_range(1, 200), 90..180);
        assert_eq!(page_range(2, 200), 180..200);
    }
}
