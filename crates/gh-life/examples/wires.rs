//! List wires whose simulated value is wrong. usage: wires <netlist-src> <bits>
use gh_life::compile;
use gh_netlist::Netlist;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = Netlist::parse(&a[0].replace("\\n", "\n")).unwrap();
    let c = compile(&n).unwrap();
    let bits: Vec<bool> = a[1].chars().map(|ch| ch == '1').collect();
    println!("{} wires", c.wires.len());
    for (w, got) in c.wrong_wires(&bits) {
        println!("WRONG: saw {got} at {:?} for {:?}", w.rect, w.expr);
    }
}
