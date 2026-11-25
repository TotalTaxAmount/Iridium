Iridium
---
Iridium is a chess bot written in Rust.

**Features**:
- UCI Support
- Complete legal move generation (castling, en passant, promotions), verified with perft
- Negamax alpha-beta search with quiescence, mate scores and a transposition table
- Iterative deepening with time management (`wtime`/`btime`/`movetime`/`depth`/`infinite`/`stop`)
- Evaluation: material + piece-square tables
- TODO: repetition detection, better move ordering (killers/history), tapered eval

How to run
---
Make sure you have Rust installed, then build the **release** binary:
```
$ cargo build --release
```
Add the engine to your UCI GUI and point it at:
```
/path-to-iridium/target/release/Iridium
```
Use the release build. The debug build is roughly 20x slower and will search
several plies less in the same amount of time.

Search depth and time
---
The engine honors whatever the GUI asks for in the `go` command:

| GUI setting | What Iridium does |
|---|---|
| Depth limit (cutechess "Depth", `depth=N`) | searches exactly that depth (cutechess sends `go ... depth N`) |
| `st=N` / `movetime` | uses that many milliseconds |
| Normal clock (`tc=...`) | spends about `time/moves_to_go + increment/2`, defaulting to 30 moves to go |
| Infinite (`tc=inf`) | searches until `stop` (capped at 10s per move so a game never hangs) |
| Bare `go` with no limits | 2 seconds |

To set a fixed depth you do **not** need to change the code: set the depth
limit in the cutechess GUI (or `depth=N` in cutechess-cli). If you want a
different fallback when the GUI gives no limits, edit `plan()` in
`src/main.rs`.