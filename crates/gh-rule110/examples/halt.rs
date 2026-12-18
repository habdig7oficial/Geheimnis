//! Compile a cyclic tag system and look for Cook's halting signature.
//! usage: cargo run --release --example halt -- <file.cts> <gens>
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cts = gh_cts::Cts::parse(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let gens: u64 = a[1].parse().unwrap();
    let idle = cts.max_idle_cycles(1_000_000);
    let opts = gh_rule110::Options { idle_cycles: idle, ..Default::default() };
    println!("idle cycles (first 10^6 steps): {idle}");
    let p = gh_rule110::compile(&cts, &opts).unwrap();
    println!("pattern: left {} / centre {} / right {} cells", p.left.len(), p.center.len(), p.right.len());
    let t = std::time::Instant::now();
    let h = gh_rule110::decode::find_halt(&p, gens, gens as usize);
    println!("{:?} after {:.1?}", h, t.elapsed());
}
