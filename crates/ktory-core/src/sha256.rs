use std::fmt::Write;

// SHA-256 initial state and round constants from FIPS 180-4.
const INITIAL: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];
const ROUNDS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub(crate) fn hex_digest(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(bytes);
    hash.finish()
}

pub(crate) fn hex_digest_normalized_newlines(source: &str) -> String {
    if source.contains('\r') {
        let mut hash = Sha256::new();
        let mut remaining = source;
        while let Some((line, tail)) = remaining.split_once('\r') {
            hash.update(line.as_bytes());
            hash.update(b"\n");
            remaining = tail.strip_prefix('\n').unwrap_or(tail);
        }
        hash.update(remaining.as_bytes());
        hash.finish()
    } else {
        hex_digest(source.as_bytes())
    }
}

pub(crate) struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    bytes: u64,
}

impl Sha256 {
    pub(crate) fn new() -> Self {
        Self {
            state: INITIAL,
            buffer: [0; 64],
            buffered: 0,
            bytes: 0,
        }
    }

    pub(crate) fn update(&mut self, mut bytes: &[u8]) {
        self.bytes = self.bytes.wrapping_add(bytes.len() as u64);
        if self.buffered != 0 {
            let incoming = bytes.len().min(self.buffer.len() - self.buffered);
            let end = self.buffered + incoming;
            self.buffer[self.buffered..end].copy_from_slice(&bytes[..incoming]);
            self.buffered = end;
            if end < self.buffer.len() {
                return;
            }
            compress(&mut self.state, &self.buffer);
            bytes = &bytes[incoming..];
        }

        let (blocks, tail) = bytes.as_chunks::<64>();
        for block in blocks {
            compress(&mut self.state, block);
        }
        self.buffer[..tail.len()].copy_from_slice(tail);
        self.buffered = tail.len();
    }

    pub(crate) fn finish(mut self) -> String {
        // Reserve room for the marker bit and the original bit length.
        let mut padding = [0; 128];
        let end = if self.buffered < 56 { 64 } else { 128 };
        padding[..self.buffered].copy_from_slice(&self.buffer[..self.buffered]);
        padding[self.buffered] = 0x80;
        padding[end - 8..end].copy_from_slice(&self.bytes.wrapping_mul(8).to_be_bytes());
        for block in padding[..end].as_chunks::<64>().0 {
            compress(&mut self.state, block);
        }

        let mut hex = String::with_capacity(64);
        for word in self.state {
            write!(&mut hex, "{word:08x}").expect("writing to String cannot fail");
        }
        hex
    }
}

fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut schedule = [0u32; 64];
    for (word, bytes) in schedule.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for i in 16..64 {
        let x = schedule[i - 15];
        let y = schedule[i - 2];
        let sigma0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
        let sigma1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
        schedule[i] = schedule[i - 16]
            .wrapping_add(sigma0)
            .wrapping_add(schedule[i - 7])
            .wrapping_add(sigma1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (words, constants) in schedule
        .as_chunks::<8>()
        .0
        .iter()
        .zip(ROUNDS.as_chunks::<8>().0)
    {
        let combined = |i: usize| words[i].wrapping_add(constants[i]);
        // Rotating the arguments puts the working words back in order every eight rounds.
        round([a, b, c], [e, f, g], &mut d, &mut h, combined(0));
        round([h, a, b], [d, e, f], &mut c, &mut g, combined(1));
        round([g, h, a], [c, d, e], &mut b, &mut f, combined(2));
        round([f, g, h], [b, c, d], &mut a, &mut e, combined(3));
        round([e, f, g], [a, b, c], &mut h, &mut d, combined(4));
        round([d, e, f], [h, a, b], &mut g, &mut c, combined(5));
        round([c, d, e], [g, h, a], &mut f, &mut b, combined(6));
        round([b, c, d], [f, g, h], &mut e, &mut a, combined(7));
    }
    for (current, working) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *current = current.wrapping_add(working);
    }
}

#[inline(always)]
fn round([a, b, c]: [u32; 3], [e, f, g]: [u32; 3], d: &mut u32, h: &mut u32, combined: u32) {
    let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
    let choice = (e & f) ^ (!e & g);
    let first = h
        .wrapping_add(sum1)
        .wrapping_add(choice)
        .wrapping_add(combined);
    let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
    let majority = (a & b) ^ (a & c) ^ (b & c);
    *d = d.wrapping_add(first);
    *h = first.wrapping_add(sum0).wrapping_add(majority);
}

#[cfg(test)]
mod tests {
    use super::{hex_digest, Sha256};

    #[test]
    fn standard_vectors() {
        let vectors = [
            (
                "",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
            (
                concat!(
                    "abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmn",
                    "hijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
                ),
                "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1",
            ),
        ];
        for (message, expected) in vectors {
            assert_eq!(hex_digest(message.as_bytes()), expected);
        }
        assert_eq!(
            hex_digest(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0",
        );
    }

    #[test]
    fn input_larger_than_one_mebibyte() {
        assert_eq!(
            hex_digest(&vec![b'a'; 1_048_577]),
            "4a3f0c0c213adea174f9a3d4c13177315b588bdb2e9c1012d3d0bf0453ca0f6a",
        );
    }

    #[test]
    fn incremental_and_one_shot_hashes_agree_at_block_and_padding_boundaries() {
        for length in [0, 1, 55, 56, 63, 64, 65, 119, 120, 128, 4096] {
            let bytes: Vec<_> = (0..length).map(|i| i as u8).collect();
            for size in [1, 7, 63, 64, 65, 256] {
                let mut hash = Sha256::new();
                for chunk in bytes.chunks(size) {
                    hash.update(chunk);
                    hash.update(&[]);
                }
                assert_eq!(
                    hash.finish(),
                    hex_digest(&bytes),
                    "length {length}, chunk {size}"
                );
            }
        }
    }
}
