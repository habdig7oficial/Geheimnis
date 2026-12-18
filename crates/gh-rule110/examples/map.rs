//! Coarse space-time map: '.' = chunk is pure ether (period 14), '#' = activity.
//! usage: cargo run --release --example map -- <gens> <every> <left> <right> <chunk> [ref|<file.r110>]
use gh_rule110::{reference, Pattern, Universe};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| args[i].parse::<usize>().unwrap();
    let (gens, every, left, right, chunk) = (n(0) as u64, n(1) as u64, n(2), n(3), n(4));
    let p = match args.get(5).map(String::as_str) {
        None | Some("ref") => reference::pattern(),
        Some(f) => Pattern::from_text(&std::fs::read_to_string(f).unwrap()).unwrap(),
    };
    let mut u = Universe::new(&p, gens, left, right);
    println!("origin at column {}", left / chunk);
    loop {
        if u.generation % every == 0 {
            let row = u.exact_cells();
            let line: String = row.chunks(chunk).map(|c| {
                if c.len() > 14 && (0..c.len() - 14).all(|i| c[i] == c[i + 14]) { '.' } else { '#' }
            }).collect();
            println!("{:6} {}", u.generation, line);
        }
        if u.generation == gens { break; }
        u.step();
    }
}
