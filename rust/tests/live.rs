//! Runs against a real server. `test/live.sh` starts one.
#![cfg(feature = "blocking")]

use std::time::{Duration, SystemTime};

use short_sdk::{
    Changes, Client, Code, Device, Error, ImportResult, ListOptions, NewLink, Status, Target,
    blocking,
};

fn server() -> Option<(String, String)> {
    let Ok(url) = std::env::var("SHORT_URL") else {
        eprintln!("skipped: SHORT_URL is not set");
        return None;
    };
    Some((url, std::env::var("SHORT_KEY").expect("SHORT_KEY")))
}

#[test]
fn every_call() {
    let Some((url, key)) = server() else { return };
    let c = blocking::Client::new(&url, key).unwrap();

    let end = SystemTime::now() + Duration::from_secs(3600);
    let new = NewLink::new("https://example.com/rust")
        .alias("rust-sdk")
        .expires_at(end)
        .password("secret")
        .targets([
            Target::new("https://id.example")
                .country("ID")
                .device(Device::Phone),
            Target::new("https://b.example").weight(3),
        ]);
    let made = c.shorten(new.clone().request_id("rust-1")).unwrap();
    assert_eq!(made.short_url, format!("{url}/rust-sdk"));
    assert!(made.has_password && made.expires_at.is_some());
    assert_eq!(made.status, Status::Active);
    assert_eq!(made.targets[0].device, Some(Device::Phone));
    assert_eq!(made.targets[1].weight, Some(3));
    let again = c.shorten(new.clone().request_id("rust-1")).unwrap();
    assert_eq!(again.id, made.id);

    let Err(Error::Api(e)) = c.shorten(new) else {
        panic!("a taken alias was given")
    };
    assert_eq!(e.code, Code::Conflict);
    assert!(e.fields.contains_key("alias"));
    let e = c.shorten(NewLink::new("ftp://example.com")).unwrap_err();
    assert_eq!(e.code(), Some(Code::Invalid));

    let changes = Changes::new()
        .url("https://example.com/new")
        .expires_at(None);
    let changed = c.update(made.id, changes).unwrap();
    assert_eq!(changed.url, "https://example.com/new");
    assert!(changed.expires_at.is_none() && changed.has_password);
    assert_eq!(changed.targets.len(), 2);
    c.update(made.id, Changes::new().no_password().targets([]))
        .unwrap();
    let got = c.get(made.id).unwrap();
    assert!(!got.has_password && got.targets.is_empty());

    let rows = c.import(vec![
        NewLink::new("https://example.com/rust-1"),
        NewLink::new("nonsense://"),
        NewLink::new("https://example.com/rust-2"),
    ]);
    assert!(matches!(
        rows.unwrap()[..],
        [
            ImportResult::Made(_),
            ImportResult::Failed(_),
            ImportResult::Made(_)
        ]
    ));
    let listed = c.all(ListOptions::new().query("example.com/rust-").limit(1));
    let listed: Vec<_> = listed.collect::<Result<_, _>>().unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|l| l.recent.len() == 14));

    assert_eq!(c.stats(made.id, 7).unwrap().days.len(), 7);
    assert!(c.qr_code("rust-sdk", None).unwrap().contains("<svg"));

    c.delete(made.id).unwrap();
    assert_eq!(c.get(made.id).unwrap_err().code(), Some(Code::NotFound));
    let wrong = blocking::Client::new(&url, "sk_wrong").unwrap();
    let e = wrong.list(ListOptions::new()).unwrap_err();
    assert_eq!(e.code(), Some(Code::Unauthorized));
}

#[tokio::test]
async fn async_client() {
    let Some((url, key)) = server() else { return };
    let c = Client::new(&url, key).unwrap();
    let made = c
        .shorten(NewLink::new("https://example.com/async-sdk"))
        .await
        .unwrap();
    let mut links = c.all(ListOptions::new().query("async-sdk"));
    assert_eq!(links.next().await.unwrap().map(|l| l.id), Some(made.id));
    assert!(links.next().await.unwrap().is_none());
    c.delete(made.id).await.unwrap();
}
