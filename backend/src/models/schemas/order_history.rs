//! Bodies for `POST /api/store-tab/order-history`: orders read from a store's
//! own order history in the household's logged-in tab. Money is a decimal
//! string, as everywhere else.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use validator::{Validate, ValidationError};

use super::{MAX_PRODUCT_ID_LEN, MAX_SECRET_LEN};
use crate::services::purchases::import::{Imported, StoreOrder, StoreOrderLine};
use crate::services::stores::Store;

/// Most orders one request may carry.
pub const MAX_IMPORT_ORDERS: u64 = 50;
/// Most products one order may hold.
pub const MAX_ORDER_LINES: u64 = 500;
/// The most one order line, or an order's fees, may cost.
const MAX_AMOUNT: Decimal = Decimal::from_parts(100_000, 0, 0, false, 0);

/// The store tab's report of past orders.
#[derive(Debug, Deserialize, Validate)]
pub struct OrderHistoryReport {
    #[validate(length(max = MAX_SECRET_LEN))]
    pub secret: String,
    pub store: Store,
    #[validate(length(min = 1, max = MAX_IMPORT_ORDERS), nested)]
    pub orders: Vec<ReportedOrder>,
}

/// One finished order, as the store shows it.
#[derive(Debug, Serialize, Deserialize, Validate)]
pub struct ReportedOrder {
    /// The store's own order id.
    #[validate(length(min = 1, max = 100))]
    pub order_id: String,
    pub placed_at: DateTime<Utc>,
    /// Every fee on the order: delivery, bags, service.
    #[validate(custom(function = "amount"))]
    pub fees: Decimal,
    #[validate(length(min = 1, max = MAX_ORDER_LINES), nested)]
    pub lines: Vec<ReportedOrderLine>,
}

/// One product of an order.
#[derive(Debug, Serialize, Deserialize, Validate)]
pub struct ReportedOrderLine {
    #[validate(length(min = 1, max = MAX_PRODUCT_ID_LEN))]
    pub product_id: String,
    #[validate(length(min = 1, max = 300))]
    pub product_name: String,
    #[validate(length(max = 200))]
    pub brand: Option<String>,
    #[validate(length(max = 100))]
    pub package_size: Option<String>,
    #[validate(range(min = 1, max = 999))]
    pub quantity: i32,
    /// What `quantity` cost, deals applied.
    #[validate(custom(function = "amount"))]
    pub total_price: Decimal,
    /// The store's price for one before any deal, when it showed one.
    #[validate(custom(function = "amount"))]
    pub shelf_price: Option<Decimal>,
}

/// An amount of money: not negative, and not absurd.
fn amount(value: &Decimal) -> Result<(), ValidationError> {
    if value.is_sign_negative() || *value > MAX_AMOUNT {
        return Err(ValidationError::new("invalid_amount"));
    }
    Ok(())
}

impl From<ReportedOrder> for StoreOrder {
    fn from(order: ReportedOrder) -> Self {
        Self {
            order_id: order.order_id,
            placed_at: order.placed_at,
            fees: order.fees,
            lines: order.lines.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<ReportedOrderLine> for StoreOrderLine {
    fn from(line: ReportedOrderLine) -> Self {
        Self {
            product_id: line.product_id,
            product_name: line.product_name,
            brand: line.brand.filter(|brand| !brand.trim().is_empty()),
            package_size: line.package_size.filter(|size| !size.trim().is_empty()),
            quantity: line.quantity,
            total_price: line.total_price,
            shelf_price: line.shelf_price,
        }
    }
}

/// What one report changed.
#[derive(Debug, Serialize)]
pub struct OrderHistoryResponse {
    /// Orders saved as new shops.
    pub imported: usize,
    /// Orders that were imported before.
    pub already_saved: usize,
    /// Orders that are a shop the trolley fill saved already.
    pub matched: usize,
}

impl From<Imported> for OrderHistoryResponse {
    fn from(result: Imported) -> Self {
        Self {
            imported: result.imported,
            already_saved: result.already_saved,
            matched: result.matched,
        }
    }
}
