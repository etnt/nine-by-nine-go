use go9x9::*;
fn main() {
    let t0 = std::time::Instant::now();
    go_reset(0);
    let mut n = 0;
    while go_game_over() == 0 {
        go_genmove(100, 42 + n);
        n += 1;
        if n > 400 {
            break;
        }
    }
    let dt = t0.elapsed();
    println!("self-play: {n} moves, winner={} margin_x2={} over={} in {:.2?} ({:.1} us/move at 100 sims)",
        go_winner(), go_margin_x2(), go_game_over(), dt, dt.as_micros() as f64 / n as f64);
    go_reset(0);
    let t1 = std::time::Instant::now();
    let m = go_genmove(1000, 7);
    println!("genmove 1000 sims: move {m} in {:?}", t1.elapsed());
}
