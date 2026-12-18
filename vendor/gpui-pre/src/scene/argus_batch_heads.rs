//! Select the two leading primitive heads without sorting every head.
use super::{DrawOrder, PrimitiveKind};

type Head = (Option<DrawOrder>, PrimitiveKind);

#[inline]
pub(super) fn two_batch_heads(heads: [Head; 9]) -> (Head, Head) {
    let key = |head: Head| (head.0.unwrap_or(u32::MAX), head.1);

    let mut first = heads[0];
    let mut second = heads[1];

    if key(second) < key(first) {
        std::mem::swap(&mut first, &mut second);
    }

    for candidate in heads.into_iter().skip(2) {
        if key(candidate) < key(first) {
            second = first;
            first = candidate;
        } else if key(candidate) < key(second) {
            second = candidate;
        }
    }

    (first, second)
}
