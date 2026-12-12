fn main() {
    let input = std::env::args().nth(1).expect("wat path");
    let output = std::env::args().nth(2).expect("wasm path");
    std::fs::write(output, wat::parse_file(input).expect("valid component WAT")).expect("write");
}
