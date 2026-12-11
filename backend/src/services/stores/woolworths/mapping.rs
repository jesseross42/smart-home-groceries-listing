//! Woolworths' products → [`Product`].

use rust_decimal::Decimal;

use super::wire::{Attributes, ProductDetail, SearchResponse, Tag, WireProduct};

/// The picture badge Woolworths puts on an offer for members only.
const MEMBER_BADGE: &str = "member price";
use crate::services::stores::deal::Deal;
use crate::services::stores::image::https_only;
use crate::services::stores::measure;
use crate::services::stores::money::{from_wire, positive_from_wire};
use crate::services::stores::product::Product;
use crate::services::stores::store::Store;
use crate::services::stores::unit_price::{normalise, UnitPrice};

/// Every product in a response, in Woolworths' order, without sponsored
/// placements — an advert is not a search result.
pub fn products(response: SearchResponse, site_url: &str) -> Vec<Product> {
    response
        .products
        .unwrap_or_default()
        .into_iter()
        .flat_map(|group| group.products)
        .filter(|p| p.is_sponsored_ad != Some(true))
        .map(|p| product(p, site_url))
        .collect()
}

/// The product on a product page, if the page has one.
pub fn detail(response: ProductDetail, site_url: &str) -> Option<Product> {
    response.product.map(|p| product(p, site_url))
}

/// One product.
fn product(p: WireProduct, site_url: &str) -> Product {
    let price = from_wire(p.price);
    let badged = member_badge(&p);
    Product {
        store: Store::Woolworths,
        product_id: p.stockcode.to_string(),
        url: product_url(site_url, p.stockcode, p.url_friendly_name.as_deref()),
        image_url: https_only(p.small_image_file.as_deref()),
        unit_price: unit_price(p.cup_price, p.cup_measure.as_deref()),
        was_price: positive_from_wire(p.was_price).filter(|was| Some(*was) > price),
        member_price: p
            .centre_tag
            .as_ref()
            .and_then(member_price)
            .filter(|member| price.is_some_and(|shelf| *member < shelf)),
        deals: p
            .centre_tag
            .as_ref()
            .and_then(|tag| deal(tag, members_only(tag, badged)))
            .into_iter()
            .collect(),
        category: p.additional_attributes.as_ref().and_then(category),
        available: p.is_available && price.is_some(),
        on_special: p.is_on_special,
        name: p.name,
        brand: p.brand.filter(|b| !b.trim().is_empty()),
        package_size: p.package_size.filter(|s| !s.trim().is_empty()),
        price,
    }
}

/// The normalised unit price, when Woolworths gave one we can read.
fn unit_price(cup_price: Option<f64>, cup_measure: Option<&str>) -> Option<UnitPrice> {
    let price = from_wire(cup_price)?;
    let measure = measure::parse(cup_measure?)?;
    Some(normalise(price, &measure))
}

/// The picture is badged "Member Price", so its offer is for members only.
fn member_badge(p: &WireProduct) -> bool {
    p.image_tag
        .as_ref()
        .and_then(|tag| tag.fallback_text.as_deref())
        .is_some_and(|text| text.trim().eq_ignore_ascii_case(MEMBER_BADGE))
}

/// The tag's multibuy is for members only: the tag says so, or the picture
/// is badged "Member Price" while the tag has no member shelf price (which
/// is what the badge would otherwise be for).
fn members_only(tag: &Tag, badged: bool) -> bool {
    tag.is_registered_reward_card_promotion == Some(true)
        || (badged && tag.member_price_data.is_none())
}

/// What an Everyday Rewards member pays for one, when the tag says.
fn member_price(tag: &Tag) -> Option<rust_decimal::Decimal> {
    positive_from_wire(tag.member_price_data.as_ref()?.promotional_price)
}

/// A multibuy, priced per unit inside a complete group. `member_only` when
/// the product is badged as a members' offer.
fn deal(tag: &Tag, member_only: bool) -> Option<Deal> {
    let multibuy = tag.multibuy_data.as_ref()?;
    if multibuy.quantity == 0 {
        return None;
    }
    let group_price = from_wire(Some(multibuy.price))?;
    let description = tag
        .tag_content_text
        .as_deref()
        .and_then(|text| text.split(" - ").next())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{} for ${group_price}", multibuy.quantity));
    Some(Deal {
        group_id: offer_group(tag),
        description,
        min_quantity: multibuy.quantity,
        unit_price: (group_price / Decimal::from(multibuy.quantity)).round_dp(4),
        member_only,
    })
}

/// The offer a multibuy belongs to: the `/Shop/OfferGroup/<id>` link in its
/// tag.
///
/// Every product in one offer group counts towards the same multibuy, however
/// the tag is worded: a live trolley on 2026-12-03 priced one Coca-Cola Classic
/// and one Coca-Cola Zero Sugar, both "2 for $4.50" in offer group `23894763`,
/// at $4.50 together. A product alone in its group pools only with itself.
fn offer_group(tag: &Tag) -> Option<String> {
    let html = tag.tag_content.as_deref()?;
    let (_, after) = html.split_once("/OfferGroup/")?;
    let id: String = after.chars().take_while(char::is_ascii_digit).collect();
    (!id.is_empty()).then_some(id)
}

/// The most specific shopper-facing category, else the internal one.
fn category(attributes: &Attributes) -> Option<String> {
    attributes
        .piescategorynamesjson
        .as_deref()
        .and_then(|json| serde_json::from_str::<Vec<String>>(json).ok())
        .and_then(|names| names.into_iter().last())
        .or_else(|| attributes.sapcategoryname.clone())
        .filter(|name| !name.trim().is_empty())
}

/// `https://www.woolworths.com.au/shop/productdetails/<stockcode>/<slug>`.
fn product_url(site_url: &str, stockcode: i64, slug: Option<&str>) -> String {
    let site = site_url.trim_end_matches('/');
    match slug.filter(|s| !s.is_empty()) {
        Some(slug) => format!("{site}/shop/productdetails/{stockcode}/{slug}"),
        None => format!("{site}/shop/productdetails/{stockcode}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::stores::unit_price::Basis;
    use rust_decimal_macros::dec;

    fn fixture() -> Vec<Product> {
        let json = include_str!("../../../../tests/fixtures/woolworths/search_soft_drink.json");
        products(
            serde_json::from_str(json).unwrap(),
            "https://www.woolworths.com.au",
        )
    }

    #[test]
    fn maps_a_plain_product() {
        let products = fixture();
        let pepsi = products.iter().find(|p| p.product_id == "7985").unwrap();
        assert_eq!(pepsi.name, "Pepsi Max Cola No Sugar Soft Drink Bottle");
        assert_eq!(pepsi.package_size.as_deref(), Some("1.25L"));
        assert_eq!(pepsi.price, Some(dec!(4)));
        assert_eq!(pepsi.category.as_deref(), Some("Soft Drinks"));
        assert_eq!(
            pepsi.image_url.as_deref(),
            Some("https://cdn0.woolworths.media/content/wowproductimages/small/007985.jpg")
        );
        assert_eq!(
            pepsi.url,
            "https://www.woolworths.com.au/shop/productdetails/7985/pepsi-max-cola-no-sugar-soft-drink-bottle"
        );
        let unit = pepsi.unit_price.as_ref().unwrap();
        assert_eq!(unit.amount, dec!(0.32));
        assert_eq!(unit.per, Basis::Per100Millilitres);
        assert_eq!(unit.converted_from.as_deref(), Some("1L"));
    }

    #[test]
    fn reads_a_multibuy_as_a_per_unit_deal() {
        let products = fixture();
        let pepsi = products.iter().find(|p| p.product_id == "7985").unwrap();
        assert_eq!(
            pepsi.deals,
            vec![Deal {
                description: "2 for $6.50".into(),
                min_quantity: 2,
                unit_price: dec!(3.25),
                group_id: Some("24787902".into()),
                member_only: false,
            }]
        );
    }

    #[test]
    fn an_any_n_multibuy_carries_its_offer_group() {
        let tag: Tag = serde_json::from_value(serde_json::json!({
            "MultibuyData": { "Quantity": 2, "Price": 10.0 },
            "TagContent": "<a title=\"Any 2 for $10\" href=\"/Shop/OfferGroup/24787902\"><span>Any 2 for $10</span></a>",
            "TagContentText": "Any 2 for $10 "
        }))
        .unwrap();
        let found = deal(&tag, false).unwrap();
        assert_eq!(found.group_id.as_deref(), Some("24787902"));
        assert_eq!(found.unit_price, dec!(5));
    }

    #[test]
    fn products_in_one_live_offer_group_share_it() {
        let json = include_str!("../../../../tests/fixtures/woolworths/search_offer_groups.json");
        let found = products(serde_json::from_str(json).unwrap(), "https://example.test");
        let group = |id: &str| {
            let product = found.iter().find(|p| p.product_id == id).unwrap();
            product.deals.first().and_then(|d| d.group_id.clone())
        };
        assert_eq!(group("32731").as_deref(), Some("23894763"));
        assert_eq!(group("623034").as_deref(), Some("23894763"));
        assert_eq!(group("703393").as_deref(), Some("25392026"));
        assert_eq!(group("707972").as_deref(), Some("25392026"));
        let pepsi = found.iter().find(|p| p.product_id == "7985").unwrap();
        assert!(pepsi.deals.is_empty());
        let coke = found.iter().find(|p| p.product_id == "32731").unwrap();
        assert_eq!(coke.deals[0].description, "2 for $4.50");
        assert_eq!(coke.deals[0].unit_price, dec!(2.25));
        assert!(!coke.deals[0].member_only);
    }

    #[test]
    fn reads_a_special_and_its_previous_price() {
        let products = fixture();
        let ginger = products.iter().find(|p| p.product_id == "691996").unwrap();
        assert!(ginger.on_special);
        assert_eq!(ginger.was_price, Some(dec!(9.95)));
    }

    #[test]
    fn an_unpriced_product_is_unavailable_and_an_advert_is_dropped() {
        let products = fixture();
        let gone = products.iter().find(|p| p.product_id == "6088658").unwrap();
        assert!(!gone.available);
        assert_eq!(gone.price, None);
        assert_eq!(gone.unit_price, None);
        assert!(products.iter().all(|p| p.product_id != "999001"));
    }

    #[test]
    fn a_response_with_no_products_is_empty() {
        let empty: SearchResponse = serde_json::from_str(r#"{"Products":null}"#).unwrap();
        assert!(products(empty, "https://example.test").is_empty());
    }

    #[test]
    fn a_product_page_maps_like_a_search_result() {
        let json = include_str!("../../../../tests/fixtures/woolworths/product_722.json");
        let found = detail(
            serde_json::from_str(json).unwrap(),
            "https://www.woolworths.com.au",
        )
        .unwrap();
        assert_eq!(found.product_id, "722");
        assert_eq!(found.brand.as_deref(), Some("Kleenex"));
        assert_eq!(found.package_size.as_deref(), Some("12 pack"));
        assert_eq!(found.price, Some(dec!(12)));
        assert_eq!(found.was_price, Some(dec!(13.5)));
        assert!(found.on_special && found.available);
        assert_eq!(
            found.url,
            "https://www.woolworths.com.au/shop/productdetails/722/kleenex-complete-clean-double-length-toilet-paper"
        );
    }

    /// A product as Woolworths sends it, with `extra` fields on top.
    fn wire(extra: serde_json::Value) -> WireProduct {
        let mut json = serde_json::json!({
            "Stockcode": 1, "Name": "Coffee", "Price": 10.0, "IsAvailable": true
        });
        json.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn reads_a_member_price_lower_than_the_shelf_price() {
        let coffee = product(
            wire(serde_json::json!({
                "CentreTag": { "MemberPriceData": { "PromotionalPrice": 8.5 } },
                "ImageTag": { "FallbackText": "Member Price" }
            })),
            "https://www.woolworths.com.au",
        );
        assert_eq!(coffee.price, Some(dec!(10)));
        assert_eq!(coffee.member_price, Some(dec!(8.5)));
    }

    #[test]
    fn a_member_price_that_is_not_lower_is_ignored() {
        let coffee = product(
            wire(serde_json::json!({
                "CentreTag": { "MemberPriceData": { "PromotionalPrice": 10.0 } }
            })),
            "https://www.woolworths.com.au",
        );
        assert_eq!(coffee.member_price, None);
    }

    #[test]
    fn a_multibuy_badged_member_price_is_for_members_only() {
        let coffee = product(
            wire(serde_json::json!({
                "CentreTag": { "MultibuyData": { "Quantity": 2, "Price": 16.0 } },
                "ImageTag": { "FallbackText": "Member Price" }
            })),
            "https://www.woolworths.com.au",
        );
        assert!(coffee.deals[0].member_only);
        let plain = product(
            wire(serde_json::json!({
                "CentreTag": { "MultibuyData": { "Quantity": 2, "Price": 16.0 } }
            })),
            "https://www.woolworths.com.au",
        );
        assert!(!plain.deals[0].member_only);
    }

    #[test]
    fn a_public_multibuy_beside_a_member_price_stays_public() {
        let coffee = product(
            wire(serde_json::json!({
                "CentreTag": {
                    "MemberPriceData": { "PromotionalPrice": 8.5 },
                    "MultibuyData": { "Quantity": 2, "Price": 16.0 }
                },
                "ImageTag": { "FallbackText": "Member Price" }
            })),
            "https://www.woolworths.com.au",
        );
        assert!(!coffee.deals[0].member_only);
    }

    #[test]
    fn a_reward_card_promotion_flag_marks_the_multibuy_members_only() {
        let coffee = product(
            wire(serde_json::json!({
                "CentreTag": {
                    "MultibuyData": { "Quantity": 2, "Price": 16.0 },
                    "IsRegisteredRewardCardPromotion": true
                }
            })),
            "https://www.woolworths.com.au",
        );
        assert!(coffee.deals[0].member_only);
    }
}
