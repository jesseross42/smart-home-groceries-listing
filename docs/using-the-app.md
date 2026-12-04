# Operating the app

Recurring workflows once the stack is up. Audience: software developers.
One-time provisioning is in [`human-setup.md`](human-setup.md); behaviour
and API details are in [`features/`](features/).

| Workflow | Surface |
|---|---|
| [Voice intake: add](#voice-intake-add) | Echo, then the web app |
| [Voice intake: remove, reduce, undo](#voice-intake-remove-reduce-undo) | Echo |
| [Google Tasks intake](#google-tasks-intake) | Google Tasks, then the web app |
| [Triage review](#triage-review) | Web app `/pending`, lower half |
| [Delivery fees and store choice](#delivery-fees-and-store-choice) | Web app `/settings/delivery`, `/order` |
| [Member prices](#member-prices) | Web app `/settings/member-prices` |
| [Woolworths shop](#woolworths-shop) | Web app, then woolworths.com.au in Chrome |
| [Change the delivery window](#change-the-delivery-window) | woolworths.com.au |
| [Coles shop](#coles-shop) | Web app, then coles.com.au in Chrome |
| [Undo a recorded purchase](#undo-a-recorded-purchase) | Web app |
| [Import past Coles orders](#import-past-coles-orders) | Web app **Order › History**, then coles.com.au |
| [Spending analysis](#spending-analysis) | Web app **Order › History** |
| [Product dislikes](#product-dislikes) | Web app, **Select item** page and `/settings/dislikes` |
| [Access log review](#access-log-review) | Web app **Settings › Logs** |
| [Add a household member](#add-a-household-member) | Authentik |
| [After an update](#after-an-update) | Varies |
| [Desktop connection and shopping](#desktop-connection-and-shopping) | Desktop app |
| [Troubleshooting](#troubleshooting) | — |

---

## Voice intake: add

"Alexa, ask grocery list to add 2 milk." creates a **pending** intake
request (`POST /api/intake/alexa`). Nothing reaches the list until someone
accepts it.

1. Open **Pending**.
2. Correct the parsed name or quantity if needed, then **Accept**. If the
   item is already on the list, its quantity goes up. The toast has **Undo**.

If the card is missing, triage held or rejected it; see
[Triage review](#triage-review).

---

## Voice intake: remove, reduce, undo

These apply immediately (no Pending Requests step), since they can only
shrink the order. Each one is recorded so it can be reverted. Spec:
[`features/FEATURE_VOICE.md`](features/FEATURE_VOICE.md#removing-reducing-and-undo-by-voice).

| Utterance ("Alexa, ask grocery list to …") | Effect |
|---|---|
| "remove milk" / "take milk off the shopping list" | Deletes the item |
| "remove two milk" | Decrements quantity by 2; deletes it at ≤ 0 |
| "reduce milk" | Decrements by 1 |
| "reduce milk by three" | Decrements by 3 |
| "undo" / "put it back" | Reverts the newest remove/reduce from the last 30 minutes |

- After a remove or reduce the session stays open, so a bare "undo" works
  straight away. Repeating "undo" steps further back.
- The web app lists these changes on **Settings › Help**, under **Changed by
  voice**. **Undo** there reverses one chosen change while it is under 30
  minutes old.
- Matching is the item name ignoring case and whitespace, plus the simple
  plural/singular form ("eggs" ↔ "egg"). No fuzzy matching: an unmatched name
  changes nothing, and Alexa says so.
- Only `active` items change. Once the list is committed (**Ready to
  order**), Alexa refuses until the list is released in the web app.
- Pending intake requests are not on the list yet; reject those in
  **Pending Requests** instead.
- The web list does not live-update on voice changes; reload the page.

---

## Google Tasks intake

Needs [`human-setup.md` → Optional: Google Tasks](human-setup.md#optional-google-tasks).
Add a task such as `2 oat milk` to the watched list (quantity first; `2 x`,
`x2` also parse). The backend polls every `poll_seconds` (default 60), records
each open task as a **pending** request and deletes it from Google. **Intake
→ Check now** polls immediately. A task's notes show on its Pending card. A
task with subtasks is a group name: each subtask becomes an item, and the
group task is deleted after them. **Disconnect** also removes the app's
access in your Google account.

1. Open **Pending Requests** and **Accept** as for voice.

---

## Triage review

The intake classifier holds low-confidence items and rejects non-grocery
items (`FEATURE_TRIAGE.md`). The **Pending** badge counts pending and held items.

1. Open **Pending**. Triage cards are in the lower half. Read each reason.
2. **Accept** moves the item to the top half (it still needs a second
   **Accept** there). **Reject** discards it.
3. Optionally scan **Rejected** for false negatives.
4. Google Tasks items also get **Put back in Google Tasks**: the task is
   re-created on the list and the next poll brings it straight to Pending
   Requests, skipping the classifier.

---

## Delivery fees and store choice

The app can't read the stores' delivery fees, so enter them once; re-enter
when a store changes its fees.

**Web app**
1. **Delivery** (`/settings/delivery`): per store, **Delivery fee**, **Free
   delivery from** and **Minimum order** (empty = not set). Pick **How to
   pick stores** and optionally **Most to spend on delivery**, then **Save**
   (toast has **Undo**).
2. To let the app compare stores for an item, **Select item → Choose** a
   product at **each** store. The newest store is the one bought; the other
   shows as **Also at …** on the item card. A product the search does not
   show: type other words in **Search with other words**, or paste its
   store link in **Look up by link**, then **Choose**.
3. On **Order**, **Ways to buy** ranks the options with delivery included,
   and the order moves to the recommended one by itself (toast has
   **Undo**). **Rank by** tries another mode for this visit. **Delivery comes**
   (today, or within 1–7 days) re-plans with each store's cheapest day in
   that range. To override, press an
   option's **Switch to …** button; hover its (i) for what it does.
4. Each day's own store fees appear after the **Fill trolley** bookmark has
   run once at that store; until then the typed fees are used.

**Verify:** each option shows `items + delivery` per store, the
recommended one is badged **Recommended**, and under **Delivery comes** the
store fees read e.g. `Woolworths $2.00 on Tue 17 Nov`.

Behaviour: [`FEATURE_ORDER_OPTIMISATION.md`](features/FEATURE_ORDER_OPTIMISATION.md).

---

## Member prices

Only when the Woolworths account used for the trolley is an Everyday
Rewards member.

**Web app**
1. **Settings › Member prices**: turn on **Woolworths Everyday Rewards
   member** (toast has **Undo**).

**Verify:** on **Select item**, a product with a member price shows it with
**Member price** under it; the old shelf price is struck through.

Behaviour: [`FEATURE_STORE_INTEGRATION.md`](features/FEATURE_STORE_INTEGRATION.md#member-prices).

---

## Plan around a delivery deadline

1. In **Settings › Delivery**, set **Need by (Sydney time)** and any allowed
   weekdays. For perishables, enter the maximum hours before need-by that
   they can arrive, then save.
2. On the grocery list, edit the applicable items and check **Perishable**
   before committing the list.
3. On **Order**, expand **Refresh delivery windows** and drag each store's
   bookmark to your bookmarks bar. Sign in at each store, select delivery
   to the intended address and run its bookmark. Return to **Order** and
   press **Check prices again**. Refresh again if a report has expired.
4. Check the matching windows on the chosen option and confirm those times
   on the store websites before paying.


## Woolworths shop

Use Chrome for both the web app and the store tab.

**Web app**
1. On **Grocery List**, pick a product for each item: **Select item →
   Choose**. Previously bought products are badged (**Bought once**,
   **Bought 3 times**) with the prices paid. An item with quantity 3 can
   have up to 3 products; set each one's count with its dropdown.
2. **Ready to order** commits the list. **Order** shows live prices and the
   total.
3. **Send to Woolworths**, choose **Delivery day** (default: the **Usual delivery day**
   from **Settings › Delivery**, else **Tomorrow**) and
   **Time of day** (default **Any time**), then **Send and open
   Woolworths**. This creates a trolley handoff and opens a store tab.

**Store tab**
4. Sign in if prompted, then run the **Fill Woolworths trolley**
   bookmarklet. First run: allow Chrome's local-network access prompt. If
   **Settings › Delivery › Woolworths › Delivery address** is set, it
   switches to that saved address first. The address must already be saved
   on your Woolworths account (**Delivery to → Change → Add a new delivery
   address** on woolworths.com.au); copy it as Woolworths writes it.
5. The bookmarklet reports products added and the reserved delivery window,
   and asks **Go to checkout now?** **OK** opens the checkout page;
   **Cancel** stays on the trolley.
6. Review the order and pay on woolworths.com.au. The app stops at the
   checkout page and never handles payment
   ([`FEATURE_CHECKOUT.md`](features/FEATURE_CHECKOUT.md)).

**Verify:** the **Send to Woolworths** panel lists each line as **Added**
with a **Delivery:** line, then shows **Saved as bought**.

Behaviour (`FEATURE_TROLLEY_HANDOFF.md`, `FEATURE_PURCHASE_HISTORY.md`):
- Products are added on top of the existing trolley contents.
- Lines the store can't deliver are removed again and shown as **Not
  added**; those items stay on the list.
- An already-reserved delivery window is kept if it fits the requested day
  and time of day.
- The handoff expires 30 minutes after **Send and open Woolworths**.
- A successful fill records a purchase order and moves the added items to
  `ordered`. It can be undone (below).

---

## Change the delivery window

On woolworths.com.au, open the delivery time in the header and pick another
slot before the store's cut-off. The app does not track this.

---

## Coles shop

Same as the Woolworths shop, with these differences:

**Web app**
1. **Send to Coles**: pick the delivery day and part of the day, then
   **Send and open Coles**.

**Store tab**
2. Sign in if prompted, then run **Fill Coles trolley**. It checks you are
   signed in and a store is selected **before** claiming the handoff, so a
   refusal leaves the handoff waiting; fix it and run it again. It then
   presses **When**, picks a time in the **Choose delivery slot** drawer,
   presses **Confirm**, adds the products, and shows the **Order by** time
   Coles gives for that slot. If the drawer does not open, no time is
   picked: pick one on coles.com.au.
3. On **Go to checkout now?**, **OK** opens Coles checkout (`/checkout`).
   **Cancel**: reload the page and open the trolley. Pay there.

**Verify:** the **Send to Coles** panel lists each line as **Added**, then
**Saved as bought**.

The Coles trolley calls were checked live on 2026-10-06
(`FEATURE_TROLLEY_HANDOFF.md`, "Coles"), but not yet a full run from the
grocery app. If the first run fails, report the exact message.

---

## Undo a recorded purchase

Deletes the purchase order (and its spending data) and restores each item
to the status it had before. The Woolworths trolley is not touched.

- Right after a fill: **Undo** in the **Send to Woolworths** (or **Send to
  Coles**) panel.
- Later: **Order › History → Undo** on the shop.

**Verify:** the items are back on **Grocery List**.

---

## Import past Coles orders

Saves the finished orders in the Coles account's order history as shops, so
**Order › History** shows what was really paid. Read-only on Coles: the
bookmark never touches the trolley, an order or payment. Woolworths orders
cannot be imported yet.

1. Web app: **Order › History → Import past orders from the stores**. Drag
   **Import Coles orders** to the bookmarks bar (once; drag it again after
   `STORE_TAB_SECRET` or the backend URL changes).
2. coles.com.au, signed in: press **Import Coles orders**. The alert reads
   `Imported N orders. M already saved.`
3. Web app: reload **Order › History**.

Each order is saved once, however often the bookmark runs. An order that a
trolley fill already saved is matched to that shop rather than added again.
**Undo** on an imported shop deletes it; the next import brings it back.

**Verify:** **Saved shops** lists each order under its placement date with
the total Coles charged.

---

## Spending analysis

**Order › History** filters by **Dates** (**This week**, **This month**, **This
quarter**, **All time**, **Choose days**), **Store**, **Category** and an
item-name search (**Find**). Views:

- **Over time**: totals bucketed by **Weeks**, **Months** or **Quarters**.
- **By item**: spend per item; **Prices paid** lists each unit price.
- **By store**: Woolworths vs Coles, delivery fees broken out.
- **By category**: e.g. Dairy & eggs, Bakery.

Totals include delivery fees. Each product bought has one category, set
when it is first recorded and shared by all its purchases; after a
categoriser change, use **Sort categories again** on **By category** to
recompute them.

---

## Product dislikes

Dislikes are per member and visible to the whole household
(`FEATURE_DISLIKES.md`). They never block a manual choice.

1. On the **Select item** page, press **Dislike** on a product. It now shows
   *"You disliked this item previously."*; other members see your name.
2. **Buy it this time** sets the dislike aside for this list item only
   (`dislike_overrides`). **Undo** brings it back.
3. **Remove my dislike** (in the comparison, or **Dislikes → Remove**)
   deletes your own dislike for good. Other members' dislikes can't be
   removed.

**Verify:** **Settings › Dislikes** lists every member's dislikes, yours
first.

---

## Access log review

**Settings › Logs** lists every request the backend answered, newest first: time,
user, source IP, method, path, status and duration (`FEATURE_ACCESS_LOGS.md`).

1. Open **Settings › Logs**. **Load older** pages back; **Show health checks** adds the
   container's `/api/health` probes, hidden by default. **User** (a user id,
   or `unauthenticated`) and **Path starts with** narrow the list on
   **Filter**; **Clear** removes both.
2. **Not signed in** is expected for intake (Alexa, webhook) and health
   checks. Bursts of 401/404 from an unknown address suggest probing.

The same lines are in `access.YYYY-MM-DD.log` in the backend's `access_logs`
volume (`/var/log/grocery`), kept 30 days.

---

## Add a household member

Add the member to the household group bound to the Grocery List application
in Authentik. They can then choose **Continue with household account** on
`/sign-in`. All members share one list. To remove access immediately, remove
the member from the Authentik group and revoke their active SuperTokens
sessions through the private Core.

---

## After an update

| Change | Action |
|---|---|
| Bookmarklet source changed | Re-drag **Fill Woolworths trolley** from **Send to Woolworths** (and **Fill Coles trolley** from **Send to Coles**); delete the old bookmarks. |
| `STORE_TAB_SECRET` or the app origin changed | Re-drag both bookmarklets (they embed both values). |
| New migration | None; migrations run on backend start. |
| New `.env` key | `make setup-env`, fill any non-generated value, then `make stop-all && make dev`. |
| Alexa interaction model changed | Update the JSON in the Alexa console and rebuild ([`human-setup.md` §4](human-setup.md#4-alexa-skill)). |

---

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| "Open woolworths.com.au first" / "Open coles.com.au first" | Bookmarklet run outside that store's tab. |
| "Nothing to add" | No open handoff: press **Send and open Woolworths**, then run the bookmarklet within 30 minutes. |
| "The grocery app refused (HTTP 401)" | Stale bookmarklet secret; re-drag it. |
| "Fill trolley failed" (network error) | Backend down, or Chrome's local-network prompt was denied. |
| "No delivery time reserved" | Pick a slot manually on the store's site. For Coles, run the bookmarklet on a page that shows **When** in the header. |
| "Log in to Coles first" | Coles trolley read returned 401/403; sign in and re-run. Nothing was claimed. |
| "Choose your delivery address on Coles first" | No Coles store selected; set a delivery address and re-run. |
| "Coles is still loading" | Coles page config not ready; reload and re-run. |
| **Saved as bought** never appears | Backend unreachable when the report was posted; items stay on the list. |
| A line shows **Not added** | Not deliverable from your store right now; choose another product. |
| Triage says "The checker could not be reached" | Model server down: `make dev` (Ollama: also `make hm-compose args='exec ollama ollama pull llama3.2'`), then **Accept** in the triage section of **Pending**. |
| Alexa: "I couldn't find … on the list" | No `active` item matched; check the exact name on **Grocery List**. |
| Alexa: "The list is locked for purchase" | The list is committed; release it in the web app first. |
| Google Tasks card: "connect Google Tasks again" | Access was revoked or expired: **Intake → Disconnect**, then connect again. |
| Alexa adds/removes nothing | [`human-setup.md` §7](human-setup.md#7-smoke-test-the-skill). |

## Desktop connection and shopping

Connect Tailscale before opening a private server address. The tray's **Reload
server** retries the current page after a connection failure. **Change server
address** saves a new frontend origin and restarts the app. Store login cookies
remain in the native store window. Tick **Start at login** in the tray to
launch the app into the tray at sign-in; untick it to stop.

In **Send to Woolworths**, log in to Woolworths in its native window, choose a
delivery time, then press **Fill trolley in the app**. The app reports the
handoff result and offers **Open checkout**. Review and pay on Woolworths.
Coles uses its existing browser bookmark steps. A recorded purchase means the
trolley was filled, not that payment completed.
