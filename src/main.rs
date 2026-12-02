use engine::engine::{Engine, SearchResult, MATE};
use parsers::{
  position::Position,
  time::{Constraints, Time},
};
use std::sync::{
  atomic::{AtomicBool, Ordering},
  Arc,
};
use std::time::Duration;
use structs::{print_bitboard, Board, Sides};
use threading::ThreadPool;

mod engine;
mod hashing;
mod lib;
mod movegen;
mod parsers;
mod structs;
mod threading;

fn ucimode() {
  // Identification
  println!("id name {} (commit: {})", lib::NAME, env!("GIT_HASH"));
  println!("id author {}", lib::AUTHOR);
  // Options

  // Ready
  println!("uciok");
}

fn print_info(result: &SearchResult) {
  if result.score.abs() > MATE - 1000.0 {
    let plies = (MATE - result.score.abs()) as i32;
    let mate_in = ((plies + 1) / 2) * if result.score > 0.0 { 1 } else { -1 };
    println!(
      "info depth {} score mate {} pv {}",
      result.depth, mate_in, result.line
    );
  } else {
    println!(
      "info depth {} score cp {} pv {}",
      result.depth,
      (result.score * 100.0) as i32,
      result.line
    );
  }
}

fn plan(constraints: &Constraints, turn: Sides) -> (u8, Option<Duration>) {
  let side = turn as usize;

  if let Some(depth) = constraints.depth {
    return (depth.clamp(1, 64) as u8, None);
  }

  if let Some(movetime) = constraints.movetime {
    return (64, Some(Duration::from_millis(movetime as u64)));
  }

  if constraints.infinite {
    return (64, Some(Duration::from_secs(10)));
  }

  if let Some(timer) = constraints.time.as_ref() {
    if timer.time_msec[side] > 0 {
      let remaining = timer.time_msec[side] as u64;
      let increment = timer.inc_msec[side].max(0) as u64;
      let moves_to_go = if timer.mtg > 0 { timer.mtg as u64 } else { 30 };
      let budget = (remaining / moves_to_go + increment / 2).max(10);
      return (64, Some(Duration::from_millis(budget)));
    }
  }

  (64, Some(Duration::from_millis(2000)))
}

struct Searcher {
  handle: Option<std::thread::JoinHandle<()>>,
  stop: Arc<AtomicBool>,
}

impl Searcher {
  fn new() -> Self {
    Self {
      handle: None,
      stop: Arc::new(AtomicBool::new(false)),
    }
  }

  fn search(&mut self, board: Board, history: Vec<u64>, constraints: &Constraints) {
    self.stop_and_join();

    let (max_depth, budget) = plan(constraints, board.turn);
    self.stop.store(false, Ordering::Relaxed);
    let stop = self.stop.clone();

    self.handle = Some(std::thread::spawn(move || {
      let mut pool = ThreadPool::new(25);

      match pool.search_with_progress(board, history, max_depth, budget, Some(stop), print_info) {
        Some(result) => println!("bestmove {}", result.best_move),
        None => println!("bestmove 0000"),
      }
    }));
  }

  fn stop_and_join(&mut self) {
    self.stop.store(true, Ordering::Relaxed);
    if let Some(handle) = self.handle.take() {
      let _ = handle.join();
    }
  }
}

fn perft(board: Board, depth: u8) -> u64 {
  if depth == 0 {
    return 1;
  }

  let moves = movegen::movegen::MoveGen::gen_moves(board, board.turn, true);
  if depth == 1 {
    return moves.len() as u64;
  }

  let mut nodes = 0;
  for m in moves {
    let mut child = board;
    child.apply_move(m);
    nodes += perft(child, depth - 1);
  }
  nodes
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
  let mut board: Board = Board::default();
  let mut history: Vec<u64> = vec![hashing::hash(&board)];
  let mut searcher = Searcher::new();

  loop {
    let Some(input) = lib::get_input("") else {
      searcher.stop_and_join();
      break;
    };
    let args: Vec<&str> = input.split(" ").collect();
    let command: &str = args.first().unwrap_or(&"");
    if input.is_empty() {
      continue;
    }
    match command {
      "uci" => ucimode(),
      "isready" => {
        println!("readyok")
      }
      "setoption" => {}
      "register" => {}
      "ucinewgame" => {
        searcher.stop_and_join();
        history.clear();
      }
      "position" => {
        searcher.stop_and_join();
        match Position::parse_position(&args) {
          Ok((b, h)) => {
            board = b;
            history = h;
          }
          Err(_) => {
            println!("info string illegal position");
            continue;
          }
        }
      }
      "go" => {
        let constraints = Time::parse_time(&args);
        searcher.search(board, history.clone(), &constraints);
      }
      "stop" => searcher.stop_and_join(),
      "ponder" => {}
      "ponderhint" => {}
      "pb" => {
        println!();
        print_bitboard(board.get_sides()[0] | board.get_sides()[1]);
        println!();
        print_bitboard(board.get_sides()[0]);
        println!();
        print_bitboard(board.get_sides()[1])
      }
      "test" => {
        let eval = Engine::evaluate(board);
        println!("{}", eval);
      }
      "moves" => {
        let legal = movegen::movegen::MoveGen::gen_moves(board, board.turn, true);
        let uci: Vec<String> = legal.iter().map(|m| m.to_string()).collect();
        println!("info string {} legal moves: {}", legal.len(), uci.join(" "));
      }
      "perft" => {
        let depth = args.get(1).and_then(|d| d.parse::<u8>().ok()).unwrap_or(1);
        let start = std::time::Instant::now();
        let nodes = perft(board, depth);
        println!(
          "info string perft {} nodes {} time {:?}",
          depth,
          nodes,
          start.elapsed()
        );
      }
      "quit" => {
        searcher.stop_and_join();
        break;
      }
      _ => println!("Error unknown command: {}", command),
    }
  }

  Ok(())
}

#[cfg(test)]
mod tests {
  use engine::engine::Engine;
  use lib::{alph_to_pos, pos_to_alph};
  use movegen::movegen::MoveGen;
  use parsers::{
    fen::Fen,
    time::{Constraints, TimerKeeper},
  };
  use structs::{Pieces, Sides};
  use Iridium::bitcount;

  use super::*;

  #[test]
  fn test_eval() {
    let test_fen: Vec<&str> = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq e3 0 1"
      .split(" ")
      .collect();

    let result = Engine::evaluate(Fen::from_fen(&test_fen).unwrap());
    assert!(result.abs() < 1e-4);
  }

  #[test]
  fn test_movegen() {
    let test_fen: Vec<&str> = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR b KQkq e3 0 1"
      .split(" ")
      .collect();

    let result = MoveGen::gen_moves(Fen::from_fen(&test_fen).unwrap(), Sides::BLACK, true);
    assert_eq!(result.len(), 20);
  }

  fn parse(fen: &str) -> Board {
    let parts: Vec<&str> = fen.split(" ").collect();
    Fen::from_fen(&parts).unwrap()
  }

  #[test]
  fn test_perft_startpos() {
    assert_eq!(perft(Board::default(), 1), 20);
    assert_eq!(perft(Board::default(), 2), 400);
    assert_eq!(perft(Board::default(), 3), 8902);
  }

  #[test]
  fn test_perft_kiwipete() {
    let board = parse("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
    assert_eq!(perft(board, 1), 48);
    assert_eq!(perft(board, 2), 2039);
  }

  #[test]
  fn test_castling_rights_parsing() {
    let both = parse("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1");
    let moves = MoveGen::gen_moves(both, Sides::WHITE, true);
    assert!(moves.iter().any(|m| m.to_string() == "e1g1"));
    assert!(moves.iter().any(|m| m.to_string() == "e1c1"));

    let king_side_only = parse("4k3/8/8/8/8/8/8/R3K2R w K - 0 1");
    let moves = MoveGen::gen_moves(king_side_only, Sides::WHITE, true);
    assert!(moves.iter().any(|m| m.to_string() == "e1g1"));
    assert!(!moves.iter().any(|m| m.to_string() == "e1c1"));
  }

  #[test]
  fn test_castling_moves_rook() {
    let mut board = parse("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1");
    let castle = MoveGen::gen_moves(board, Sides::WHITE, true)
      .into_iter()
      .find(|m| m.to_string() == "e1c1")
      .unwrap();

    board.apply_move(castle);

    assert_eq!(
      board.bb_pieces[Sides::WHITE as usize][Pieces::ROOK as usize].0,
      (1u64 << 3) | (1u64 << 7)
    );
    assert_eq!(
      board.bb_pieces[Sides::WHITE as usize][Pieces::KING as usize].0,
      1u64 << 2
    );
  }

  #[test]
  fn test_en_passant() {
    let mut board = parse("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1");
    let ep = MoveGen::gen_moves(board, Sides::WHITE, true)
      .into_iter()
      .find(|m| m.to_string() == "e5d6")
      .unwrap();

    assert!(ep.en_passant);
    board.apply_move(ep);

    assert_eq!(
      board.bb_pieces[Sides::BLACK as usize][Pieces::PAWN as usize].0,
      0
    );
  }

  #[test]
  fn test_promotion() {
    let mut board = parse("4k3/1P6/8/8/8/8/8/4K3 w - - 0 1");
    let promo = MoveGen::gen_moves(board, Sides::WHITE, true)
      .into_iter()
      .find(|m| m.to_string() == "b7b8q")
      .unwrap();

    assert_eq!(promo.promotion, Some(Pieces::QUEEN));
    board.apply_move(promo);

    assert_eq!(
      board.bb_pieces[Sides::WHITE as usize][Pieces::QUEEN as usize].0,
      1u64 << 57
    );
    assert_eq!(
      board.bb_pieces[Sides::WHITE as usize][Pieces::PAWN as usize].0,
      0
    );
  }

  #[test]
  fn test_search_finds_mate() {
    let board = parse("6k1/5ppp/8/8/8/8/5PPP/3Q2K1 w - - 0 1");
    let result = ThreadPool::new(4).search(board, vec![], 3, None, None).unwrap();

    assert_eq!(result.best_move.to_string(), "d1d8");
    assert!(result.score > MATE - 100.0);
  }

  #[test]
  fn test_no_legal_moves_does_not_panic() {
    let board = parse("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1");
    assert!(ThreadPool::new(4).search(board, vec![], 3, None, None).is_none());
  }

  #[test]
  fn test_time() {
    let command: Vec<&str> = "go wtime 300000 btime 300000 winc 0 binc 0"
      .split(" ")
      .collect();

    let res = Time::parse_time(&command[0..]);

    assert_eq!(
      res,
      Constraints {
        time: Some(TimerKeeper {
          time_msec: [300000, 300000],
          inc_msec: [0, 0],
          mtg: 0
        }),
        depth: None,
        nodes: None,
        mate: None,
        movetime: None,
        infinite: false,
        ponder: false
      }
    );
  }

  #[test]
  fn test_alph_to_pos() {
    assert_eq!(alph_to_pos("e5"), Ok(36))
  }

  #[test]
  fn test_pos_to_alph() {
    assert_eq!(pos_to_alph(36), Ok("e5".to_string()))
  }

  #[test]
  fn test_bitcount() {
    assert_eq!(8.0, bitcount(Board::default().bb_pieces[0][0].0));
  }

  // #[test]
  // fn test_apply_move() {
  //   let mut tboard: Board = Board::default();

  //   print_bitboard(tboard.bb_pieces[0][Pieces::KNIGHT as usize]);

  //   println!();
  //   tboard.apply_move(Move { start: 1, dest: 18, capture: None });

  //   print_bitboard(tboard.bb_pieces[0][Pieces::KNIGHT as usize]);
  // }
}
