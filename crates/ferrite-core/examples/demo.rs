use ferrite_core::Engine;

fn main() {
    let input = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "nihao".to_owned());
    let mut engine = Engine::with_default_dictionary();

    for letter in input.chars() {
        engine.input(letter);
    }

    println!("拼音: {}", engine.composition());
    for (index, candidate) in engine.candidates().iter().enumerate() {
        println!("候选 {}: {}", index + 1, candidate.text());
    }

    match engine.select(0) {
        Some(text) => println!("提交: {text}"),
        None => println!("提交: <无候选>"),
    }
}
