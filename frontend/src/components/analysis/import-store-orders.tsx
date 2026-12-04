import { FillTrolleyBookmark } from "#/components/trolley/fill-trolley-bookmark";
import { STORE_TABS } from "#/lib/store-tab/store-tabs";

/**
 * The bookmarks that import a store's finished orders into the purchase
 * history, for each store whose import is built (Coles today). They only
 * read the store's orders; each order is saved once.
 */
export function ImportStoreOrders() {
	return (
		<details className="rounded-md border border-border p-3 text-sm">
			<summary className="w-fit cursor-pointer font-medium">
				Import past orders from the stores
			</summary>
			<p className="mt-2 text-muted-foreground">
				Drag the bookmark to your bookmarks bar. Sign in to the store and run
				the bookmark there. Then reload this page. An order is only ever saved
				once, and Undo removes one. Woolworths orders cannot be imported yet.
			</p>
			<div className="mt-2 flex flex-wrap gap-2">
				{Object.values(STORE_TABS)
					.filter((tab) => tab.importOrders)
					.map((tab) => (
						<FillTrolleyBookmark key={tab.store} tab={tab} importOrders />
					))}
			</div>
		</details>
	);
}
