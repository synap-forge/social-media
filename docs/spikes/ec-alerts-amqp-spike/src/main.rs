//! Spike for task #332: can we receive Environment Canada alert notifications over AMQP, anonymously?
//!
//! Connects to the public MSC Datamart broker, binds a queue to the alert topic and prints every notification with
//! the local receive time. It reads only; the notification names a public file, which is fetched separately.
//!
//! `cargo run --release -- <seconds> [topic] [queue-suffix]`   (default topic `v02.post.*.WXO-DD.alerts.cap.#`)

use futures_lite::StreamExt;
use lapin::{
    Connection, ConnectionProperties,
    options::{BasicConsumeOptions, QueueBindOptions, QueueDeclareOptions},
    types::{AMQPValue, FieldTable},
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const URI: &str = "amqps://anonymous:anonymous@dd.weather.gc.ca:5671/%2f";
const EXCHANGE: &str = "xpublic";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(60);
    let topic = args.next().unwrap_or_else(|| "v02.post.*.WXO-DD.alerts.cap.#".to_string());
    let suffix = args.next().unwrap_or_else(|| "spike".to_string());

    let started = Instant::now();
    let connection = Connection::connect(URI, ConnectionProperties::default()).await?;
    println!("connected in {:?}", started.elapsed());
    let channel = connection.create_channel().await?;

    // The queue name identifies us to the operators (their recommendation); it expires 10 minutes after we disconnect.
    let queue = &format!("q_anonymous.social-media-demo.{suffix}");
    let mut args = FieldTable::default();
    args.insert("x-expires".into(), AMQPValue::LongUInt(600_000));
    let declared = channel
        .queue_declare(queue, QueueDeclareOptions { durable: true, ..Default::default() }, args)
        .await?;
    println!("queue {} declared, {} messages waiting", declared.name(), declared.message_count());
    channel
        .queue_bind(queue, EXCHANGE, &topic, QueueBindOptions::default(), FieldTable::default())
        .await?;
    println!("bound {topic} on exchange {EXCHANGE}");

    let mut consumer = channel
        .basic_consume(queue, "spike", BasicConsumeOptions { no_ack: true, ..Default::default() }, FieldTable::default())
        .await?;
    let end = Instant::now() + Duration::from_secs(seconds);
    let mut n = 0;
    while let Ok(Some(delivery)) = tokio::time::timeout(end.saturating_duration_since(Instant::now()), consumer.next()).await {
        let delivery = delivery?;
        n += 1;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs_f64();
        println!(
            "#{n} at {now:.3} routing_key={} body={:?}",
            delivery.routing_key,
            String::from_utf8_lossy(&delivery.data)
        );
    }
    println!("done: {n} notifications in {seconds}s");
    connection.close(200, "bye").await?;
    Ok(())
}
