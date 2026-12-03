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

pub fn is_west(direction: std::cmp::Ordering) -> bool {
    match direction {
        std::cmp::Ordering::Less => true,
        other => other.is_eq(),
    }
}

#[derive(Debug)]
pub struct Report {
    verbose: bool,
}

impl Report {
    /// fine: a setter's one argument is the flag it's named for.
    pub fn verbose(&mut self, yes: bool) -> &mut Self {
        self.verbose = yes;
        self
    }
}

/// fine: what makes it sound is said in the comment over the lines above it.
pub fn orders_documented() -> u32 {
    // SAFETY: ORDERS is only written before any thread starts, so a read
    // here never races with a write.
    unsafe { ORDERS }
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

#[derive(Debug, Default)]
pub struct Cart {
    items: Vec<u32>,
}

pub fn add_item(cart: &mut Cart, item: u32) {
    cart.items.push(item);
}

pub fn remove_item(cart: &mut Cart, item: u32) {
    cart.items.retain(|i| *i != item);
}

pub fn clear_items(cart: &mut Cart) {
    cart.items.clear();
}

#[derive(Debug, Default)]
pub struct Basket {
    items: Vec<u32>,
}

// fine: two functions on a type are two, not its behaviour kept apart from it.
pub fn fill(basket: &mut Basket) {
    basket.items.push(1);
}

pub fn empty(basket: &mut Basket) {
    basket.items.clear();
}

pub fn bounds(items: &[u32]) -> (u32, u32) {
    (items[0], items[items.len() - 1])
}

#[derive(Debug)]
pub struct Span(pub u32, pub u32);

/// fine: a newtype names its one part, and a closure's parameters are its own.
#[derive(Debug)]
pub struct Meters(pub f64);

pub fn apply(f: &dyn Fn(u32, u32) -> u32) -> u32 {
    f(1, 2)
}

pub fn resize(width: u32, height: u32) -> u32 {
    width * height
}

/// fine: two primitives, but not of one type.
pub fn scaled(width: u32, factor: f64) -> f64 {
    f64::from(width) * factor
}

#[derive(Debug)]
pub struct Shipment {
    pub status: String,
    /// fine: a name is any text.
    pub name: String,
}

/// fine: rustfmt put the block under its `let`, and the comment above the `let` is read
/// as clippy reads it.
pub fn orders_after_this_one() -> u32 {
    // SAFETY: ORDERS is only written before any thread starts.
    let orders =
        unsafe { ORDERS };
    orders + 1
}

/// fine: the comment is above the expression the block is part of.
pub fn orders_in_cents(cents: u32) -> u32 {
    // SAFETY: ORDERS is only written before any thread starts.
    cents.saturating_mul(
        unsafe { ORDERS },
    )
}

// fine: a `static`'s comment may be above its attributes.

// SAFETY: one isn't zero.
#[doc(hidden)]
pub static ONE: std::num::NonZeroU32 =
    unsafe { std::num::NonZeroU32::new_unchecked(1) };

pub fn orders_and_one() -> u32 {
    // SAFETY: ORDERS is only written before any thread starts.
    let orders = {
        let one = 1;
        one + unsafe { ORDERS }
    };
    orders
}

pub fn orders_fit() -> Option<()> {
    // SAFETY: ORDERS is only written before any thread starts.
    2u32.checked_mul(
        unsafe { ORDERS },
    )?;
    Some(())
}

pub fn orders_text() -> String {
    // SAFETY: ORDERS is only written before any thread starts.
    let text = format!(
        "{}",
        unsafe { ORDERS },
    );
    text
}

/// fine: a blank line between the comment and the block.
pub fn orders_spaced() -> u32 {
    // SAFETY: ORDERS is only written before any thread starts.

    unsafe { ORDERS }
}

/// fine: the comment opens the block.
pub fn orders_inside() -> u32 {
    unsafe {
        // SAFETY: ORDERS is only written before any thread starts.
        ORDERS
    }
}

pub fn orders_after() -> u32 {
    unsafe { ORDERS } // SAFETY: ORDERS is only written before any thread starts.
}

pub fn orders_without_colon() -> u32 {
    // SAFETY ORDERS is only written before any thread starts.
    unsafe { ORDERS }
}

pub fn orders_said_later() -> u32 {
    unsafe {
        // Reads them; SAFETY: ORDERS is only written before any thread starts.
        ORDERS
    }
}

/// fine: the comment is above the line the block is on.
pub fn orders_compared() -> bool {
    // SAFETY: ORDERS is only written before any thread starts.
    if unsafe { ORDERS } == 0 { true } else { false }
}

/// fine: a comment after code, on the line above, that starts with it.
pub fn orders_noted() -> u32 {
    let base = 1; // SAFETY: ORDERS is only written before any thread starts.
    unsafe { ORDERS + base }
}

pub fn orders_noted_later() -> u32 {
    let base = 1; // Adds one; SAFETY: ORDERS is only written before any thread starts.
    unsafe { ORDERS + base }
}

// SAFETY: ORDERS is only written before any thread starts.
pub fn orders_in_one_line() -> u32 { unsafe { ORDERS } }

#[derive(Debug)]
pub struct Tally {
    pub orders: u32,
}

pub fn orders_tallied() -> Tally {
    // SAFETY: ORDERS is only written before any thread starts.
    let tally = Tally {
        orders: unsafe { ORDERS },
    };
    tally
}

#[derive(Debug)]
pub struct Ledger(pub *const u32);
// SAFETY: a Ledger only reads what it points to.
unsafe impl Send for Ledger {}

struct Journal(*const u32); // SAFETY: a Journal only reads what it points to.
unsafe impl Send for Journal {}

#[derive(Debug)]
pub struct Register(pub *const u32);
/// ```
/// // SAFETY: an example, about other code.
/// ```
unsafe impl Send for Register {}

pub fn orders_assigned_below() -> u32 {
    let mut orders = 0;
    // SAFETY: ORDERS is only written before any thread starts.
    orders
        = unsafe { ORDERS };
    orders
}

pub fn ledger_in_a_function() { // SAFETY: a Local only reads what it points to.
    unsafe impl Send for Local {}
    struct Local(*const u32);
}

#[derive(Debug)]
pub struct Rate;

impl Rate { // SAFETY: a u32 is a u32.
    pub const ONE: u32 = unsafe { core::mem::transmute::<u32, u32>(1) };
}

pub trait Rated { // SAFETY: a u32 is a u32.
    const ONE: u32 = unsafe { core::mem::transmute::<u32, u32>(1) };
}

macro_rules! orders_reader {
    ($name:ident) => {
        pub fn $name() -> u32 {
            // SAFETY: ORDERS is only written before any thread starts.
            unsafe { ORDERS }
        }
    };
}

orders_reader!(orders_read_by_a_macro);

// SAFETY: only what the macro writes can say why.
macro_rules! sendable {
    ($name:ident) => {
        unsafe impl Send for $name {}
    };
}

#[derive(Debug)]
pub struct Batch(pub *const u32);
sendable!(Batch);

macro_rules! as_written {
    ($($item:item)*) => {
        $($item)*
    };
}

as_written! {
    pub fn orders_as_written() -> u32 {
        unsafe { ORDERS }
    }

    pub fn orders_as_written_explained() -> u32 {
        // SAFETY: ORDERS is only written before any thread starts.
        unsafe { ORDERS }
    }

    pub fn orders_as_written_inside() -> u32 {
        unsafe {
            // SAFETY: ORDERS is only written before any thread starts.
            ORDERS
        }
    }

    pub fn orders_as_written_in_a_statement() -> u32 {
        // SAFETY: ORDERS is only written before any thread starts.
        let orders =
            unsafe { ORDERS };
        orders
    }

    mod written;
}

// SAFETY: only what the macro writes can say why.
macro_rules! sendable_in_a_line { ($name:ident) => { unsafe impl Send for $name {} }; }

#[derive(Debug)]
pub struct Parcel(pub *const u32);
sendable_in_a_line!(Parcel);

macro_rules! reads {
    ($name:ident => $body:block) => {
        pub fn $name() -> u32 $body
    };
}

reads!(orders_through_a_macro => {
    unsafe { ORDERS }
});

reads!(orders_through_a_macro_explained => {
    // SAFETY: ORDERS is only written before any thread starts.
    unsafe { ORDERS }
});

#[derive(Debug)]
pub struct Shelf;

impl Shelf {
    as_written! {
        pub fn orders_on_the_shelf(&self) -> u32 {
            // SAFETY: ORDERS is only written before any thread starts.
            let orders =
                unsafe { ORDERS };
            orders
        }
    }
}

pub trait Stocked {
    as_written! {
        fn orders_in_stock(&self) -> u32 {
            // SAFETY: ORDERS is only written before any thread starts.
            let orders =
                unsafe { ORDERS };
            orders
        }
    }
}

mod private_internal {
    pub struct InternalOnly {
        pub count: u32,
    }

    pub fn internal_str_err(a: u64, b: u64, flag: bool) -> Result<u64, String> {
        if flag {
            Ok(a + b)
        } else {
            Err("internal".to_owned())
        }
    }
}

pub mod universal;
