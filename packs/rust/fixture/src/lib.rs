//! A shop: its orders and what they cost.

pub mod order;
pub mod prelude;
pub mod shapes;
pub mod store;

pub use order::*;

static mut ORDERS: u32 = 0;

/// What an order costs, in cents.
#[derive(Debug, Clone, Copy)]
pub struct Cents(pub u64);

pub struct Receipt {
    pub total: Cents,
}

pub struct OrderManager;

pub fn get_total(receipt: &Receipt) -> Cents {
    receipt.total
}

pub fn total(receipt: &Receipt) -> Cents {
    receipt.total
}

pub fn name_of(name: &String, lines: &Vec<u64>) -> usize {
    name.len() + lines.len()
}

pub fn print(receipt: &Receipt, verbose: bool) -> Result<(), String> {
    if verbose {
        println!("{}", receipt.total.0);
    }
    Err("not printed".to_owned())
}

pub fn parse(text: &str) -> Result<u64, ()> {
    text.parse().map_err(|_| ())
}

pub fn count() -> u32 {
    // SAFETY: no thread but this one reads ORDERS.
    unsafe { ORDERS }
}

pub fn bump() {
    unsafe {
        ORDERS += 1;
    }
}

pub fn first(lines: &[u64]) -> u64 {
    let first = lines.first().unwrap();
    let second = lines.get(1).expect("an order has two lines");
    first + second
}

pub fn refund(_receipt: &Receipt) {
    todo!()
}

pub fn wait() {
    std::thread::sleep(std::time::Duration::from_millis(10));
}

pub fn leak(receipt: Receipt) -> &'static Receipt {
    let receipt = Box::leak(Box::new(receipt));
    std::mem::forget(Cents(0));
    receipt
}

pub fn stop() {
    std::process::exit(1);
}

pub fn fail() {
    panic!("the shop is closed");
}

pub fn debug(cents: Cents) -> Cents {
    dbg!(cents)
}

#[allow(dead_code)]
fn unused() {}

#[expect(dead_code, reason = "kept for the next release")]
fn kept() {}

pub fn kind(cents: u64) -> &'static str {
    match cents {
        0 => "free",
        _ => "paid",
    }
}

pub fn is_east(direction: std::cmp::Ordering) -> bool {
    match direction {
        std::cmp::Ordering::Greater => true,
        _ => false,
    }
}

pub fn nested(a: Option<u64>, b: Option<u64>) -> u64 {
    if let Some(a) = a {
        if let Some(b) = b {
            return a + b;
        }
    }
    if let Some(a) = a
        && let Some(b) = b
    {
        return a * b;
    }
    0
}

pub fn local() -> usize {
    use std::collections::HashMap;
    HashMap::<u8, u8>::new().len()
}

pub fn by_ref(pair: (u64, u64)) -> u64 {
    let (ref a, ref b) = pair;
    a + b
}

pub fn deep(a: u64) -> u64 {
    if a > 1 {
        if a > 2 {
            if a > 3 {
                if a > 4 {
                    if a > 5 {
                        return 5;
                    }
                }
            }
        }
    }
    0
}

pub fn many(a: u64, b: u64, c: u64, d: u64, e: u64, f: u64, g: u64) -> u64 {
    a + b + c + d + e + f + g
}

trait Priced {
    fn price(&self) -> Cents;
}

impl Priced for Receipt {
    fn price(&self) -> Cents {
        self.total
    }
}

pub fn price_of(receipt: &Receipt) -> Cents {
    total(receipt)
}

pub fn defaults() -> Options {
    Options {
        fast: true,
        ..Default::default()
    }
}

#[derive(Debug, Default)]
pub struct Options {
    pub fast: bool,
    pub slow: bool,
}

pub fn fast(options: &Options) -> bool {
    let Options { fast, .. } = options;
    *fast
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test1() {
        assert_eq!(total(&Receipt { total: Cents(1) }).0, 1);
    }

    #[test]
    #[ignore]
    fn totals_add_their_lines() {
        let lines = [1, 2];
        assert_eq!(first(&lines), 3);
        let _ = lines.first().unwrap();
    }
}
