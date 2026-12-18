//! usage: debug_circuit <netlist-src-with-\n> <input bits e.g. 10> <gens>
use gh_life::compile;
use gh_netlist::Netlist;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = Netlist::parse(&a[0].replace("\\n", "\n")).unwrap();
    let c = compile(&n).unwrap();
    for p in &c.parts { println!("{p:?}"); }
    println!("probes {:?} settle {}", c.probes, c.settle);
    let bits: Vec<bool> = a[1].chars().map(|ch| ch == '1').collect();
    let mut g = c.grid(&bits);
    g.run(a[2].parse().unwrap());
    let cells = g.cells();
    let (x0, y0, x1, y1) = cells.bbox().unwrap();
    println!("bbox {:?}", (x0, y0, x1, y1));
    for y in (y0..=y1).step_by(2) {
        let row: String = (x0..=x1).step_by(2).map(|x| {
            let n = [(0,0),(1,0),(0,1),(1,1)].iter().filter(|(dx,dy)| cells.0.contains(&(x+dx, y+dy))).count();
            if n == 0 { '.' } else { '#' }
        }).collect();
        println!("{y:4} {row}");
    }
}
