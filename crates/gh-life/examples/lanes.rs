use gh_life::{gadgets, Grid, Orient};
fn main() {
    for (name, o) in [("SE", Orient::IDENTITY), ("SW", Orient::FLIP_X)] {
        let mut g = Grid::new(-200, -50, 400, 300);
        g.add(&gadgets::gosper_gun().transform(o));
        g.run(200);
        let far: Vec<_> = g.cells().0.into_iter().filter(|&(_, y)| y > 30).collect();
        let diag: Vec<i64> = far.iter().map(|&(x, y)| if name == "SE" { x - y } else { x + y }).collect();
        println!("{name}: lane coordinate range {:?}..{:?}; sample {:?}", diag.iter().min(), diag.iter().max(), &far[..10]);
    }
}
