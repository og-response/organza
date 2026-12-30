//! What the app knows. Nothing here has to do with a window, so it is tested by itself.

pub struct Item {
    /// Its own number, which no other item gets.
    pub id: u64,
    pub name: String,
    pub cents: u64,
}

#[derive(Default)]
pub struct Expenses {
    items: Vec<Item>,
    next_id: u64,
}

impl Expenses {
    /// Adds a line such as "Coffee 4.50". Returns false when it has no name or no amount.
    pub fn add(&mut self, line: &str) -> bool {
        let Some((name, amount)) = line.trim().rsplit_once(' ') else {
            return false;
        };
        match amount.parse::<f64>() {
            Ok(amount) if (0. ..1e9).contains(&amount) => {
                self.next_id += 1;
                self.items.push(Item {
                    id: self.next_id,
                    name: name.trim().into(),
                    cents: (amount * 100.).round() as u64,
                });
                true
            }
            _ => false,
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|item| item.id != id);
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn total(&self) -> u64 {
        self.items.iter().map(|item| item.cents).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_a_name_and_an_amount() {
        let mut e = Expenses::default();
        assert!(e.add("Train to Utrecht 18.20"));
        assert!(!e.add("Coffee"));
        assert!(!e.add("Coffee -4"));
        assert_eq!(
            (e.items().len(), e.items()[0].name.as_str(), e.total()),
            (1, "Train to Utrecht", 1820)
        );
    }
}
