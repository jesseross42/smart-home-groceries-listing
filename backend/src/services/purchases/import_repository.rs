//! The SQL of the order-history import: finding an order saved already, the
//! trolley fill an order came from, and writing an imported order.
//!
//! Every statement is a literal `&'static str` with bind parameters.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::PgExecutor;
use uuid::Uuid;

use super::repository::order_columns;
use crate::error::ApiError;
use crate::models::db::PurchaseOrder;
use crate::services::stores::Store;

/// The columns an imported order writes.
#[derive(Debug)]
pub struct NewStoreOrder<'a> {
    pub store: Store,
    pub store_order_id: &'a str,
    pub items_total: Decimal,
    pub fees: Decimal,
    pub recorded_by: &'a str,
    pub bought_at: DateTime<Utc>,
}

/// Whether the store's order is saved already, imported or matched.
pub async fn is_saved<'e, E>(
    executor: E,
    store: Store,
    store_order_id: &str,
) -> Result<bool, ApiError>
where
    E: PgExecutor<'e>,
{
    Ok(sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (
             SELECT 1 FROM purchase_orders WHERE store = $1 AND store_order_id = $2)",
    )
    .bind(store)
    .bind(store_order_id)
    .fetch_one(executor)
    .await?)
}

/// The trolley fill a store order came from, locked: the newest shop at
/// `store` with no store order yet, saved between `earliest` and `latest`,
/// that holds at least `needed` of `product_ids`.
pub async fn matching_trolley_fill<'e, E>(
    executor: E,
    store: Store,
    earliest: DateTime<Utc>,
    latest: DateTime<Utc>,
    product_ids: &[String],
    needed: i64,
) -> Result<Option<Uuid>, ApiError>
where
    E: PgExecutor<'e>,
{
    Ok(sqlx::query_scalar::<_, Uuid>(
        "SELECT o.id FROM purchase_orders o
         WHERE o.store = $1
           AND o.source = 'trolley_fill'
           AND o.store_order_id IS NULL
           AND o.bought_at BETWEEN $2 AND $3
           AND (SELECT count(DISTINCT p.product_id) FROM purchases p
                WHERE p.order_id = o.id AND p.product_id = ANY($4)) >= $5
         ORDER BY o.bought_at DESC, o.id
         LIMIT 1
         FOR UPDATE OF o",
    )
    .bind(store)
    .bind(earliest)
    .bind(latest)
    .bind(product_ids)
    .bind(needed)
    .fetch_optional(executor)
    .await?)
}

/// Marks a saved shop as the store's order `store_order_id`.
pub async fn link<'e, E>(executor: E, id: Uuid, store_order_id: &str) -> Result<(), ApiError>
where
    E: PgExecutor<'e>,
{
    sqlx::query("UPDATE purchase_orders SET store_order_id = $2 WHERE id = $1")
        .bind(id)
        .bind(store_order_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// Saves an imported order. `None` when another request saved it first.
pub async fn insert<'e, E>(
    executor: E,
    new: &NewStoreOrder<'_>,
) -> Result<Option<PurchaseOrder>, ApiError>
where
    E: PgExecutor<'e>,
{
    Ok(sqlx::query_as::<_, PurchaseOrder>(concat!(
        "INSERT INTO purchase_orders
             (id, store, items_total, delivery_fee, recorded_by, source,
              store_order_id, bought_at)
         VALUES ($1, $2, $3, $4, $5, 'store_order', $6, $7)
         ON CONFLICT (store, store_order_id) WHERE store_order_id IS NOT NULL DO NOTHING
         RETURNING ",
        order_columns!()
    ))
    .bind(Uuid::new_v4())
    .bind(new.store)
    .bind(new.items_total)
    .bind(new.fees)
    .bind(new.recorded_by)
    .bind(new.store_order_id)
    .bind(new.bought_at)
    .fetch_optional(executor)
    .await?)
}
