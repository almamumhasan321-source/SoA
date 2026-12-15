//! Prices, held locally.
//!
//! The Catalogue service owns prices and publishes changes; the order service
//! keeps the copy it needs so that a checkout never waits on the service that
//! serves the busiest pages on the site. In the prototype the copy is seeded
//! rather than subscribed to, which Section 6.3 names as a gap.

pub struct Item {
    pub sku: &'static str,
    pub description: &'static str,
    pub unit_cents: i64,
}

pub const ITEMS: &[Item] = &[
    Item { sku: "CHR-RATTAN",  description: "Rattan dining chair",            unit_cents: 18_750 },
    Item { sku: "DSK-OAK-120", description: "Oak writing desk, 120 cm",       unit_cents: 42_500 },
    Item { sku: "SOF-2ST-LIN", description: "Two-seat linen sofa",            unit_cents: 112_000 },
    Item { sku: "BKC-PINE",    description: "Pine bookcase, five shelves",    unit_cents: 9_950 },
    Item { sku: "PLT-CERAM",   description: "Glazed ceramic planter",         unit_cents: 3_450 },
    Item { sku: "FLR-LAMP-B",  description: "Brushed brass floor lamp",       unit_cents: 15_900 },
];

pub fn price(sku: &str) -> Option<i64> {
    ITEMS.iter().find(|item| item.sku == sku).map(|item| item.unit_cents)
}
