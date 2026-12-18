//! Evolve a single catalog glider in ether and show the parse of each row.
//! usage: cargo run --example glider -- <name> <gens>
use gh_rule110::{catalog::{Catalog, ETHER}, automaton::bits_from_str, Pattern, Universe};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cat = Catalog::standard();
    let g = cat.get(&a[0]).expect("unknown glider");
    let gens: u64 = a[1].parse().unwrap();
    let e = bits_from_str(ETHER);
    let p = Pattern { left: e.clone(), center: g.bits.clone(), right: e };
    let mut u = Universe::new(&p, gens, 140, 140);
    loop {
        let row = u.exact_cells();
        println!("t={:3} {}", u.generation, cat.describe(&row, &cat.parse(&row)));
        if u.generation == gens { break; }
        u.step();
    }
}
