//! Print mismatching rows of a netlist's truth table (Life vs interpreter).
use gh_life::compile;
use gh_netlist::Netlist;
fn main() {
    for src in std::env::args().skip(1) {
        let n = Netlist::parse(&src.replace("\\n", "\n")).unwrap();
        let c = compile(&n).unwrap();
        let k = n.inputs.len();
        let mut bad = vec![];
        for i in 0..1u32 << k {
            let bits: Vec<bool> = (0..k).map(|j| i >> j & 1 == 1).collect();
            let (got, want) = (c.run(&bits), n.eval(&bits).unwrap());
            if got != want { bad.push(format!("{bits:?}: life {got:?} want {want:?}")); }
        }
        println!("{:40} {}", src, if bad.is_empty() { "OK".to_string() } else { bad.join("; ") });
    }
}
