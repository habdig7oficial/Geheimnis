//! Development tool: find eater-1 placements that absorb an SE stream.
use gh_life::{gadgets, Cells, Grid, Orient};
fn gun(tau: u64) -> Cells {
    let mut g = Grid::around(&gadgets::gosper_gun(), 60);
    g.run(tau);
    Cells::from_iter(g.cells().0.into_iter().filter(|&(x, y)| x >= -2 && x <= 37 && y >= -2 && y <= 10))
}
fn main() {
    let mut good = vec![];
    for o in Orient::all() {
        let e = gadgets::eater1().transform(o);
        let (x0, y0, _, _) = e.bbox().unwrap();
        let e = e.translate(-x0, -y0);
        for ex in 85..115i64 {
            for ey in 85..115i64 {
                // eater near the SE lane x - y = 13 around (106, 93)
                if ((ex - ey) - 13).abs() > 8 { continue; }
                let mut ok = true;
                for tau in [0u64, 7, 13, 22] {
                    let mut c = gun(tau);
                    let placed = e.translate(ex, ey);
                    c.union_with(&placed);
                    let mut g = Grid::new(-60, -60, 320, 320);
                    g.add(&c);
                    g.run(500);
                    let mut stable = true;
                    for _ in 0..30 {
                        g.step();
                        let cells = g.cells();
                        // eater intact and nothing beyond it
                        if !placed.0.iter().all(|p| cells.0.contains(p)) && g.generation % 30 == 0 { stable = false; }
                        if cells.0.iter().any(|&(x, y)| x + y > ex + ey + 10) { stable = false; }
                        // no debris beside the lane near the eater
                        if cells.0.iter().any(|&(x, y)| (x - y - 13).abs() > 6 && !placed.0.contains(&(x, y)) && (x - ex).abs() < 20 && (y - ey).abs() < 20) { stable = false; }
                    }
                    if !stable { ok = false; break; }
                }
                if ok { good.push((o, ex, ey)); }
            }
        }
    }
    for (o, ex, ey) in &good { println!("{o:?} at ({ex},{ey}) lane offset {}", ex - ey - 13); }
}
