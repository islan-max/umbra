//! What the headphones ask before any talk: each side proves that it knows the key of the chip.
//!
//! It is the E1 function of Bluetooth, two rounds of the SAFER+ cipher, with a key that is the same in every
//! chip. The tables of the cipher are powers of 45, so they are calculated instead of copied.
type Block = [u8; 16];

const KEY: Block = [
    0x06, 0x77, 0x5F, 0x87, 0x91, 0x8D, 0xD4, 0x23, 0x00, 0x5D, 0xF1, 0xD8, 0xCF, 0x0C, 0x14, 0x2B,
];
/// Stands for the address of the device.
const ADDRESS: [u8; 6] = [0x11, 0x22, 0x33, 0x33, 0x22, 0x11];
/// What makes the second key out of the first.
const OFFSETS: Block = [
    0x17, 0xE5, 0x21, 0xC1, 0x4D, 0xA7, 0x6B, 0x83, 0xE9, 0x1B, 0xDF, 0x3F, 0xB3, 0x59, 0x95, 0x7D,
];
const SUBTRACTED: u16 = 0b1010_1010_0101_0101;
/// The bytes that are mixed with an exclusive or, and that then go through the powers and not the logarithms.
const POWERS: u16 = 0x9999;
const SHUFFLE: [usize; 16] = [8, 11, 12, 15, 2, 1, 6, 5, 10, 9, 14, 13, 0, 7, 4, 3];

fn is(mask: u16, i: usize) -> bool {
    mask >> i & 1 == 1
}

/// 45 to the power of `exponent`, modulo 257.
fn power(exponent: u32) -> u32 {
    (0..exponent % 256).fold(1, |value, _| value * 45 % 257)
}

fn schedule(key: &Block) -> [Block; 17] {
    let mut ring = [0; 17];
    ring[..16].copy_from_slice(key);
    ring[16] = key.iter().fold(0, |all, byte| all ^ byte);
    let mut keys = [*key; 17];
    for (word, out) in keys.iter_mut().enumerate().skip(1) {
        ring = ring.map(|byte| byte.rotate_left(3));
        *out = std::array::from_fn(|i| {
            let bias = power(power(17 * (word as u32 + 1) + i as u32 + 1)) as u8;
            ring[(word + i) % 17].wrapping_add(bias)
        });
    }
    keys
}

fn mix(state: &Block, key: &Block, exclusive: u16) -> Block {
    std::array::from_fn(|i| {
        if is(exclusive, i) {
            state[i] ^ key[i]
        } else {
            state[i].wrapping_add(key[i])
        }
    })
}

fn diffuse(mut state: Block) -> Block {
    for layer in 0..4 {
        for pair in state.as_chunks_mut::<2>().0 {
            let (a, b) = (pair[0], pair[1]);
            (pair[0], pair[1]) = (a.wrapping_mul(2).wrapping_add(b), a.wrapping_add(b));
        }
        if layer < 3 {
            state = SHUFFLE.map(|from| state[from]);
        }
    }
    state
}

/// `again` puts the input in once more before the third round.
fn cipher(input: &Block, key: &Block, again: bool) -> Block {
    let powers: [u8; 256] = std::array::from_fn(|i| power(i as u32) as u8);
    let mut logarithms = [0; 256];
    (0..256).for_each(|i| logarithms[powers[i] as usize] = i as u8);
    let keys = schedule(key);
    let mut state = *input;
    for round in 0..8 {
        if again && round == 2 {
            state = mix(&state, input, POWERS);
        }
        state = mix(&state, &keys[2 * round], POWERS);
        state = std::array::from_fn(|i| {
            let table = if is(POWERS, i) { &powers } else { &logarithms };
            table[state[i] as usize]
        });
        state = diffuse(mix(&state, &keys[2 * round + 1], !POWERS));
    }
    mix(&state, &keys[16], POWERS)
}

/// The answer to the 16 random bytes of the other side.
pub fn answer(challenge: &Block) -> Block {
    let first = cipher(challenge, &KEY, false);
    let between = std::array::from_fn(|i| (first[i] ^ challenge[i]).wrapping_add(ADDRESS[i % 6]));
    let second = std::array::from_fn(|i| {
        if is(SUBTRACTED, i) {
            KEY[i].wrapping_sub(OFFSETS[i])
        } else {
            KEY[i] ^ OFFSETS[i]
        }
    });
    cipher(&between, &second, true)
}
