# Finam API SDK

Крейт `finam` 0.15.0 использует схемы [Finam Trade API 2.26.1 от 22.12.2026](https://github.com/FinamWeb/finam-trade-api/releases/tag/2.26.1).

[Документация API](https://api.finam.ru/getting-started/) · [Схемы protobuf](https://github.com/FinamWeb/finam-trade-api/tree/2.26.1/proto/grpc/tradeapi/v1)

## Котировки и сделки

Для запуска примера нужны Tokio с возможностью `full` и секрет API в переменной окружения `TOKEN`.

```rust
use finam::{FinamSdk, proto::grpc::tradeapi::v1::marketdata::{
    QuoteRequest, SubscribeLatestTradesRequest,
}};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sdk = FinamSdk::new(&std::env::var("TOKEN")?).await?;
    let mut market = sdk.market_data();
    let symbol = "SBER@MISX".to_owned();
    let response = market.last_quote(QuoteRequest { symbol: symbol.clone() }).await?;
    if let Some(q) = response.into_inner().quote {
        println!("Котировка {:?}, последняя сделка {:?}", q.timestamp, q.last);
        println!("Обновление bid {:?}, ask {:?}", q.bid_time, q.ask_time);
    }

    let mut stream = market
        .subscribe_latest_trades(SubscribeLatestTradesRequest { symbol })
        .await?
        .into_inner();
    while let Some(message) = stream.message().await? {
        println!("{:?}", message.trades);
    }
    Ok(())
}
```

`Quote.bid_time` и `Quote.ask_time` имеют тип `Option<prost_types::Timestamp>`.
Каждая метка относится к последнему обновлению лучшей цены своей стороны.
При отсутствии активной цены соответствующая метка может быть `None`.
Общая метка `timestamp` не показывает возраст каждой стороны.

## Новости

`sdk.news()` возвращает `FinamNewsServiceClient` с тем же каналом и JWT, что и остальные клиенты.
Метод `get_news_sources` возвращает доступные источники. Для `get_news` передайте
`news_id` и `source` из истории или подписки, чтобы получить последнюю версию новости.

```rust
use finam::{FinamSdk, proto::grpc::tradeapi::v1::news::{
    GetNewsHistoryRequest, NewsFilter, NewsTimeRange, SubscribeNewsRequest,
}};

async fn history(sdk: &FinamSdk, range: NewsTimeRange) -> Result<(), tonic::Status> {
    let mut news = sdk.news();
    let mut request = GetNewsHistoryRequest {
        filter: Some(NewsFilter {
            symbols: vec!["SBER@MISX".into()],
            sources: vec!["finam".into()],
        }),
        time_range: Some(range),
        page_size: 50,
        cursor: String::new(),
    };
    loop {
        let page = news.get_news_history(request.clone()).await?.into_inner();
        for item in page.items {
            println!("{} {} v{} {}", item.source, item.id, item.version, item.title);
        }
        if page.next_cursor.is_empty() {
            return Ok(());
        }
        request.cursor = page.next_cursor;
    }
}

async fn live(sdk: &FinamSdk) -> Result<(), tonic::Status> {
    let mut stream = sdk.news()
        .subscribe_news(SubscribeNewsRequest::default())
        .await?
        .into_inner();
    while let Some(batch) = stream.message().await? {
        for item in batch.items {
            if item.deleted {
                println!("Удалена {} {} v{}", item.source, item.id, item.version);
            } else {
                println!("{} {} v{} {}", item.source, item.id, item.version, item.title);
            }
        }
    }
    Ok(())
}
```

Для истории обязателен `time_range` в UTC. Начало входит в интервал, конец исключён.
Размер страницы — от 1 до 100, при 0 сервер отдаёт до 50 записей. При переходе
к следующей странице сохраняйте фильтр и интервал.

Без `from` подписка передаёт события с момента подключения. При повторном подключении
можно указать `from` за последние 24 часа. Пустой `items` — сигнал активности потока.
При совмещении истории и подписки учитывайте повторы по `(source, id, version)`.
При `deleted = true` уберите сохранённую новость из выдачи. Более новая версия может её восстановить.

## Шаг цены и стоимость изменения котировки

В ответе `GetAssetResponse` для постоянного шага используйте `min_step / 10^decimals`
с десятичной арифметикой. Например, 5 при двух знаках даёт 0,05.

Если `min_step == 0` и есть `price_step`, шаг зависит от **цены заявки**.
В примере для американского опциона порог равен 3,00.

| Условие | Поле в `price_step` | Цена заявки и шаг |
| --- | --- | --- |
| Цена ниже `threshold_price` | `step` | 2,99 → шаг 0,01 |
| Цена равна порогу или выше | `step_from_threshold` | 3,00 → шаг 0,05 |

Все три значения правила представлены как `Option<Decimal>` со строковым полем `value`.
Если при нулевом `min_step` правило отсутствует, данных для выбора шага недостаточно.

`price_cost: f64` показывает денежное изменение стоимости одной единицы инструмента
или контракта при росте котировки на **1,0**. Валюта расчётов может отличаться
от `quote_currency`. Стоимость одного шага равна `price_cost × шаг котировки`.
Например, при `price_cost = 100` и шаге 0,05 стоимость шага равна 5.
Для облигации переход от 99% до 100% соответствует изменению котировки на 1,0.

## Переход с 0.14

Обновите зависимость до `finam = "0.15"`. Старые сообщения protobuf читаются без
новых полей. Для `price_step`, `bid_time` и `ask_time` получится `None`.
У `price_cost` отсутствующее значение неотличимо от явно переданного нуля.

- В литералах `Quote` и `GetAssetResponse` перечислите новые поля или добавьте
  `..Default::default()`. В исчерпывающих шаблонах можно использовать `..`.
- Из-за `f64` у `GetAssetResponse` остался `PartialEq`, но исчезли `Eq` и `Hash`.
  Для ключа хеш-таблицы используйте идентификатор инструмента.

## Управление ресурсами

Клиенты используют общий JWT. Фоновая задача обновляет его каждые 10 минут.
Когда уничтожены SDK и все клоны клиентов с общим интерцептором, задача получает сигнал остановки.

## Генерация и проверка

Для сборки крейта достаточно готовых исходников в `src`. Для повторной генерации
установите `protoc` и выполните из корня репозитория следующие команды.

```sh
git submodule update --init --checkout
(cd generator && cargo run --locked)
cargo test
```

Тесты используют локальные данные и имитацию gRPC. Секрет и доступ к счёту не требуются.
