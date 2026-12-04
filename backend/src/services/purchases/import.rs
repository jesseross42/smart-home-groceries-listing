//! Importing a store's own order history (issue #78).
//!
//! The household's logged-in store tab reads its finished orders and sends
//! them here. Each order becomes a shop (`source = store_order`) with one
//! purchase per product, at the prices the store charged.
//!
//! An order is never counted twice:
//!
//! * **Imported before** — `(store, store_order_id)` is unique, so a second
//!   import of the same order changes nothing.
//! * **Saved by a trolley fill** — the app saves a shop when the trolley is
//!   filled, before the order exists. When an imported order was placed up
//!   to [`MATCH_DAYS`] days after such a shop at the same store, and at
//!   least half of the order's products are in it, the order *is* that shop:
//!   the shop takes the order's id and nothing is added. The shop keeps the
//!   prices saved at fill time.
//!
//! A purchase of an imported order has no list item: its `item_name` is the
//! product's name. Undo deletes an imported order like any other; importing
//! again brings it back.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use sqlx::PgPool;

use super::import_repository::{self as orders, NewStoreOrder};
use super::repository::{self, NewPurchase};
use super::{fee, log, products};
use crate::error::ApiError;
use crate::models::db::GroceryItemStatus;
use crate::services::grocery::repository::normalise;
use crate::services::stores::Store;

/// How long after a trolley fill its order may have been placed.
pub const MATCH_DAYS: i64 = 7;
/// Who an imported order is recorded by: no household member sent it.
pub const RECORDED_BY: &str = "store order history";
/// The longest `purchases.item_name`.
const MAX_ITEM_NAME: usize = 200;

/// One finished order from a store's order history.
#[derive(Debug, Clone)]
pub struct StoreOrder {
    /// The store's own order id.
    pub order_id: String,
    pub placed_at: DateTime<Utc>,
    /// Every fee on the order: delivery, bags, service.
    pub fees: Decimal,
    pub lines: Vec<StoreOrderLine>,
}

/// One product of a [`StoreOrder`].
#[derive(Debug, Clone)]
pub struct StoreOrderLine {
    pub product_id: String,
    pub product_name: String,
    pub brand: Option<String>,
    pub package_size: Option<String>,
    pub quantity: i32,
    /// What `quantity` cost, deals applied.
    pub total_price: Decimal,
    /// The store's price for one before any deal.
    pub shelf_price: Option<Decimal>,
}

/// What an import changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Imported {
    /// Orders saved as new shops.
    pub imported: usize,
    /// Orders imported before.
    pub already_saved: usize,
    /// Orders that are a shop a trolley fill saved already.
    pub matched: usize,
}

/// What became of one order.
enum Outcome {
    Imported,
    AlreadySaved,
    Matched,
}

/// Saves each of `orders` at `store` that is not saved yet.
pub async fn import(
    pool: &PgPool,
    store: Store,
    orders: &[StoreOrder],
) -> Result<Imported, ApiError> {
    let mut result = Imported::default();
    for order in orders {
        match import_one(pool, store, order).await? {
            Outcome::Imported => result.imported += 1,
            Outcome::AlreadySaved => result.already_saved += 1,
            Outcome::Matched => result.matched += 1,
        }
    }
    log::orders_imported(store, &result);
    Ok(result)
}

/// Saves one order, in one transaction.
async fn import_one(pool: &PgPool, store: Store, order: &StoreOrder) -> Result<Outcome, ApiError> {
    let mut tx = pool.begin().await?;
    if orders::is_saved(&mut *tx, store, &order.order_id).await? {
        return Ok(Outcome::AlreadySaved);
    }
    let product_ids = distinct_products(order);
    let fill = orders::matching_trolley_fill(
        &mut *tx,
        store,
        order.placed_at - Duration::days(MATCH_DAYS),
        order.placed_at,
        &product_ids,
        needed_in_common(product_ids.len()),
    )
    .await?;
    if let Some(fill) = fill {
        orders::link(&mut *tx, fill, &order.order_id).await?;
        tx.commit().await?;
        return Ok(Outcome::Matched);
    }

    let totals: Vec<Decimal> = order.lines.iter().map(|line| line.total_price).collect();
    let shares = fee::split(order.fees, &totals);
    let new_order = NewStoreOrder {
        store,
        store_order_id: &order.order_id,
        items_total: totals.iter().sum(),
        fees: order.fees,
        recorded_by: RECORDED_BY,
        bought_at: order.placed_at,
    };
    let Some(saved) = orders::insert(&mut *tx, &new_order).await? else {
        return Ok(Outcome::AlreadySaved);
    };
    for (line, share) in order.lines.iter().zip(shares) {
        let item_name = item_name(&line.product_name);
        let item_key = normalise(&item_name);
        let purchase = NewPurchase {
            grocery_item_id: None,
            item_name: &item_name,
            item_key: &item_key,
            item_status_before: GroceryItemStatus::Active,
            store,
            product_id: &line.product_id,
            product_name: &line.product_name,
            brand: line.brand.as_deref(),
            package_size: line.package_size.as_deref(),
            quantity: line.quantity,
            unit_price: unit_price(line),
            shelf_price: line.shelf_price,
            total_price: line.total_price,
            delivery_fee_share: share,
            store_category: None,
        };
        products::keep(&mut tx, &purchase, saved.bought_at).await?;
        repository::insert_purchase(&mut *tx, &saved, &purchase).await?;
    }
    tx.commit().await?;
    Ok(Outcome::Imported)
}

/// Each product of the order, once.
fn distinct_products(order: &StoreOrder) -> Vec<String> {
    let ids: HashSet<&str> = order.lines.iter().map(|l| l.product_id.as_str()).collect();
    ids.into_iter().map(str::to_string).collect()
}

/// How many of an order's `products` a trolley fill must hold to be that
/// order: half of them, rounded up.
fn needed_in_common(products: usize) -> i64 {
    i64::try_from(products.div_ceil(2))
        .unwrap_or(i64::MAX)
        .max(1)
}

/// What one cost: the line's total over its quantity.
fn unit_price(line: &StoreOrderLine) -> Decimal {
    (line.total_price / Decimal::from(line.quantity.max(1))).round_dp(4)
}

/// The product's name as a list item's name: trimmed, at most 200 characters.
fn item_name(product_name: &str) -> String {
    product_name.trim().chars().take(MAX_ITEM_NAME).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn line(quantity: i32, total: Decimal) -> StoreOrderLine {
        StoreOrderLine {
            product_id: "1".into(),
            product_name: "Popcorn".into(),
            brand: None,
            package_size: None,
            quantity,
            total_price: total,
            shelf_price: None,
        }
    }

    #[test]
    fn the_unit_price_is_the_total_over_the_quantity() {
        assert_eq!(unit_price(&line(2, dec!(7))), dec!(3.5));
        assert_eq!(unit_price(&line(3, dec!(10))), dec!(3.3333));
    }

    #[test]
    fn half_the_products_rounded_up_must_be_shared() {
        assert_eq!(needed_in_common(1), 1);
        assert_eq!(needed_in_common(4), 2);
        assert_eq!(needed_in_common(5), 3);
    }

    #[test]
    fn a_long_product_name_is_cut_to_an_item_name() {
        assert_eq!(item_name("  Milk  "), "Milk");
        assert_eq!(item_name(&"a".repeat(300)).chars().count(), 200);
    }
}
