//! Coarse space-time map: '.' = chunk is pure ether (period 14), '#' = activity.
//! usage: cargo run --release --example map -- <gens> <every> <left> <right> <chunk> <file.cts|file.r110>
use gh_rule110::{Pattern, Universe};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| args[i].parse::<usize>().unwrap();
    let (gens, every, left, right, chunk) = (n(0) as u64, n(1) as u64, n(2), n(3), n(4));
    let src = std::fs::read_to_string(&args[5]).unwrap();
    let p = if args[5].ends_with(".cts") {
        gh_rule110::compile(&gh_cts::Cts::parse(&src).unwrap(), &Default::default()).unwrap()
    } else {
        Pattern::from_text(&src).unwrap()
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
