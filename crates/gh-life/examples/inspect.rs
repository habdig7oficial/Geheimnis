use gh_life::{gadgets, Cells, Grid, Orient};
fn gun(o: Orient, tx: i64, ty: i64, tau: u64) -> Cells {
    let mut g = Grid::around(&gadgets::gosper_gun().transform(o), 60);
    g.run(tau);
    let c = g.cells();
    let b = gadgets::gosper_gun().transform(o).bbox().unwrap();
    Cells::from_iter(c.0.into_iter().filter(|&(x, y)| x >= b.0 - 2 && x <= b.2 + 2 && y >= b.1 - 2 && y <= b.3 + 2)).translate(tx, ty)
}
fn main() {
    for (d, tau) in [(0i64, 0u64), (0, 5), (0, 1), (1, 4)] {
        let mut cells = gun(Orient::IDENTITY, 0, 0, 0);
        let sw = gun(Orient::FLIP_X, 250 + d, 30, tau);
        cells.union_with(&sw);
        let mut g = Grid::new(-120, -60, 560, 520);
        g.add(&cells);
        g.run(900);
        let (cx, cy) = ((280 + d) / 2, (254 + d) / 2);
        let c = g.cells();
        let count = |f: &dyn Fn(i64, i64) -> bool| c.0.iter().filter(|&&(x, y)| f(x, y)).count();
        let se_up = count(&|x, y| (x - y - 13).abs() <= 5 && x + y < cx + cy - 4 && y > 15);
        let se_dn = count(&|x, y| (x - y - 13).abs() <= 5 && x + y > cx + cy + 4);
        let sw_up = count(&|x, y| (x + y - 267 - d).abs() <= 5 && y - x < cy - cx - 4 && y > 45);
        let sw_dn = count(&|x, y| (x + y - 267 - d).abs() <= 5 && y - x > cy - cx + 4);
        println!("d={d} tau={tau}: sw gun cells {}, SE up {se_up} down {se_dn}, SW up {sw_up} down {sw_dn}, total {}", sw.len(), c.len());
    }
}
