use std::f32::INFINITY;
use std::sync::{
  atomic::{AtomicBool, Ordering},
  Arc,
};
use std::time::Instant;

use crate::{
  hashing,
  movegen::movegen::MoveGen,
  structs::{Board, Line, Move, Pieces, Sides},
};

pub const MATE: f32 = 100_000.0;

const TT_BITS: usize = 15;
const TT_SIZE: usize = 1 << TT_BITS;
const TT_MASK: usize = TT_SIZE - 1;

pub struct SearchResult {
  pub best_move: Move,
  pub score: f32,
  pub depth: u8,
  pub line: Line,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TtBound {
  Exact,
  Lower,
  Upper,
}

#[derive(Clone, Copy)]
struct TtEntry {
  used: bool,
  key: u64,
  score: f32,
  depth: u8,
  bound: TtBound,
  best: Option<Move>,
}

impl Default for TtEntry {
  fn default() -> Self {
    Self {
      used: false,
      key: 0,
      score: 0.0,
      depth: 0,
      bound: TtBound::Exact,
      best: None,
    }
  }
}

pub struct Engine {
  pub nodes: u64,
  deadline: Option<Instant>,
  stop: Option<Arc<AtomicBool>>,
  aborted: bool,
  tt: Vec<TtEntry>,
  history: Vec<u64>,
  path: Vec<u64>,
}
impl Engine {
  const PASSED_BONUS: [f32; 8] = [0.0, 0.05, 0.10, 0.20, 0.35, 0.60, 1.00, 0.0];

  const MG_PAWN_TABLE: [i16; 64] = [
    0, 0, 0, 0, 0, 0, 0, 0, 98, 134, 61, 95, 68, 126, 34, -11, -6, 7, 26, 31, 65, 56, 25, -20, -14,
    13, 6, 21, 23, 12, 17, -23, -27, -2, -5, 12, 17, 6, 10, -25, -26, -4, -4, -10, 3, 3, 33, -12,
    -35, -1, -20, -23, -15, 24, 38, -22, 0, 0, 0, 0, 0, 0, 0, 0,
  ];

  const MG_KNIGHT_TABLE: [i16; 64] = [
    -167, -89, -34, -49, 61, -97, -15, -107, -73, -41, 72, 36, 23, 62, 7, -17, -47, 60, 37, 65, 84,
    129, 73, 44, -9, 17, 19, 53, 37, 69, 18, 22, -13, 4, 16, 13, 28, 19, 21, -8, -23, -9, 12, 10,
    19, 17, 25, -16, -29, -53, -12, -3, -1, 18, -14, -19, -105, -21, -58, -33, -17, -28, -19, -23,
  ];

  const MG_BISHOP_TABLE: [i16; 64] = [
    -29, 4, -82, -37, -25, -42, 7, -8, -26, 16, -18, -13, 30, 59, 18, -47, -16, 37, 43, 40, 35, 50,
    37, -2, -4, 5, 19, 50, 37, 37, 7, -2, -6, 13, 13, 26, 34, 12, 10, 4, 0, 15, 15, 15, 14, 27, 18,
    10, 4, 15, 16, 0, 7, 21, 33, 1, -33, -3, -14, -21, -13, -12, -39, -21,
  ];

  const MG_ROOK_TABLE: [i16; 64] = [
    32, 42, 32, 51, 63, 9, 31, 43, 27, 32, 58, 62, 80, 67, 26, 44, -5, 19, 26, 36, 17, 45, 61, 16,
    -24, -11, 7, 26, 24, 35, -8, -20, -36, -26, -12, -1, 9, -7, 6, -23, -45, -25, -16, -17, 3, 0,
    -5, -33, -44, -16, -20, -9, -1, 11, -6, -71, -19, -13, 1, 17, 16, 7, -37, -26,
  ];

  const MG_QUEEN_TABLE: [i16; 64] = [
    -28, 0, 29, 12, 59, 44, 43, 45, -24, -39, -5, 1, -16, 57, 28, 54, -13, -17, 7, 8, 29, 56, 47,
    57, -27, -27, -16, -16, -1, 17, -2, 1, -9, -26, -9, -10, -2, -4, 3, -3, -14, 2, -11, -2, -5, 2,
    14, 5, -35, -8, 11, 2, 8, 15, -3, 1, -1, -18, -9, 10, -15, -25, -31, -50,
  ];

  const MG_KING_TABLE: [i16; 64] = [
    -65, 23, 16, -15, -56, -34, 2, 13, 29, -1, -20, -7, -8, -4, -38, -29, -9, 24, 2, -16, -20, 6,
    22, -22, -17, -20, -12, -27, -30, -25, -14, -36, -49, -1, -27, -39, -46, -44, -33, -51, -14,
    -14, -22, -46, -44, -30, -15, -27, 1, 7, -8, -64, -43, -16, 9, 8, -15, 36, 12, -54, 8, -28, 24,
    14,
  ];

  pub fn new() -> Self {
    Self {
      nodes: 0,
      deadline: None,
      stop: None,
      aborted: false,
      tt: vec![TtEntry::default(); TT_SIZE],
      history: Vec::new(),
      path: Vec::new(),
    }
  }

  /// Game positions up to and including the root, used for repetition checks.
  pub fn set_history(&mut self, history: Vec<u64>) {
    self.history = history;
  }

  pub fn set_deadline(&mut self, deadline: Option<Instant>) {
    self.deadline = deadline;
    self.aborted = false;
  }

  pub fn set_stop(&mut self, stop: Option<Arc<AtomicBool>>) {
    self.stop = stop;
  }

  /// Returns true once the time budget, a `stop` command, or an abort happened.
  fn time_up(&mut self) -> bool {
    if self.aborted {
      return true;
    }

    if self.nodes & 1023 == 0 {
      if let Some(deadline) = self.deadline {
        if Instant::now() >= deadline {
          self.aborted = true;
        }
      }
      if let Some(stop) = &self.stop {
        if stop.load(Ordering::Relaxed) {
          self.aborted = true;
        }
      }
    }

    self.aborted
  }

  pub fn piece_value(piece: Pieces) -> f32 {
    match piece {
      Pieces::PAWN => 1.0,
      Pieces::KNIGHT => 3.0,
      Pieces::BISHOP => 3.2,
      Pieces::ROOK => 5.0,
      Pieces::QUEEN => 9.0,
      Pieces::KING => 0.0,
    }
  }

  fn pst(piece: Pieces, side: Sides, square: u8) -> f32 {
    let index = if side == Sides::WHITE {
      (square ^ 56) as usize
    } else {
      square as usize
    };

    let value = match piece {
      Pieces::PAWN => Self::MG_PAWN_TABLE[index],
      Pieces::KNIGHT => Self::MG_KNIGHT_TABLE[index],
      Pieces::BISHOP => Self::MG_BISHOP_TABLE[index],
      Pieces::ROOK => Self::MG_ROOK_TABLE[index],
      Pieces::QUEEN => Self::MG_QUEEN_TABLE[index],
      Pieces::KING => Self::MG_KING_TABLE[index],
    };

    value as f32 / 100.0
  }

  pub fn evaluate(board: Board) -> f32 {
    let phase = Self::phase(&board);
    let mut score = 0.0;

    for side in [Sides::WHITE, Sides::BLACK] {
      let sign = if side == Sides::WHITE { 1.0 } else { -1.0 };

      for (piece_index, bb) in board.bb_pieces[side as usize].into_iter().enumerate() {
        let Some(piece) = Pieces::from_usize(piece_index) else {
          continue;
        };

        let mut bits = bb.0;
        while bits != 0 {
          let square = bits.trailing_zeros() as u8;
          bits &= bits - 1;

          score += sign * Self::piece_value(piece);

          let placement = if piece == Pieces::KING {
            Self::pst(piece, side, square) * phase
              + Self::endgame_king(&board, side, square) * (1.0 - phase)
          } else {
            Self::pst(piece, side, square)
          };

          score += sign * placement;
        }
      }

      score += sign * Self::pawn_score(&board, side, phase);
    }

    if board.half_moves > 70 {
      let remaining = 100u64.saturating_sub(board.half_moves) as f32;
      score *= (remaining / 30.0).clamp(0.0, 1.0);
    }

    score
  }

  fn phase(board: &Board) -> f32 {
    let mut phase = 0u32;

    for side in [Sides::WHITE, Sides::BLACK] {
      let pieces = &board.bb_pieces[side as usize];
      phase += pieces[Pieces::KNIGHT as usize].0.count_ones();
      phase += pieces[Pieces::BISHOP as usize].0.count_ones();
      phase += 2 * pieces[Pieces::ROOK as usize].0.count_ones();
      phase += 4 * pieces[Pieces::QUEEN as usize].0.count_ones();
    }

    phase.min(24) as f32 / 24.0
  }

  fn file_mask(file: i32) -> u64 {
    if (0..8).contains(&file) {
      0x0101_0101_0101_0101u64 << file
    } else {
      0
    }
  }

  fn passed_mask(side: Sides, square: u8) -> u64 {
    let file = (square % 8) as i32;
    let rank = (square / 8) as i32;

    let files = Self::file_mask(file - 1) | Self::file_mask(file) | Self::file_mask(file + 1);

    let ahead = if side == Sides::WHITE {
      if rank >= 7 {
        0
      } else {
        !0u64 << (8 * (rank + 1))
      }
    } else if rank == 0 {
      0
    } else {
      (1u64 << (8 * rank)) - 1
    };

    files & ahead
  }

  fn is_passed_pawn(board: &Board, side: Sides, square: u8) -> bool {
    board.bb_pieces[!side as usize][Pieces::PAWN as usize].0 & Self::passed_mask(side, square) == 0
  }

  /// Endgame king: centralization plus proximity to the passed pawns.
  fn endgame_king(board: &Board, side: Sides, square: u8) -> f32 {
    let file = (square % 8) as i32;
    let rank = (square / 8) as i32;

    let file_distance = (file - 3).abs().min((file - 4).abs());
    let rank_distance = (rank - 3).abs().min((rank - 4).abs());
    let mut value = 0.25 * (1.0 - (file_distance + rank_distance) as f32 / 6.0);

    for pawn_side in [side, !side] {
      let mut bits = board.bb_pieces[pawn_side as usize][Pieces::PAWN as usize].0;
      while bits != 0 {
        let pawn = bits.trailing_zeros() as u8;
        bits &= bits - 1;

        if !Self::is_passed_pawn(board, pawn_side, pawn) {
          continue;
        }

        let pawn_file = (pawn % 8) as i32;
        let pawn_rank = (pawn / 8) as i32;
        let distance = ((file - pawn_file).abs() + (rank - pawn_rank).abs()) as f32;
        value += (7.0 - distance).max(0.0) * 0.02;
      }
    }

    value
  }

  fn pawn_score(board: &Board, side: Sides, phase: f32) -> f32 {
    let pawns = board.bb_pieces[side as usize][Pieces::PAWN as usize].0;

    if pawns == 0 {
      return 0.0;
    }

    let enemies = board.bb_pieces[!side as usize][Pieces::PAWN as usize].0;
    let rooks = board.bb_pieces[side as usize][Pieces::ROOK as usize].0;
    let occupied = board.bb_sides[0].0 | board.bb_sides[1].0;
    let passed_weight = 0.6 + 0.8 * (1.0 - phase);

    let mut score = 0.0;

    // Doubled pawns
    let mut file_counts = [0u32; 8];
    for file in 0..8 {
      file_counts[file] = (pawns & Self::file_mask(file as i32)).count_ones();
    }
    for count in file_counts {
      if count > 1 {
        score -= 0.15 * (count - 1) as f32;
      }
    }

    let mut bits = pawns;
    while bits != 0 {
      let square = bits.trailing_zeros() as u8;
      bits &= bits - 1;

      let file = (square % 8) as i32;
      let rank = square / 8;
      let neighbours = Self::file_mask(file - 1) | Self::file_mask(file + 1);

      // Isolated pawns
      if pawns & neighbours == 0 {
        score -= 0.12;
      }

      if enemies & Self::passed_mask(side, square) == 0 {
        let relative_rank = if side == Sides::WHITE { rank } else { 7 - rank } as usize;

        let mut bonus = Self::PASSED_BONUS[relative_rank] * passed_weight;

        // A passed pawn with a friend beside it is harder to stop
        if pawns & neighbours != 0 {
          bonus += 0.12;
        }

        // Blockaded passed pawns are much less dangerous
        let front = match side {
          Sides::WHITE if rank < 7 => Some(square + 8),
          Sides::BLACK if rank > 0 => Some(square - 8),
          _ => None,
        };
        if let Some(front) = front {
          if occupied & (1u64 << front) != 0 {
            bonus -= 0.15;
          }
        }

        // A rook behind the pawn supports its advance
        let mut same_file_rooks = rooks & Self::file_mask(file);
        while same_file_rooks != 0 {
          let rook = same_file_rooks.trailing_zeros() as u8;
          same_file_rooks &= same_file_rooks - 1;

          let behind = if side == Sides::WHITE {
            rook / 8 < rank
          } else {
            rook / 8 > rank
          };

          if behind {
            bonus += 0.12;
            break;
          }
        }

        score += bonus;
      }
    }

    score
  }

  fn eval_relative(board: Board) -> f32 {
    let score = Self::evaluate(board);
    if board.turn == Sides::WHITE {
      score
    } else {
      -score
    }
  }

  /// True when `key` has been seen often enough for this node to be a draw.
  ///
  /// A repeat inside the current search line counts immediately, because the
  /// side to move can keep repeating. A position that only existed before the
  /// root must have occurred twice already: this occurrence is what makes it a
  /// threefold repetition.
  fn is_repetition(&self, key: u64, half_moves: u64) -> bool {
    let total = self.history.len() + self.path.len();
    let window = (half_moves as usize).min(total);

    let mut prior = 0;
    let mut step = 2; // only positions with the same side to move can repeat

    while step <= window {
      let index = total - step;
      let seen = if index < self.history.len() {
        self.history[index]
      } else {
        self.path[index - self.history.len()]
      };

      if seen == key {
        if step <= self.path.len() {
          return true;
        }
        prior += 1;
      }

      step += 2;
    }

    prior >= 2
  }

  fn tt_probe(&self, key: u64) -> Option<TtEntry> {
    let entry = self.tt[(key as usize) & TT_MASK];
    if entry.used && entry.key == key {
      Some(entry)
    } else {
      None
    }
  }

  fn tt_store(
    &mut self, key: u64, depth: u8, score: f32, bound: TtBound, best: Option<Move>, ply: u8,
  ) {
    let index = (key as usize) & TT_MASK;
    let entry = &mut self.tt[index];

    // Replace only when the slot is free, matches, or is shallower
    if !entry.used || entry.key == key || entry.depth <= depth {
      *entry = TtEntry {
        used: true,
        key,
        score: Self::score_to_tt(score, ply),
        depth,
        bound,
        best,
      };
    }
  }

  fn score_to_tt(score: f32, ply: u8) -> f32 {
    if score > MATE - 1000.0 {
      score + ply as f32
    } else if score < -(MATE - 1000.0) {
      score - ply as f32
    } else {
      score
    }
  }

  fn score_from_tt(score: f32, ply: u8) -> f32 {
    if score > MATE - 1000.0 {
      score - ply as f32
    } else if score < -(MATE - 1000.0) {
      score + ply as f32
    } else {
      score
    }
  }

  fn order_moves(mut moves: Vec<Move>, tt_move: Option<Move>) -> Vec<Move> {
    moves.sort_by(|a, b| {
      let a_is_tt = tt_move == Some(*a);
      let b_is_tt = tt_move == Some(*b);

      b_is_tt.cmp(&a_is_tt).then(
        Self::move_priority(b)
          .partial_cmp(&Self::move_priority(a))
          .unwrap(),
      )
    });
    moves
  }

  fn move_priority(m: &Move) -> f32 {
    let capture = m.capture.map(Self::piece_value).unwrap_or(0.0);
    let promotion = m.promotion.map(Self::piece_value).unwrap_or(0.0);
    capture * 10.0 + promotion
  }

  /// True when neither side can possibly mate: no pawns, rooks or queens and
  /// at most one minor piece on the board.
  fn is_insufficient_material(board: &Board) -> bool {
    for side in [Sides::WHITE, Sides::BLACK] {
      for piece in [Pieces::PAWN, Pieces::ROOK, Pieces::QUEEN] {
        if board.bb_pieces[side as usize][piece as usize].0 != 0 {
          return false;
        }
      }
    }

    let minors = [Pieces::KNIGHT, Pieces::BISHOP]
      .iter()
      .map(|&piece| {
        board.bb_pieces[0][piece as usize].0.count_ones()
          + board.bb_pieces[1][piece as usize].0.count_ones()
      })
      .sum::<u32>();

    minors <= 1
  }

  fn is_draw(board: &Board) -> bool {
    board.half_moves >= 100 || Self::is_insufficient_material(board)
  }

  pub fn search_chunk(
    &mut self, board: Board, chunk: &[Move], depth: u8, deadline: Option<Instant>,
  ) -> Option<SearchResult> {
    let mut best: Option<SearchResult> = None;

    for &m in chunk {
      if let Some(deadline) = deadline {
        if Instant::now() >= deadline {
          return None;
        }
      }
      if self
        .stop
        .as_ref()
        .is_some_and(|stop| stop.load(Ordering::Relaxed))
      {
        return None;
      }

      let mut child = board;
      child.apply_move(m);

      let (score, line) = self.negamax(child, -INFINITY, INFINITY, depth.saturating_sub(1), 1);

      if self.aborted {
        return None;
      }

      let score = -score;

      if best.as_ref().map_or(true, |b| score > b.score) {
        let mut pv = Line::new();
        pv.add_move(m);
        pv.extend(&line);
        best = Some(SearchResult {
          best_move: m,
          score,
          depth,
          line: pv,
        });
      }
    }

    best
  }

  fn negamax(&mut self, board: Board, alpha: f32, beta: f32, depth: u8, ply: u8) -> (f32, Line) {
    self.nodes += 1;

    if self.time_up() {
      return (-INFINITY, Line::new());
    }

    if Self::is_draw(&board) {
      return (0.0, Line::new());
    }

    let key = hashing::hash(&board);

    // Repetitions are draws, so a winning side avoids them and a losing side
    // steers into them.
    if board.half_moves >= 4 && self.is_repetition(key, board.half_moves) {
      return (0.0, Line::new());
    }

    self.path.push(key);

    let result = if depth == 0 {
      (self.quiesce(board, alpha, beta, 0, ply), Line::new())
    } else {
      self.negamax_node(board, alpha, beta, depth, ply, key)
    };

    self.path.pop();
    result
  }

  fn negamax_node(
    &mut self, board: Board, mut alpha: f32, beta: f32, depth: u8, ply: u8, key: u64,
  ) -> (f32, Line) {
    let mut tt_move: Option<Move> = None;

    if let Some(entry) = self.tt_probe(key) {
      tt_move = entry.best;

      if entry.depth >= depth && ply > 0 {
        let score = Self::score_from_tt(entry.score, ply);
        let usable = match entry.bound {
          TtBound::Exact => true,
          TtBound::Lower => score >= beta,
          TtBound::Upper => score <= alpha,
        };

        if usable {
          return (score, Line::new());
        }
      }
    }

    let moves = MoveGen::gen_moves(board, board.turn, true);

    if moves.is_empty() {
      let in_check = MoveGen::is_square_attacked(board, board.king_square(board.turn), !board.turn);
      return (if in_check { -MATE + ply as f32 } else { 0.0 }, Line::new());
    }

    let alpha_orig = alpha;
    let mut best_score = -INFINITY;
    let mut best_line = Line::new();
    let mut best_move: Option<Move> = None;

    for m in Self::order_moves(moves, tt_move) {
      let mut child = board;
      child.apply_move(m);

      let (score, line) = self.negamax(child, -beta, -alpha, depth - 1, ply + 1);
      let score = -score;

      if score > best_score {
        best_score = score;
        best_move = Some(m);

        if score > alpha {
          alpha = score;
          let mut pv = Line::new();
          pv.add_move(m);
          pv.extend(&line);
          best_line = pv;
        }
      }

      if alpha >= beta {
        break;
      }
    }

    if !self.aborted {
      let bound = if best_score >= beta {
        TtBound::Lower
      } else if best_score > alpha_orig {
        TtBound::Exact
      } else {
        TtBound::Upper
      };
      self.tt_store(key, depth, best_score, bound, best_move, ply);
    }

    (best_score, best_line)
  }

  fn quiesce(&mut self, board: Board, mut alpha: f32, beta: f32, qply: u8, ply: u8) -> f32 {
    self.nodes += 1;

    if self.time_up() {
      return -INFINITY;
    }

    if Self::is_draw(&board) {
      return 0.0;
    }

    if board.half_moves >= 4 {
      let key = hashing::hash(&board);
      if self.is_repetition(key, board.half_moves) {
        return 0.0;
      }
    }

    let in_check = MoveGen::is_square_attacked(board, board.king_square(board.turn), !board.turn);

    if !in_check {
      let stand_pat = Self::eval_relative(board);
      if stand_pat >= beta {
        return beta;
      }
      if stand_pat > alpha {
        alpha = stand_pat;
      }
    }

    // Bound the capture resolution so a long sequence cannot blow the stack.
    if qply >= 8 {
      return Self::eval_relative(board);
    }

    let moves = MoveGen::gen_moves(board, board.turn, true);

    if moves.is_empty() {
      return if in_check { -(MATE - ply as f32) } else { 0.0 };
    }

    let captures: Vec<Move> = moves
      .into_iter()
      .filter(|m| in_check || m.capture.is_some() || m.promotion.is_some())
      .collect();

    if captures.is_empty() {
      return alpha;
    }

    for m in Self::order_moves(captures, None) {
      let mut child = board;
      child.apply_move(m);

      let score = -self.quiesce(child, -beta, -alpha, qply + 1, ply + 1);

      if score >= beta {
        return beta;
      }
      if score > alpha {
        alpha = score;
      }
    }

    alpha
  }
}
