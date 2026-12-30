#[path = "../src/driver.rs"]
mod driver;

fn main() {
    driver::run(pages::page::open)
}
