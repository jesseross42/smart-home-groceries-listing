//! Importing a store's order history through the real router: finished
//! orders become shops, each once, and an order that a trolley fill saved
//! already is matched to that shop instead of being counted twice.
//!
//! Line shapes follow the orders read live on 2026-12-04 (Woolworths
//! `Ordered`/`Supplied`, Coles `items`), with made-up ids.

mod common;

use axum::http::StatusCode;
use chrono::{Duration, Utc};
use common::purchases::{fill_trolley, orders_once_saved};
use common::trolley::{chosen_item, store_tab_post_from, COLES_ORIGIN, WOOLWORTHS_ORIGIN};
use common::{TestApp, TEST_STORE_TAB_SECRET};
use serde_json::{json, Value};
use sqlx::PgPool;

const IMPORT: &str = "/api/store-tab/order-history";

fn popcorn_order(order_id: &str, placed_at: &str) -> Value {
    json!({
        "order_id": order_id,
        "placed_at": placed_at,
        "fees": "10.00",
        "lines": [
            { "product_id": "377589", "product_name": "Cobs Popcorn Sea Salt Gluten Free",
              "brand": "Cobs", "package_size": "80g", "quantity": 2,
              "total_price": "7.00", "shelf_price": "3.50" },
            { "product_id": "32731", "product_name": "Coca-Cola Classic Soft Drink Bottle",
              "brand": "Coca-Cola", "package_size": "1.25L", "quantity": 1,
              "total_price": "2.25", "shelf_price": "4.50" }
        ]
    })
}

async fn import(app: &TestApp, origin: &str, store: &str, orders: Value) -> (StatusCode, Value) {
    let body = json!({ "secret": TEST_STORE_TAB_SECRET, "store": store, "orders": orders });
    let (status, answer, _) = store_tab_post_from(app, origin, IMPORT, &body).await;
    (status, answer)
}

async fn saved_orders(app: &TestApp) -> Vec<Value> {
    let (_, body) = app.get("/api/purchase-orders").await;
    body.as_array().unwrap().clone()
}

#[sqlx::test]
async fn a_finished_order_is_saved_as_a_shop_with_its_prices(pool: PgPool) {
    let app = TestApp::new(pool);

    let (status, answer) = import(
        &app,
        WOOLWORTHS_ORIGIN,
        "woolworths",
        json!([popcorn_order("324541218", "2026-09-03T03:25:29Z")]),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        answer,
        json!({ "imported": 1, "already_saved": 0, "matched": 0 })
    );
    let orders = saved_orders(&app).await;
    assert_eq!(orders.len(), 1);
    let order = &orders[0];
    assert_eq!(order["source"], "store_order");
    assert_eq!(order["store_order_id"], "324541218");
    assert_eq!(order["trolley_handoff_id"], Value::Null);
    assert_eq!(order["bought_at"], "2026-09-03T03:25:29Z");
    assert_eq!(order["items_total"], "9.25");
    assert_eq!(order["delivery_fee"], "10.00");
    assert_eq!(order["total"], "19.25");
    assert_eq!(order["products"], 2);

    let (status, history) = app
        .post_json(
            "/api/purchase-history/products",
            &json!({ "products": [{ "store": "woolworths", "product_id": "377589" }] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{history}");
    assert_eq!(history[0]["times_bought"], 1);
    assert_eq!(history[0]["purchases"][0]["quantity"], 2);
    assert_eq!(history[0]["purchases"][0]["unit_price"], "3.50");
    assert_eq!(history[0]["purchases"][0]["total_price"], "7.00");
}

#[sqlx::test]
async fn importing_the_same_order_again_changes_nothing(pool: PgPool) {
    let app = TestApp::new(pool);
    let orders = json!([
        popcorn_order("324541218", "2026-09-03T03:25:29Z"),
        popcorn_order("321858752", "2026-08-24T10:14:26Z")
    ]);
    import(&app, WOOLWORTHS_ORIGIN, "woolworths", orders.clone()).await;

    let (status, answer) = import(&app, WOOLWORTHS_ORIGIN, "woolworths", orders).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        answer,
        json!({ "imported": 0, "already_saved": 2, "matched": 0 })
    );
    assert_eq!(saved_orders(&app).await.len(), 2);
}

#[sqlx::test]
async fn the_same_order_id_at_another_store_is_another_order(pool: PgPool) {
    let app = TestApp::new(pool);
    let order = json!([popcorn_order("123456789", "2026-11-25T08:52:46Z")]);
    import(&app, WOOLWORTHS_ORIGIN, "woolworths", order.clone()).await;

    let (_, answer) = import(&app, COLES_ORIGIN, "coles", order).await;

    assert_eq!(answer["imported"], 1);
    assert_eq!(saved_orders(&app).await.len(), 2);
}

#[sqlx::test]
async fn an_order_a_trolley_fill_saved_is_matched_not_counted_twice(pool: PgPool) {
    let app = TestApp::new(pool);
    chosen_item(&app, "milk", 2, "woolworths", "w-milk-2l").await;
    fill_trolley(
        &app,
        json!([{ "product_id": "w-milk-2l", "outcome": "added" }]),
        "15",
    )
    .await;
    orders_once_saved(&app, 1).await;
    let placed = (Utc::now() + Duration::hours(1)).to_rfc3339();
    let order = json!([{
        "order_id": "900000001", "placed_at": placed, "fees": "15.00",
        "lines": [{ "product_id": "w-milk-2l", "product_name": "Full Cream Milk 2L",
                    "quantity": 2, "total_price": "6.20" }]
    }]);

    let (status, answer) = import(&app, WOOLWORTHS_ORIGIN, "woolworths", order.clone()).await;

    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        answer,
        json!({ "imported": 0, "already_saved": 0, "matched": 1 })
    );
    let orders = saved_orders(&app).await;
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0]["source"], "trolley_fill");
    assert_eq!(orders[0]["store_order_id"], "900000001");
    // A second import now finds the order by its id.
    let (_, again) = import(&app, WOOLWORTHS_ORIGIN, "woolworths", order).await;
    assert_eq!(
        again,
        json!({ "imported": 0, "already_saved": 1, "matched": 0 })
    );
}

#[sqlx::test]
async fn an_order_with_other_products_or_from_long_after_is_not_matched(pool: PgPool) {
    let app = TestApp::new(pool);
    chosen_item(&app, "milk", 2, "woolworths", "w-milk-2l").await;
    fill_trolley(
        &app,
        json!([{ "product_id": "w-milk-2l", "outcome": "added" }]),
        "0",
    )
    .await;
    orders_once_saved(&app, 1).await;
    let soon = (Utc::now() + Duration::hours(1)).to_rfc3339();
    let much_later = (Utc::now() + Duration::days(30)).to_rfc3339();
    let milk = json!([{ "product_id": "w-milk-2l", "product_name": "Full Cream Milk 2L",
                        "quantity": 2, "total_price": "6.20" }]);

    let (_, answer) = import(
        &app,
        WOOLWORTHS_ORIGIN,
        "woolworths",
        json!([
            popcorn_order("900000002", &soon),
            { "order_id": "900000003", "placed_at": much_later, "fees": "0", "lines": milk }
        ]),
    )
    .await;

    assert_eq!(
        answer,
        json!({ "imported": 2, "already_saved": 0, "matched": 0 })
    );
    assert_eq!(saved_orders(&app).await.len(), 3);
}

#[sqlx::test]
async fn undo_forgets_an_imported_order(pool: PgPool) {
    let app = TestApp::new(pool);
    import(
        &app,
        COLES_ORIGIN,
        "coles",
        json!([popcorn_order("123456789", "2026-11-25T08:52:46Z")]),
    )
    .await;
    let id = saved_orders(&app).await[0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let (status, body) = app.delete(&format!("/api/purchase-orders/{id}")).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["items_restored"], 0);
    assert!(saved_orders(&app).await.is_empty());
}

#[sqlx::test]
async fn a_report_needs_the_secret_and_its_own_store_tab(pool: PgPool) {
    let app = TestApp::new(pool);
    let orders = json!([popcorn_order("324541218", "2026-09-03T03:25:29Z")]);

    let wrong_secret = json!({ "secret": "nope", "store": "woolworths", "orders": orders });
    let (status, _, _) = store_tab_post_from(&app, WOOLWORTHS_ORIGIN, IMPORT, &wrong_secret).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = import(&app, COLES_ORIGIN, "woolworths", orders).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(saved_orders(&app).await.is_empty());
}

#[sqlx::test]
async fn a_report_that_makes_no_sense_is_refused(pool: PgPool) {
    let app = TestApp::new(pool);
    let mut negative = popcorn_order("1", "2026-09-03T03:25:29Z");
    negative["lines"][0]["total_price"] = json!("-1");
    let mut no_quantity = popcorn_order("2", "2026-09-03T03:25:29Z");
    no_quantity["lines"][0]["quantity"] = json!(0);
    let mut no_lines = popcorn_order("3", "2026-09-03T03:25:29Z");
    no_lines["lines"] = json!([]);

    for orders in [
        json!([]),
        json!([negative]),
        json!([no_quantity]),
        json!([no_lines]),
    ] {
        let (status, body) = import(&app, WOOLWORTHS_ORIGIN, "woolworths", orders).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert!(saved_orders(&app).await.is_empty());
}
