use std::sync::OnceLock;

use crate::structs::{Board, Sides};

/// Zobrist keys. The hash covers piece placement, side to move, castling
/// rights and the en passant square, which is exactly what a position needs
/// to be considered "the same" for repetition purposes.
struct Zobrist {
  pieces: [[[u64; 64]; 6]; 2],
  side: u64,
  castle: [u64; 16],
  ep: [u64; 64],
}

fn splitmix64(state: &mut u64) -> u64 {
  *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
  let mut z = *state;
  z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
  z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
  z ^ (z >> 31)
}

fn table() -> &'static Zobrist {
  static TABLE: OnceLock<Zobrist> = OnceLock::new();

  TABLE.get_or_init(|| {
    let mut state = 0x1234_5678_9ABC_DEF0u64;
    let mut table = Zobrist {
      pieces: [[[0; 64]; 6]; 2],
      side: splitmix64(&mut state),
      castle: [0; 16],
      ep: [0; 64],
    };

    for side in 0..2 {
      for piece in 0..6 {
        for square in 0..64 {
          table.pieces[side][piece][square] = splitmix64(&mut state);
        }
      }
    }
    for i in 0..16 {
      table.castle[i] = splitmix64(&mut state);
    }
    for i in 0..64 {
      table.ep[i] = splitmix64(&mut state);
    }

    table
  })
}

pub fn hash(board: &Board) -> u64 {
  let z = table();
  let mut hash = 0u64;

  for side in 0..2 {
    for piece in 0..6 {
      let mut bits = board.bb_pieces[side][piece].0;
      while bits != 0 {
        let square = bits.trailing_zeros() as usize;
        bits &= bits - 1;
        hash ^= z.pieces[side][piece][square];
      }
    }
  }

  if board.turn == Sides::BLACK {
    hash ^= z.side;
  }

  let mut rights = 0usize;
  if board.white_can_oo {
    rights |= 1;
  }
  if board.white_can_ooo {
    rights |= 2;
  }
  if board.black_can_oo {
    rights |= 4;
  }
  if board.black_can_ooo {
    rights |= 8;
  }
  hash ^= z.castle[rights];

  if let Some(square) = board.en_passant_square {
    hash ^= z.ep[square as usize];
  }

  hash
}