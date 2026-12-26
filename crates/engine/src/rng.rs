use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng as _, SeedableRng as _};

/// The game's only source of randomness. The sampling is written out here so
/// that a library upgrade cannot change what an old replay does.
#[derive(Clone, Debug)]
pub(crate) struct Rng(ChaCha8Rng);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut key = [0; 32];
        key[..8].copy_from_slice(&seed.to_le_bytes());
        Self(ChaCha8Rng::from_seed(key))
    }

    /// A uniform index below `len`, which must not be 0.
    pub fn index(&mut self, len: usize) -> usize {
        let len = len as u64;
        // Reject the uneven tail so every index is equally likely.
        let limit = u64::MAX - u64::MAX % len;
        loop {
            let value = self.0.next_u64();
            if value < limit {
                return (value % len) as usize;
            }
        }
    }

    /// Anything from 0 up to but not including 1.
    pub fn fraction(&mut self) -> f32 {
        const STEPS: usize = 1 << 24;
        self.index(STEPS) as f32 / STEPS as f32
    }

    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            items.swap(last, self.index(last + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn a_seed_always_gives_the_same_shuffle() {
        let shuffled = |seed| {
            let mut items: Vec<u8> = (0..10).collect();
            Rng::new(seed).shuffle(&mut items);
            items
        };
        // Pinned: a change here breaks every saved replay.
        assert_eq!(shuffled(1), [5, 6, 9, 0, 8, 4, 3, 2, 1, 7]);
        assert_ne!(shuffled(1), shuffled(2));
    }
}
