#![forbid(unsafe_code)]

mod driver;
mod page;

fn main() {
    driver::run(page::open)
}
