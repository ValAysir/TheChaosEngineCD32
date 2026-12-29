//! One thing for each character: two of them or three.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, DerefMut};

pub const MOST: usize = 3;

/// At least one thing and at most `MOST`; otherwise like a slice.
#[derive(Clone, Copy)]
pub struct Few<T> {
    /// Those beyond `count` mean nothing.
    all: [T; MOST],
    count: usize,
}

impl<T: Copy> Few<T> {
    /// `None` if there are too few or too many.
    pub fn of(things: &[T]) -> Option<Few<T>> {
        let first = *things.first()?;
        let all = std::array::from_fn(|i| things.get(i).copied().unwrap_or(first));
        (things.len() <= MOST).then_some(Few { all, count: things.len() })
    }

    /// One for each number below `count`, which is brought within bounds.
    pub fn from_fn(count: usize, f: impl Fn(usize) -> T) -> Few<T> {
        let count = count.clamp(1, MOST);
        Few { all: std::array::from_fn(|i| f(if i < count { i } else { 0 })), count }
    }

    pub fn map<U: Copy>(&self, f: impl Fn(T) -> U) -> Few<U> {
        Few::from_fn(self.count, |i| f(self.all[i]))
    }
}

impl<T> Deref for Few<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.all[..self.count]
    }
}

impl<T> DerefMut for Few<T> {
    fn deref_mut(&mut self) -> &mut [T] {
        &mut self.all[..self.count]
    }
}

impl<T: Copy> From<[T; 2]> for Few<T> {
    fn from([a, b]: [T; 2]) -> Few<T> {
        Few { all: [a, b, a], count: 2 }
    }
}

impl<T: Copy> From<[T; 3]> for Few<T> {
    fn from(all: [T; 3]) -> Few<T> {
        Few { all, count: 3 }
    }
}

impl<T: PartialEq> PartialEq for Few<T> {
    fn eq(&self, other: &Few<T>) -> bool {
        **self == **other
    }
}

impl<T: Eq> Eq for Few<T> {}

impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for Few<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        **self == other[..]
    }
}

impl<T: Hash> Hash for Few<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self[..].hash(state);
    }
}

impl<T: fmt::Debug> fmt::Debug for Few<T> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self[..].fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_there_counts() {
        let two = Few::from([4, 5]);
        assert_eq!((two.len(), two[1], two.get(2)), (2, 5, None));
        assert_eq!(two, Few::of(&[4, 5]).unwrap());
        assert_ne!(two, Few::from([4, 5, 4]));
        assert_eq!(two.map(|n| n * 2), [8, 10]);
        assert_eq!((Few::<u8>::of(&[]), Few::of(&[0; 4])), (None, None));
    }
}
