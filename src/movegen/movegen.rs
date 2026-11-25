use crate::structs::{BitBoard, Board, Move, Pieces, Sides};

pub struct MoveGen;

impl MoveGen {
  const KNIGHT_STEPS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
  ];

  const KING_STEPS: [(i8, i8); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
  ];

  const BISHOP_DIRS: [(i8, i8); 4] = [(1, 1), (1, -1), (-1, 1), (-1, -1)];
  const ROOK_DIRS: [(i8, i8); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

  pub fn gen_moves(board: Board, side: Sides, legal_check: bool) -> Vec<Move> {
    let mut moves: Vec<Move> = vec![];
    let pieces = board.bb_pieces[side as usize];

    moves.append(&mut Self::pawn_moves(
      pieces[Pieces::PAWN as usize],
      board,
      side,
    ));
    moves.append(&mut Self::knight_moves(
      pieces[Pieces::KNIGHT as usize],
      board,
      side,
    ));
    moves.append(&mut Self::bishop_moves(
      pieces[Pieces::BISHOP as usize],
      board,
      side,
    ));
    moves.append(&mut Self::rook_moves(
      pieces[Pieces::ROOK as usize],
      board,
      side,
    ));
    moves.append(&mut Self::queen_moves(
      pieces[Pieces::QUEEN as usize],
      board,
      side,
    ));
    moves.append(&mut Self::king_moves(
      pieces[Pieces::KING as usize],
      board,
      side,
      legal_check,
    ));

    if legal_check {
      moves.retain(|m| {
        let mut clone = board;
        clone.apply_move(*m);
        !Self::is_square_attacked(clone, clone.king_square(side), !side)
      });
    }

    moves
  }

  /// Returns true if `sq` is attacked by any piece of side `by`.
  pub fn is_square_attacked(board: Board, sq: u8, by: Sides) -> bool {
    let pieces = board.bb_pieces[by as usize];
    let (file, rank) = ((sq % 8) as i8, (sq / 8) as i8);

    // Pawns. A white pawn on the previous rank attacks forwards, i.e. it must
    // sit one rank "behind" the target from its own point of view.
    let pawn_offsets: [(i8, i8); 2] = if by == Sides::WHITE {
      [(-1, -1), (1, -1)]
    } else {
      [(-1, 1), (1, 1)]
    };
    for &(df, dr) in pawn_offsets.iter() {
      if let Some(from) = Self::offset_square(file, rank, df, dr) {
        if pieces[Pieces::PAWN as usize] & BitBoard::from_pos(from) != BitBoard(0) {
          return true;
        }
      }
    }

    for &(df, dr) in Self::KNIGHT_STEPS.iter() {
      if let Some(from) = Self::offset_square(file, rank, df, dr) {
        if pieces[Pieces::KNIGHT as usize] & BitBoard::from_pos(from) != BitBoard(0) {
          return true;
        }
      }
    }

    for &(df, dr) in Self::KING_STEPS.iter() {
      if let Some(from) = Self::offset_square(file, rank, df, dr) {
        if pieces[Pieces::KING as usize] & BitBoard::from_pos(from) != BitBoard(0) {
          return true;
        }
      }
    }

    let queens = pieces[Pieces::QUEEN as usize];
    let bishops = pieces[Pieces::BISHOP as usize] | queens;
    let rooks = pieces[Pieces::ROOK as usize] | queens;
    let occupied = board.bb_sides[0] | board.bb_sides[1];

    for &(df, dr) in Self::BISHOP_DIRS.iter() {
      let mut f = file + df;
      let mut r = rank + dr;
      while (0..8).contains(&f) && (0..8).contains(&r) {
        let from = (r * 8 + f) as u8;
        let bb = BitBoard::from_pos(from);
        if bishops & bb != BitBoard(0) {
          return true;
        }
        // Any other piece blocks the ray
        if occupied & bb != BitBoard(0) {
          break;
        }
        f += df;
        r += dr;
      }
    }

    for &(df, dr) in Self::ROOK_DIRS.iter() {
      let mut f = file + df;
      let mut r = rank + dr;
      while (0..8).contains(&f) && (0..8).contains(&r) {
        let from = (r * 8 + f) as u8;
        let bb = BitBoard::from_pos(from);
        if rooks & bb != BitBoard(0) {
          return true;
        }
        if occupied & bb != BitBoard(0) {
          break;
        }
        f += df;
        r += dr;
      }
    }

    false
  }

  fn offset_square(file: i8, rank: i8, df: i8, dr: i8) -> Option<u8> {
    let f = file + df;
    let r = rank + dr;
    if (0..8).contains(&f) && (0..8).contains(&r) {
      Some((r * 8 + f) as u8)
    } else {
      None
    }
  }

  pub fn check_capture(p: u8, board: Board, side: Sides) -> Option<Pieces> {
    let mut capture: Option<Pieces> = None;

    if BitBoard::from_pos(p) & board.bb_sides[!side as usize] != BitBoard(0) {
      for (piece, pieces) in board.bb_pieces[!side as usize].into_iter().enumerate() {
        if pieces & BitBoard::from_pos(p) != BitBoard(0) {
          capture = Pieces::from_usize(piece);
        }
      }
    }
    capture
  }

  fn push_pawn_move(
    moves: &mut Vec<Move>, start: u8, dest: u8, capture: Option<Pieces>, promotes: bool,
  ) {
    if promotes {
      for promo in [Pieces::QUEEN, Pieces::ROOK, Pieces::BISHOP, Pieces::KNIGHT] {
        moves.push(Move {
          promotion: Some(promo),
          ..Move::new(start, dest, capture)
        });
      }
    } else {
      moves.push(Move::new(start, dest, capture));
    }
  }

  pub fn pawn_moves(pawns: BitBoard, board: Board, side: Sides) -> Vec<Move> {
    let mut moves: Vec<Move> = vec![];
    let empty_squares: BitBoard = !(board.bb_sides[0] | board.bb_sides[1]);

    let (dir, start_rank, promo_rank): (i8, i8, i8) = if side == Sides::WHITE {
      (1, 1, 7)
    } else {
      (-1, 6, 0)
    };

    let mut bb = pawns.0;
    while bb != 0 {
      let s = bb.trailing_zeros() as u8;
      bb &= bb - 1;

      let file = (s % 8) as i8;
      let rank = (s / 8) as i8;

      // Straight push
      let one_rank = rank + dir;
      if (0..8).contains(&one_rank) {
        let one = (one_rank * 8 + file) as u8;
        if BitBoard::from_pos(one) & empty_squares != BitBoard(0) {
          Self::push_pawn_move(&mut moves, s, one, None, one_rank == promo_rank);

          // Double push, only from the starting rank
          if rank == start_rank {
            let two_rank = rank + dir * 2;
            let two = (two_rank * 8 + file) as u8;
            if BitBoard::from_pos(two) & empty_squares != BitBoard(0) {
              moves.push(Move::new(s, two, None));
            }
          }
        }
      }

      for df in [-1i8, 1i8] {
        let Some(dest) = Self::offset_square(file, rank, df, dir) else {
          continue;
        };

        if let Some(capture) = Self::check_capture(dest, board, side) {
          let dest_rank = (dest / 8) as i8;
          Self::push_pawn_move(&mut moves, s, dest, Some(capture), dest_rank == promo_rank);
        } else if board.en_passant_square == Some(dest) {
          moves.push(Move {
            capture: Some(Pieces::PAWN),
            en_passant: true,
            ..Move::new(s, dest, None)
          });
        }
      }
    }

    moves
  }

  pub fn bishop_moves(bishops: BitBoard, board: Board, side: Sides) -> Vec<Move> {
    let mut moves: Vec<Move> = vec![];
    let mut bb = bishops.0;
    while bb != 0 {
      let s = bb.trailing_zeros() as u8;
      bb &= bb - 1;
      Self::slide_moves(&mut moves, board, side, s, &Self::BISHOP_DIRS);
    }
    moves
  }

  pub fn rook_moves(rooks: BitBoard, board: Board, side: Sides) -> Vec<Move> {
    let mut moves: Vec<Move> = vec![];
    let mut bb = rooks.0;
    while bb != 0 {
      let s = bb.trailing_zeros() as u8;
      bb &= bb - 1;
      Self::slide_moves(&mut moves, board, side, s, &Self::ROOK_DIRS);
    }
    moves
  }

  pub fn queen_moves(queens: BitBoard, board: Board, side: Sides) -> Vec<Move> {
    let mut moves: Vec<Move> = vec![];
    let mut bb = queens.0;
    while bb != 0 {
      let s = bb.trailing_zeros() as u8;
      bb &= bb - 1;
      Self::slide_moves(&mut moves, board, side, s, &Self::BISHOP_DIRS);
      Self::slide_moves(&mut moves, board, side, s, &Self::ROOK_DIRS);
    }
    moves
  }

  fn slide_moves(moves: &mut Vec<Move>, board: Board, side: Sides, from: u8, dirs: &[(i8, i8)]) {
    let file = (from % 8) as i8;
    let rank = (from / 8) as i8;

    for &(df, dr) in dirs.iter() {
      let mut f = file + df;
      let mut r = rank + dr;

      while (0..8).contains(&f) && (0..8).contains(&r) {
        let dest = (r * 8 + f) as u8;
        let dest_bb = BitBoard::from_pos(dest);

        if dest_bb & board.bb_sides[side as usize] != BitBoard(0) {
          break;
        }

        let capture = Self::check_capture(dest, board, side);
        moves.push(Move::new(from, dest, capture));

        if capture.is_some() {
          break;
        }

        f += df;
        r += dr;
      }
    }
  }

  pub fn knight_moves(knights: BitBoard, board: Board, side: Sides) -> Vec<Move> {
    let mut moves: Vec<Move> = vec![];
    let mut bb = knights.0;

    while bb != 0 {
      let s = bb.trailing_zeros() as u8;
      bb &= bb - 1;

      for &(df, dr) in Self::KNIGHT_STEPS.iter() {
        if let Some(dest) = Self::offset_square((s % 8) as i8, (s / 8) as i8, df, dr) {
          if BitBoard::from_pos(dest) & board.bb_sides[side as usize] != BitBoard(0) {
            continue;
          }
          let capture = Self::check_capture(dest, board, side);
          moves.push(Move::new(s, dest, capture));
        }
      }
    }

    moves
  }

  pub fn king_moves(kings: BitBoard, board: Board, side: Sides, allow_castling: bool) -> Vec<Move> {
    let mut moves: Vec<Move> = vec![];
    let mut bb = kings.0;

    while bb != 0 {
      let s = bb.trailing_zeros() as u8;
      bb &= bb - 1;

      for &(df, dr) in Self::KING_STEPS.iter() {
        if let Some(dest) = Self::offset_square((s % 8) as i8, (s / 8) as i8, df, dr) {
          if BitBoard::from_pos(dest) & board.bb_sides[side as usize] != BitBoard(0) {
            continue;
          }
          let capture = Self::check_capture(dest, board, side);
          moves.push(Move::new(s, dest, capture));
        }
      }

      if allow_castling {
        Self::castle_moves(&mut moves, board, side, s);
      }
    }

    moves
  }

  fn castle_moves(moves: &mut Vec<Move>, board: Board, side: Sides, king_sq: u8) {
    let (home, king_side, queen_side): (u8, bool, bool) = match side {
      Sides::WHITE => (4, board.white_can_oo, board.white_can_ooo),
      Sides::BLACK => (60, board.black_can_oo, board.black_can_ooo),
    };

    if king_sq != home {
      return;
    }

    let occ = board.bb_sides[0] | board.bb_sides[1];
    let rooks = board.bb_pieces[side as usize][Pieces::ROOK as usize];
    let empty = |sq: u8| BitBoard::from_pos(sq) & occ == BitBoard(0);
    let has_rook = |sq: u8| rooks & BitBoard::from_pos(sq) != BitBoard(0);

    if king_side
      && has_rook(home + 3)
      && empty(home + 1)
      && empty(home + 2)
      && !Self::is_square_attacked(board, home, !side)
      && !Self::is_square_attacked(board, home + 1, !side)
      && !Self::is_square_attacked(board, home + 2, !side)
    {
      moves.push(Move::new(home, home + 2, None));
    }

    if queen_side
      && has_rook(home - 4)
      && empty(home - 1)
      && empty(home - 2)
      && empty(home - 3)
      && !Self::is_square_attacked(board, home, !side)
      && !Self::is_square_attacked(board, home - 1, !side)
      && !Self::is_square_attacked(board, home - 2, !side)
    {
      moves.push(Move::new(home, home - 2, None));
    }
  }
}
