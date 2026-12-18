//! Regression tests for the published construction (Martinez et al. 2003).
use gh_rule110::catalog::Catalog;
use gh_rule110::{reference, Universe};

#[test]
fn initial_tape_is_1ele_c2() {
    let p = reference::pattern();
    let cat = Catalog::standard();
    let s = cat.describe(&p.center, &cat.parse(&p.center));
    assert!(
        s.starts_with("172e C2(A,f1_1) 2e C2(A,f1_1) 2e C2(A,f1_1) 1e C2(B,f2_1)"),
        "unexpected centre: {s}"
    );
}

#[test]
fn layout_sizes_match_the_published_file() {
    let p = reference::pattern();
    assert_eq!(p.left.len(), 25096); // three 4_A4 packages plus their ether
    assert_eq!(reference::block("right_unit").len(), 5864);
    assert_eq!(reference::block("center").len(), 170);
}

/// The construction stays organised: after 100k generations most of a wide
/// window is still plain ether (no chaotic blow-up), and something is still
/// happening near the tape.
#[test]
fn stays_organised_for_100k_generations() {
    let p = reference::pattern();
    let mut u = Universe::new(&p, 100_000, 40_000, 20_000);
    u.run(100_000);
    let row = u.exact_cells();
    let chunks: Vec<bool> = row
        .chunks(500)
        .filter(|c| c.len() > 14)
        .map(|c| (0..c.len() - 14).all(|i| c[i] == c[i + 14]))
        .collect();
    let ether = chunks.iter().filter(|&&e| e).count() as f64 / chunks.len() as f64;
    assert!(ether > 0.5, "only {:.0}% of the window is ether", ether * 100.0);
    assert!(ether < 1.0, "nothing is happening any more");
}
