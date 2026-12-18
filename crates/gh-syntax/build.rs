// Regenerates the parser from src/grammar.lalrpop on every build where the grammar changed.
fn main() {
    lalrpop::process_src().expect("grammar.lalrpop failed to compile");
}
