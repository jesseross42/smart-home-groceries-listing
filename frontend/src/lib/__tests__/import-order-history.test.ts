import { expect, it, vi } from "vitest";
import { orderHistoryBookmarklet } from "#/lib/store-tab/bookmarklet";
import {
	importColesOrders,
	publishOrderHistory,
	type ReportedOrder,
} from "#/lib/store-tab/import-order-history";
import { COLES_TAB, WOOLWORTHS_TAB } from "#/lib/store-tab/store-tabs";

/**
 * The Coles order-history import against answers shaped like the store's
 * own, read live on 2026-12-04 (ids, people and addresses made up).
 */
const config = { apiBaseUrl: "https://grocery.test", secret: "test-secret" };

function stubPage(hostname: string, extra: Record<string, unknown> = {}) {
	vi.stubGlobal("location", { hostname });
	vi.stubGlobal("document", {
		cookie: "sessionId=s1; visitorId=v1; dsch-ccpuserid=u1",
	});
	vi.stubGlobal("window", { __RUNTIME_CONFIG__: extra });
}

async function colesAnswers(path: string, init?: RequestInit) {
	const headers = init?.headers as Record<string, string>;
	if (headers?.["ocp-apim-subscription-key"] !== "coles-key")
		return new Response(null, { status: 401 });
	if (path === "/api/bff/orders?status=past&pageNumber=1&pageSize=40")
		return Response.json({
			orders: [
				{
					orderId: "123456789",
					orderStatus: "Completed",
					orderPlacementTime: "2026-11-25T08:52:46.3Z",
					deliveryAddress: { firstName: "Someone" },
				},
				{
					orderId: "123456790",
					orderStatus: "Cancelled",
					orderPlacementTime: "2026-11-26T08:00:00Z",
				},
			],
		});
	if (path === "/api/bff/orders/123456789")
		return Response.json({
			deliveryAddress: { firstName: "Someone" },
			orderAttributes: {
				orderSubTotal: 28.2,
				orderTotalPrice: 31.2,
				baggingTotalPrice: 2,
				shipCharge: 1,
				payment: { secret: true },
			},
		});
	if (path === "/api/bff/orders/123456789/items")
		return Response.json({
			items: [
				{
					orderItemId: "1",
					productId: 4639130,
					quantity: 4,
					itemTotalPrice: 23.2,
					itemSaving: 0,
					product: {
						name: "Canned Baked Beans Salt Reduced 4 Pack",
						brand: "SPC",
						size: "880g",
					},
				},
				{
					orderItemId: "2",
					productId: 3087071,
					quantity: 2,
					itemTotalPrice: 5,
					itemSaving: 0.8,
					product: {
						name: "Greek Style Yoghurt Pouch Natural",
						brand: "",
						size: "130g",
					},
				},
			],
		});
	return new Response(null, { status: 404 });
}

it("reads finished Coles orders with their fees and shelf prices", async () => {
	stubPage("www.coles.com.au", { BFF_API_SUBSCRIPTION_KEY: "coles-key" });
	vi.stubGlobal("fetch", vi.fn(colesAnswers));
	const publishOrders = vi.fn(async () => ({ message: "sent" }));

	await importColesOrders(config, { publishOrders });

	expect(publishOrders).toHaveBeenCalledWith(config, "coles", [
		{
			order_id: "123456789",
			placed_at: "2026-11-25T08:52:46.300Z",
			fees: "3.00",
			lines: [
				{
					product_id: "4639130",
					product_name: "Canned Baked Beans Salt Reduced 4 Pack",
					brand: "SPC",
					package_size: "880g",
					quantity: 4,
					total_price: "23.20",
					shelf_price: null,
				},
				{
					product_id: "3087071",
					product_name: "Greek Style Yoghurt Pouch Natural",
					brand: null,
					package_size: "130g",
					quantity: 2,
					total_price: "5.00",
					shelf_price: "2.90",
				},
			],
		},
	]);
});

it("says to log in when Coles refuses the orders", async () => {
	stubPage("www.coles.com.au", { BFF_API_SUBSCRIPTION_KEY: "other-key" });
	vi.stubGlobal("fetch", vi.fn(colesAnswers));
	const publishOrders = vi.fn();

	const result = await importColesOrders(config, { publishOrders });

	expect(result.message).toContain("Log in to Coles");
	expect(publishOrders).not.toHaveBeenCalled();
});

it("posts the orders to the backend and reports what was new", async () => {
	const calls = vi.fn(async (_path: string, _init?: RequestInit) =>
		Response.json({ imported: 2, already_saved: 1, matched: 1 }),
	);
	vi.stubGlobal("fetch", calls);
	const order: ReportedOrder = {
		order_id: "1",
		placed_at: "2026-09-03T03:25:29.491Z",
		fees: "0.00",
		lines: [],
	};

	const result = await publishOrderHistory(config, "coles", [order]);

	expect(result.message).toBe("Imported 2 orders. 2 already saved.");
	const [path, init] = calls.mock.calls[0];
	expect(path).toBe("https://grocery.test/api/store-tab/order-history");
	expect(JSON.parse(String(init?.body))).toEqual({
		secret: "test-secret",
		store: "coles",
		orders: [order],
	});
	expect((await publishOrderHistory(config, "coles", [])).message).toContain(
		"No finished orders",
	);
	expect(calls).toHaveBeenCalledTimes(1);
});

it("runs as a serialized bookmark with no imports, and only where built", async () => {
	const alert = vi.fn();
	const bookmark = orderHistoryBookmarklet(COLES_TAB, config);
	const program = decodeURIComponent(
		String(bookmark).slice("javascript:".length),
	);
	new Function("location", "alert", program)(
		{ hostname: "example.com" },
		alert,
	);
	await vi.waitFor(() =>
		expect(alert).toHaveBeenCalledWith(
			"Open coles.com.au first, then press the bookmark.",
		),
	);
	expect(orderHistoryBookmarklet(WOOLWORTHS_TAB, config)).toBeNull();
});

it("does nothing on another website", async () => {
	stubPage("example.com");
	const publishOrders = vi.fn();
	const result = await importColesOrders(config, { publishOrders });
	expect(result.message).toContain("Open coles.com.au");
	expect(publishOrders).not.toHaveBeenCalled();
});
