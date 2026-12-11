-- Importing the stores' own order history (issue #78).
--
-- A shop can now also be learned of from the store's order history, read in
-- the household's logged-in store tab and sent to
-- `POST /api/store-tab/order-history`.
--
-- purchase_orders
--   source          adds `store_order`: an order read from the store's own
--                   order history
--   store_order_id  the store's own id for the order. Unique per store, so an
--                   order is never imported twice. Also set on a
--                   `trolley_fill` shop once the store order it became is
--                   found, so that order is not imported beside it.
--
-- A purchase of an imported order has no list item (`grocery_item_id` NULL);
-- its `item_name` is the product's name and `item_status_before` is `active`.

ALTER TABLE purchase_orders DROP CONSTRAINT purchase_orders_source_check;
ALTER TABLE purchase_orders
    ADD CONSTRAINT purchase_orders_source_check
    CHECK (source IN ('trolley_fill', 'store_order'));

ALTER TABLE purchase_orders
    ADD COLUMN store_order_id TEXT
    CHECK (store_order_id IS NULL OR char_length(store_order_id) BETWEEN 1 AND 100);

CREATE UNIQUE INDEX ux_purchase_orders_store_order
    ON purchase_orders (store, store_order_id)
    WHERE store_order_id IS NOT NULL;
