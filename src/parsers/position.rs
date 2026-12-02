use std::fmt::Error;

use crate::hashing;
use crate::lib::alph_to_pos;
use crate::movegen::movegen::MoveGen;
use crate::structs::{Board, Move, Pieces};

use super::fen::Fen;

pub struct Position;
impl Position {
  /// Returns the parsed board together with the hashes of every position since
  /// the last irreversible move, used for repetition detection.
  pub fn parse_position(args: &[&str]) -> Result<(Board, Vec<u64>), Error> {
    let mut board: Board = Board::default();
    let mut history: Vec<u64> = Vec::new();
    let mut token_id = 0;

    while let Some(t) = args.get(token_id) {
      match *t {
        "startpos" => board = Board::default(),
        "fen" => {
          // A FEN is always six fields
          let end = (token_id + 7).min(args.len());
          let fen = args.get(token_id + 1..end).ok_or(Error)?;
          board = Fen::from_fen(fen).map_err(|_| Error)?;
          token_id = end - 1;
        }
        "moves" => {
          history.clear();
          history.push(hashing::hash(&board));

          for text in &args[(token_id + 1)..] {
            let m = Self::parse_uci_move(board, text)?;
            board.apply_move(m);

            // A capture or pawn move makes every earlier position irrelevant
            // for repetition purposes.
            if board.half_moves == 0 {
              history.clear();
            }
            history.push(hashing::hash(&board));
          }

          return Ok((board, history));
        }
        _ => {}
      }
      token_id += 1;
    }

    history.push(hashing::hash(&board));
    Ok((board, history))
  }

  fn parse_uci_move(board: Board, text: &str) -> Result<Move, Error> {
    if text.len() < 4 {
      return Err(Error);
    }

    let start = alph_to_pos(&text[0..2])?;
    let dest = alph_to_pos(&text[2..4])?;

    let promotion = match text.as_bytes().get(4).map(|b| b.to_ascii_lowercase()) {
      Some(b'q') => Some(Pieces::QUEEN),
      Some(b'r') => Some(Pieces::ROOK),
      Some(b'b') => Some(Pieces::BISHOP),
      Some(b'n') => Some(Pieces::KNIGHT),
      _ => None,
    };

    MoveGen::gen_moves(board, board.turn, true)
      .into_iter()
      .find(|m| m.start == start && m.dest == dest && m.promotion == promotion)
      .ok_or(Error)
  }
}
