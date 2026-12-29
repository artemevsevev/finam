use finam::proto::grpc::tradeapi::v1::{
    assets::GetAssetResponse,
    marketdata::Quote,
    news::{GetNewsHistoryRequest, NewsFilter, NewsTimeRange, SubscribeNewsRequest},
};
use prost::Message;
use prost_types::Timestamp;

#[test]
fn option_price_step_and_cost() {
    // Encoded by protoc against 2.26.1. Check the field numbers independently of prost.
    let bytes = b"\x8a\x01\x15\x0a\x06\x0a\x040.01\x12\x03\x0a\x013\x1a\x06\x0a\x040.05\
                  \x91\x01\x00\x00\x00\x00\x00\x00\x29\x40";
    let asset = GetAssetResponse::decode(bytes.as_slice()).unwrap();
    assert_eq!(asset.min_step, 0);
    assert_eq!(asset.price_cost, 12.5);
    let rule = asset.price_step.unwrap();
    assert_eq!(rule.step.unwrap().value, "0.01");
    assert_eq!(rule.threshold_price.unwrap().value, "3");
    assert_eq!(rule.step_from_threshold.unwrap().value, "0.05");
}

#[test]
fn quote_times_are_independent() {
    // Quote.timestamp = 100s, ask_time = 98s + 11ns, bid_time = 99s + 12ns.
    let bytes = b"\x12\x02\x08\x64\x92\x01\x04\x08\x62\x10\x0b\x9a\x01\x04\x08\x63\x10\x0c";
    let quote = Quote::decode(bytes.as_slice()).unwrap();
    assert_eq!(quote.timestamp.unwrap().seconds, 100);
    assert_eq!(
        quote.ask_time,
        Some(Timestamp {
            seconds: 98,
            nanos: 11
        })
    );
    assert_eq!(
        quote.bid_time,
        Some(Timestamp {
            seconds: 99,
            nanos: 12
        })
    );

    let ask_only = Quote::decode(&bytes[..11]).unwrap();
    assert_eq!(ask_only.ask_time, quote.ask_time);
    assert_eq!(ask_only.bid_time, None);
}

#[test]
fn responses_from_2_23_keep_their_defaults() {
    // decimals = 2, min_step = 5. A fixed tick still uses the original fields.
    let asset = GetAssetResponse::decode(&b"\x50\x02\x58\x05"[..]).unwrap();
    assert_eq!((asset.decimals, asset.min_step), (2, 5));
    assert_eq!(asset.price_step, None);
    assert_eq!(asset.price_cost, 0.0);

    let quote = Quote::decode(&b"\x12\x02\x08\x64"[..]).unwrap();
    assert_eq!(quote.timestamp.unwrap().seconds, 100);
    assert_eq!((quote.ask_time, quote.bid_time), (None, None));
}

#[test]
fn news_filters_pagination_and_backfill() {
    let filter = Some(NewsFilter {
        symbols: vec!["SBER@MISX".into()],
        sources: vec!["finam".into()],
    });
    let from = Some(Timestamp {
        seconds: 100,
        nanos: 0,
    });
    let history = GetNewsHistoryRequest {
        filter: filter.clone(),
        time_range: Some(NewsTimeRange {
            from,
            to: Some(Timestamp {
                seconds: 200,
                nanos: 0,
            }),
        }),
        page_size: 50,
        cursor: "opaque".into(),
    };
    // Compare requests with protoc output so a changed tag cannot pass a round trip.
    let expected = b"\x0a\x12\x0a\x09SBER@MISX\x12\x05finam\x12\x09\x0a\x02\x08\x64\
                     \x12\x03\x08\xc8\x01\x18\x32\x22\x06opaque";
    assert_eq!(history.encode_to_vec(), expected);

    let subscription = SubscribeNewsRequest { filter, from };
    let expected = b"\x0a\x12\x0a\x09SBER@MISX\x12\x05finam\x12\x02\x08\x64";
    assert_eq!(subscription.encode_to_vec(), expected);
}
