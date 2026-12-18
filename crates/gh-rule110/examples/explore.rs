//! Print parsed rows of the reference construction around the centre.
//! usage: cargo run --release --example explore -- <gens> <every> <left> <right>
use gh_rule110::{catalog::Catalog, reference, Universe};

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (gens, every, left, right) = (a[0] as u64, a[1] as u64, a[2] as usize, a[3] as usize);
    let p = reference::pattern();
    let cat = Catalog::standard();
    let mut u = Universe::new(&p, gens, left, right);
    println!("centre {} cells, left period {}, right period {}", p.center.len(), p.left.len(), p.right.len());
    loop {
        if u.generation % every == 0 {
            let row = u.exact_cells();
            let toks = cat.parse(&row);
            println!("t={:6} {}", u.generation, cat.describe(&row, &toks));
        }
        if u.generation == gens { break; }
        u.step();
    }
}
