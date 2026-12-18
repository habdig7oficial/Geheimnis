//! Track stationary C2 groups (tape symbols) in the reference construction.
//! usage: cargo run --release --example tape -- <gens> <every> <left> <right>
use gh_rule110::{catalog::{Catalog, TokenKind}, reference, Universe};

fn main() {
    let a: Vec<i64> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let (gens, every, left, right) = (a[0] as u64, a[1] as u64, a[2] as usize, a[3] as usize);
    let p = reference::pattern();
    let cat = Catalog::standard();
    let mut u = Universe::new(&p, gens, left, right);
    loop {
        if u.generation % every == 0 {
            let row = u.exact_cells();
            let base = u.exact_range().start as isize - u.origin as isize;
            let toks = cat.parse(&row);
            let c2: Vec<isize> = toks.iter().filter(|t| matches!(t.kind, TokenKind::Glider(i) if cat.gliders[i].family()=="C2"))
                .map(|t| t.start as isize + base).collect();
            let mut groups: Vec<Vec<isize>> = vec![];
            for x in c2 {
                match groups.last_mut() { Some(g) if x - g[g.len()-1] < 80 => g.push(x), _ => groups.push(vec![x]) }
            }
            let s: Vec<String> = groups.iter().map(|g| format!("{}:{:?}", g[0], g.windows(2).map(|w| w[1]-w[0]).collect::<Vec<_>>())).collect();
            println!("t={:6} {}", u.generation, s.join("  "));
        }
        if u.generation == gens { break; }
        u.step();
    }
}
