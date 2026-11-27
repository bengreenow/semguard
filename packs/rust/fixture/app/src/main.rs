fn main() -> anyhow::Result<()> {
    println!("{}", shop::total(&shop::Receipt { total: shop::Cents(3) }).0);
    std::process::exit(0);
}
