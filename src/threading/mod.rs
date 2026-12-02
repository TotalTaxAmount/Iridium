use std::sync::{
  atomic::{AtomicBool, Ordering},
  Arc,
};
use std::time::{Duration, Instant};

use crate::{
  engine::engine::{Engine, SearchResult},
  movegen::movegen::MoveGen,
  structs::Board,
};

pub struct ThreadPool {
  pub limit: u8,
}

impl ThreadPool {
  pub fn new(thread_limit: u8) -> Self {
    let cores = std::thread::available_parallelism()
      .map(|n| n.get())
      .unwrap_or(1);

    Self {
      limit: (thread_limit as usize).min(cores).max(1) as u8,
    }
  }

  pub fn search(
    &mut self, board: Board, history: Vec<u64>, max_depth: u8, budget: Option<Duration>,
    stop: Option<Arc<AtomicBool>>,
  ) -> Option<SearchResult> {
    self.search_with_progress(board, history, max_depth, budget, stop, |_| {})
  }

  pub fn search_with_progress<F>(
    &mut self, board: Board, history: Vec<u64>, max_depth: u8, budget: Option<Duration>,
    stop: Option<Arc<AtomicBool>>, mut report: F,
  ) -> Option<SearchResult>
  where
    F: FnMut(&SearchResult),
  {
    let moves = MoveGen::gen_moves(board, board.turn, true);

    if moves.is_empty() {
      return None;
    }

    let num_threads = (self.limit as usize).min(moves.len()).max(1);
    let chunk_size = moves.len().div_ceil(num_threads);

    // Engines live across iterations so the transposition table and previous
    // results carry over between depths.
    let mut engines: Vec<Engine> = (0..num_threads)
      .map(|_| {
        let mut engine = Engine::new();
        engine.set_history(history.clone());
        engine
      })
      .collect();

    let start = Instant::now();
    let mut best: Option<SearchResult> = None;

    for depth in 1..=max_depth.max(1) {
      let deadline = budget.map(|budget| start + budget);

      let results: Option<Vec<SearchResult>> = std::thread::scope(|scope| {
        let handles: Vec<_> = moves
          .chunks(chunk_size)
          .zip(engines.iter_mut())
          .map(|(chunk, engine)| {
            let chunk = chunk.to_vec();
            engine.set_deadline(deadline);
            engine.set_stop(stop.clone());

            scope.spawn(move || engine.search_chunk(board, &chunk, depth, deadline))
          })
          .collect();

        handles
          .into_iter()
          .map(|handle| handle.join().ok().flatten())
          .collect::<Option<Vec<_>>>()
      });

      let Some(results) = results else {
        break;
      };

      if let Some(best_of_depth) = results
        .into_iter()
        .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap())
      {
        report(&best_of_depth);
        best = Some(best_of_depth);
      }

      if stop
        .as_ref()
        .is_some_and(|stop| stop.load(Ordering::Relaxed))
      {
        break;
      }

      if let Some(budget) = budget {
        // Stop before starting an iteration that will not finish in time.
        if start.elapsed() * 2 >= budget {
          break;
        }
      }
    }

    best
  }
}
