//! `binary-trees` of the Computer Language Benchmarks Game, step for step as in blood-benchmarks:
//! every node, also a leaf, is an allocation of its own.
struct Node {
    left: Option<Box<Node>>,
    right: Option<Box<Node>>,
}

fn tree(depth: u64) -> Box<Node> {
    if depth == 0 {
        return Box::new(Node { left: None, right: None });
    }
    Box::new(Node { left: Some(tree(depth - 1)), right: Some(tree(depth - 1)) })
}

fn check(node: &Node) -> u64 {
    match (&node.left, &node.right) {
        (Some(left), Some(right)) => 1 + check(left) + check(right),
        _ => 1,
    }
}

fn main() {
    let n: u64 = std::env::args().nth(1).map_or(16, |n| n.parse().expect("a number"));
    let (min, max) = (4, n.max(6));
    println!("stretch tree of depth {}\t check: {}", max + 1, check(&tree(max + 1)));
    let long_lived = tree(max);
    for depth in (min..=max).step_by(2) {
        let turns = 1u64 << (max - depth + min);
        let sum: u64 = (0..turns).map(|_| check(&tree(depth))).sum();
        println!("{turns}\t trees of depth {depth}\t check: {sum}");
    }
    println!("long lived tree of depth {max}\t check: {}", check(&long_lived));
}
