//! Blob names.
//!
//! Names are computed without starting git. SHA-256 comes from the crate's `sha256`; SHA-1 is implemented here (to avoid
//! adding a dependency; FIPS 180-4). Correctness is checked by a unit test against the answers of `git hash-object`.

use crate::sha256;

/// Object format of the template checkout (the answer of `git rev-parse --show-object-format`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ObjectFormat {
    Sha1,
    Sha256,
}

impl ObjectFormat {
    /// Decided from the answer of `git rev-parse --show-object-format`. git answers only sha1 or sha256, so anything
    /// other than sha256 becomes sha1.
    pub fn from_answer(answer: &str) -> ObjectFormat {
        if answer.trim() == "sha256" {
            ObjectFormat::Sha256
        } else {
            ObjectFormat::Sha1
        }
    }
}

/// Name of the blob for the content (same as `git hash-object`).
pub fn blob_name(data: &[u8], format: ObjectFormat) -> String {
    let mut object = format!("blob {}\0", data.len()).into_bytes();
    object.extend_from_slice(data);
    match format {
        ObjectFormat::Sha1 => sha1_hex(&object),
        ObjectFormat::Sha256 => sha256::hex(&object),
    }
}

/// Returns the SHA-1 of `data` in lowercase hexadecimal.
fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    let message = sha256::padded(data);
    for block in message.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(value);
        }
    }
    sha256::words_hex(&h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_matches_known_vectors() {
        assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha1_hex(long), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
    }

    // Passing example: lengths around the padding boundaries (55 bytes fit one block with the 0x80 byte and the length, 56 need a second block, 64 fill
    // a block, 119 and 120 are the same boundary in the second block) match `sha1sum` of that many `a`.
    #[test]
    fn sha1_matches_sha1sum_around_the_padding_boundaries() {
        for (len, expected) in [
            (55, "c1c8bbdc22796e28c0e15163d20899b65621d65a"),
            (56, "c2db330f6083854c99d4b5bfb6e8f29f201be699"),
            (63, "03f09f5b158a7a8cdad920bddc29b81c18a551f5"),
            (64, "0098ba824b5c16427bd7a1122a5a442a25ec644d"),
            (65, "11655326c708d70319be2610e8a57d9a5b959d3b"),
            (119, "ee971065aaa017e0632a8ca6c77bb3bf8b1dfc56"),
            (120, "f34c1488385346a55709ba056ddd08280dd4c6d6"),
        ] {
            assert_eq!(sha1_hex(&vec![b'a'; len]), expected, "{len} bytes");
        }
    }

    #[test]
    fn blob_name_matches_git_hash_object() {
        // `printf 'hello\n' | git hash-object --stdin`, and the empty blob.
        assert_eq!(
            blob_name(b"hello\n", ObjectFormat::Sha1),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
        assert_eq!(
            blob_name(b"", ObjectFormat::Sha1),
            "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"
        );
        assert_eq!(
            blob_name(b"", ObjectFormat::Sha256),
            "473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813"
        );
        assert_eq!(ObjectFormat::from_answer("sha256\n"), ObjectFormat::Sha256);
        assert_eq!(ObjectFormat::from_answer(""), ObjectFormat::Sha1);
    }
}
