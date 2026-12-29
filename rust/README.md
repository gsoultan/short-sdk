# short for Rust

A client for the API of [short](https://github.com/gsoultan/short), the URL
shortener you run yourself.

```toml
[dependencies]
kinetio = "0.3"
short-sdk = "0.1"
```

```rust,no_run
use std::time::{Duration, SystemTime};

use short_sdk::{Client, Code, NewLink};

# async fn example() -> short_sdk::Result<()> {
let client = Client::new("https://sho.rt", std::env::var("SHORT_KEY").unwrap())?;
let link = NewLink::new("https://example.com/a/long/address")
    .alias("launch")
    .expires_at(SystemTime::now() + Duration::from_secs(30 * 24 * 60 * 60));
match client.shorten(link).await {
    Ok(link) => println!("{}", link.short_url),
    Err(e) if e.code() == Some(Code::Conflict) => println!("The alias is taken."),
    Err(e) => return Err(e),
}
# Ok(())
# }
```

Make the key under API keys in the app.

It runs on [kinetio](https://github.com/gsoultan/kinetio) and
[kinetio-http](https://github.com/gsoultan/kinetio-http), without Tokio. A
`Client` stays on the core that made it, so make one for each core. Code that
is not async can wait for a call:

```rust,no_run
# fn example() -> short_sdk::Result<()> {
let link = kinetio::block_on(async {
    let client = short_sdk::Client::new("https://sho.rt", "sk_…")?;
    client.shorten(short_sdk::NewLink::new("https://example.com")).await
})?;
# Ok(())
# }
```

For HTTPS it trusts what the system trusts. To trust other certificates
instead, name a file with them in `SSL_CERT_FILE`.

## Calls

| | |
| --- | --- |
| `shorten` | Make a link |
| `import` | Make up to 200 links |
| `all`, `list` | Go through all links, or read one page |
| `get`, `update`, `delete` | Read, change or delete one |
| `stats` | Read its clicks |
| `qr_code` | Draw its QR code, as SVG |
| `all_users`, `list_users` | Go through all users, or read one page |
| `add_user`, `set_role` | Add someone, or change what they may do |
| `remove_user`, `restore_user` | Remove someone, or bring them back |
| `reset_password` | Give someone a new password |
| `metrics` | Read the server's CPU, memory, disk and visits |

The calls for users and `metrics` need the key of an administrator, with the
permission for each.

Follow the metrics live:

```rust,no_run
# async fn example(client: short_sdk::Client) -> short_sdk::Result<()> {
let mut last = None;
loop {
    let metrics = client.metrics(last).await?;
    for sample in &metrics.samples {
        println!("{} visits a second", sample.visits);
        last = Some(sample.at);
    }
    kinetio::time::sleep(metrics.interval).await;
}
# }
```

`update` changes only what is set:

```rust,no_run
# use short_sdk::{Changes, Client};
# async fn example(client: Client, id: i64) -> short_sdk::Result<()> {
let changes = Changes::new().url("https://example.com/new").expires_at(None); // never
client.update(id, changes).await?;
# Ok(())
# }
```

Send people elsewhere by country or device, or split them:

```rust
# use short_sdk::{Device, NewLink, Target};
NewLink::new("https://example.com").targets([
    Target::new("https://example.com/id").country("ID"),
    Target::new("https://apps.example.com").device(Device::Phone),
    Target::new("https://example.com/b").weight(1), // half of the others
]);
```

## Errors

An answer that says no is an `Error::Api`, with a message fit to show people
and the problem with each field.

A call is tried again up to 3 times when the server is busy or cannot be
reached. To repeat a `shorten` after your program restarts, give it a
`request_id` of your own.

## Webhooks

```rust
# fn example(secret: &str, signature: &str, body: &[u8]) -> Result<(), short_sdk::WebhookError> {
// `signature` is the header `short_sdk::SIGNATURE_HEADER`.
let event = short_sdk::parse_webhook(secret, signature, body)?;
if let Some(link) = event.link {
    println!("{} reached {} clicks", link.short_url, event.clicks);
}
# Ok(())
# }
```

The same message can arrive twice, with the same `event.id`.
