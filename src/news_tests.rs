use super::*;
use crate::proto::grpc::tradeapi::v1::news::*;
use std::{
    convert::Infallible,
    future::{Ready, ready},
    task::{Context, Poll},
};
use tonic::codegen::{Service, http};

// In-memory gRPC responses. A zero-length protobuf message is still a complete frame.
struct NewsTransport(std::vec::IntoIter<&'static str>);

impl Service<http::Request<tonic::body::Body>> for NewsTransport {
    type Response = http::Response<String>;
    type Error = Infallible;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: http::Request<tonic::body::Body>) -> Self::Future {
        assert_eq!(req.headers()["authorization"], "test-jwt");
        let mut frames = String::from("\0\0\0\0\0");
        let method = self.0.next().expect("Unexpected extra RPC");
        assert_eq!(
            req.uri().path(),
            format!("/grpc.tradeapi.v1.news.NewsService/{method}")
        );
        if method == "SubscribeNews" {
            // A heartbeat followed by a deletion of item 7, version 2.
            frames.push_str("\0\0\0\0\x0f\x0a\x0d\x08\x07\x10\x02\x1a\x05finam\x60\x01");
        }
        ready(Ok(http::Response::builder()
            .header("content-type", "application/grpc")
            .header("grpc-status", "0")
            .body(frames)
            .unwrap()))
    }
}

#[tokio::test]
async fn news_rpcs_use_jwt_and_keep_stream_open_after_heartbeat() {
    let interceptor = FinamSdkInterceptor {
        jwt_token: Arc::new(RwLock::new("test-jwt".into())),
        shutdown_guard: Arc::new(ShutdownGuard { sender: None }),
    };
    let transport = NewsTransport(
        vec![
            "GetNewsSources",
            "GetNewsHistory",
            "GetNews",
            "SubscribeNews",
        ]
        .into_iter(),
    );
    let mut news = NewsServiceClient::with_interceptor(transport, interceptor);
    news.get_news_sources(GetNewsSourcesRequest {})
        .await
        .unwrap();
    news.get_news_history(GetNewsHistoryRequest {
        time_range: Some(NewsTimeRange::default()),
        ..Default::default()
    })
    .await
    .unwrap();
    news.get_news(GetNewsRequest {
        news_id: 7,
        source: "finam".into(),
    })
    .await
    .unwrap();

    let mut stream = news
        .subscribe_news(SubscribeNewsRequest::default())
        .await
        .unwrap()
        .into_inner();
    assert!(stream.message().await.unwrap().unwrap().items.is_empty());
    let batch = stream.message().await.unwrap().unwrap();
    assert_eq!(batch.items.len(), 1);
    let item = &batch.items[0];
    assert_eq!(
        (item.id, item.version, item.source.as_str()),
        (7, 2, "finam")
    );
    assert!(item.deleted);
    assert!(stream.message().await.unwrap().is_none());
}
