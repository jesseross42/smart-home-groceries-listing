/**
 * The script the "Import Coles orders" bookmark runs **on coles.com.au**,
 * inside the household member's own logged-in tab. It reads the store's
 * finished orders and sends them to our backend, which saves each as a shop
 * once (`POST /api/store-tab/order-history`, `FEATURE_PURCHASE_HISTORY.md`).
 *
 * It only reads: nothing here changes the trolley, an order, or payment.
 * Only the order's id, date, fees and products are sent. The delivery
 * address and payment details in the store's answer are never read into the
 * report.
 *
 * Coles calls, checked live in a logged-in tab on 2026-12-04 (the same
 * headers as its trolley calls):
 * - `GET /api/bff/orders?status=past&pageNumber=1&pageSize=40` answers
 *   `{orders: [{orderId, orderStatus, orderPlacementTime}]}`.
 *   `orderPlacementTime` has no time zone; it is the store's local time and
 *   is read as the browser's.
 * - `GET /api/bff/orders/{orderId}` answers `orderAttributes:
 *   {orderSubTotal, orderTotalPrice}`; the difference is the fees (bags and
 *   delivery).
 * - `GET /api/bff/orders/{orderId}/items` answers `items: [{productId,
 *   quantity, itemTotalPrice, itemSaving, product: {name, brand, size}}]`.
 *   The items add up to `orderSubTotal`.
 *
 * Woolworths is not built: its "My orders" page reads orders from another
 * host with an API key, and no way to send that call from a bookmark was
 * verified (`FEATURE_PURCHASE_HISTORY.md`, "Not built").
 *
 * Each function must stay **self-contained** — no imports at run time, no
 * outside variables — because the bookmark carries its source text.
 */
import type { StoreId } from "#/lib/api/products";
import type { FillTrolleyConfig } from "#/lib/store-tab/store-tab";

/** One product of a finished order, as the backend takes it. */
export interface ReportedOrderLine {
	product_id: string;
	product_name: string;
	brand: string | null;
	package_size: string | null;
	quantity: number;
	/** What `quantity` cost, as a decimal string. */
	total_price: string;
	/** The store's price for one before any deal. */
	shelf_price: string | null;
}

/** One finished order, as the backend takes it. */
export interface ReportedOrder {
	order_id: string;
	/** ISO 8601, UTC. */
	placed_at: string;
	/** Every fee on the order, as a decimal string. */
	fees: string;
	lines: ReportedOrderLine[];
}

/** Sends finished orders to the backend and says what it saved. */
export type PublishOrders = (
	config: FillTrolleyConfig,
	store: StoreId,
	orders: ReportedOrder[],
) => Promise<{ message: string }>;

/** Sends the orders to the backend; the answer says how many were new. */
export async function publishOrderHistory(
	config: FillTrolleyConfig,
	store: StoreId,
	orders: ReportedOrder[],
): Promise<{ message: string }> {
	if (orders.length === 0) {
		return { message: "No finished orders were found to import." };
	}
	const response = await fetch(
		`${config.apiBaseUrl}/api/store-tab/order-history`,
		{
			method: "POST",
			headers: { "content-type": "text/plain;charset=UTF-8" },
			body: JSON.stringify({ secret: config.secret, store, orders }),
		},
	);
	if (!response.ok) {
		return {
			message: `The grocery app did not accept the orders (HTTP ${response.status}).`,
		};
	}
	const saved = (await response.json()) as {
		imported: number;
		already_saved: number;
		matched: number;
	};
	const known = saved.already_saved + saved.matched;
	return {
		message:
			`Imported ${saved.imported} ${saved.imported === 1 ? "order" : "orders"}.` +
			(known > 0 ? ` ${known} already saved.` : ""),
	};
}

/** Reads the newest finished Coles orders and sends them. */
export async function importColesOrders(
	config: FillTrolleyConfig,
	helpers: { publishOrders: PublishOrders },
): Promise<{ message: string }> {
	const MAX_ORDERS = 40;
	const money = (value: unknown) => Math.max(0, Number(value) || 0).toFixed(2);
	const text = (value: unknown) => {
		const trimmed = typeof value === "string" ? value.trim() : "";
		return trimmed === "" ? null : trimmed;
	};
	const cookie = (name: string) =>
		document.cookie
			.split("; ")
			.find((entry) => entry.startsWith(`${name}=`))
			?.slice(name.length + 1) ?? "";

	if (!/(^|\.)coles\.com\.au$/.test(location.hostname)) {
		return { message: "Open coles.com.au first, then press the bookmark." };
	}
	const runtime = (window as unknown as Record<string, unknown>)
		.__RUNTIME_CONFIG__ as { BFF_API_SUBSCRIPTION_KEY?: string } | undefined;
	const apiKey = runtime?.BFF_API_SUBSCRIPTION_KEY;
	if (!apiKey) {
		return {
			message: "Coles is still loading. Reload the page, then press again.",
		};
	}
	const colesCall = (path: string) =>
		fetch(`/api/bff/orders${path}`, {
			credentials: "include",
			cache: "no-store",
			headers: {
				accept: "application/json",
				"content-type": "application/json",
				"ocp-apim-subscription-key": apiKey,
				"cusp-session-id": cookie("sessionId"),
				"cusp-visitor-id": cookie("visitorId"),
				"cusp-user-id": cookie("dsch-ccpuserid"),
				"cusp-correlation-id": crypto.randomUUID(),
			},
		});

	const listed = await colesCall(
		`?status=past&pageNumber=1&pageSize=${MAX_ORDERS}`,
	);
	if (listed.status === 401 || listed.status === 403) {
		return { message: "Log in to Coles first, then press the bookmark." };
	}
	if (!listed.ok) {
		return {
			message: `Coles did not show your orders (HTTP ${listed.status}).`,
		};
	}
	type Summary = {
		orderId?: string;
		orderStatus?: string;
		orderPlacementTime?: string;
	};
	const summaries: Summary[] = (await listed.json()).orders ?? [];

	const orders: ReportedOrder[] = [];
	for (const summary of summaries.slice(0, MAX_ORDERS)) {
		const placed = new Date(summary.orderPlacementTime ?? "");
		if (
			!summary.orderId ||
			!/^\d+$/.test(summary.orderId) ||
			!/deliver|complet|collect/i.test(summary.orderStatus ?? "") ||
			Number.isNaN(placed.getTime())
		) {
			continue;
		}
		const [detail, items] = await Promise.all([
			colesCall(`/${summary.orderId}`),
			colesCall(`/${summary.orderId}/items`),
		]);
		if (!detail.ok || !items.ok) continue;
		const attributes = (await detail.json()).orderAttributes ?? {};
		const lines: ReportedOrderLine[] = [];
		for (const item of (await items.json()).items ?? []) {
			const count = Number(item.quantity);
			const name = text(item.product?.name);
			if (!item.productId || !name || !(count > 0)) continue;
			const quantity = Number.isInteger(count) ? Math.min(count, 999) : 1;
			const total = Number(item.itemTotalPrice) || 0;
			const saving = Number(item.itemSaving) || 0;
			lines.push({
				product_id: String(item.productId),
				product_name: name.slice(0, 300),
				brand: text(item.product?.brand),
				package_size: text(item.product?.size),
				quantity,
				total_price: money(total),
				shelf_price: saving > 0 ? money((total + saving) / quantity) : null,
			});
		}
		if (lines.length === 0) continue;
		orders.push({
			order_id: summary.orderId,
			placed_at: placed.toISOString(),
			fees: money(
				Number(attributes.orderTotalPrice) - Number(attributes.orderSubTotal),
			),
			lines,
		});
	}
	return helpers.publishOrders(config, "coles", orders);
}
