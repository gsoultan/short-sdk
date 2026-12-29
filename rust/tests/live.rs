//! Runs against a real server. `test/live.sh` starts one.

use std::time::{Duration, SystemTime};

use short_sdk::{
    Changes, Client, Code, Device, Error, ImportResult, ListOptions, NewLink, Role, Status, Target,
    UserListOptions,
};

fn server() -> Option<(String, String)> {
    let Ok(url) = std::env::var("SHORT_URL") else {
        eprintln!("skipped: SHORT_URL is not set");
        return None;
    };
    Some((url, std::env::var("SHORT_KEY").expect("SHORT_KEY")))
}

#[kinetio::test]
async fn every_call() {
    let Some((url, key)) = server() else { return };
    let c = Client::new(&url, key).unwrap();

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
    let made = c.shorten(new.clone().request_id("rust-1")).await.unwrap();
    assert_eq!(made.short_url, format!("{url}/rust-sdk"));
    assert!(made.has_password && made.expires_at.is_some());
    assert_eq!(made.status, Status::Active);
    assert_eq!(made.targets[0].device, Some(Device::Phone));
    assert_eq!(made.targets[1].weight, Some(3));
    let again = c.shorten(new.clone().request_id("rust-1")).await.unwrap();
    assert_eq!(again.id, made.id);

    let Err(Error::Api(e)) = c.shorten(new).await else {
        panic!("a taken alias was given")
    };
    assert_eq!(e.code, Code::Conflict);
    assert!(e.fields.contains_key("alias"));
    let e = c
        .shorten(NewLink::new("ftp://example.com"))
        .await
        .unwrap_err();
    assert_eq!(e.code(), Some(Code::Invalid));

    let changes = Changes::new()
        .url("https://example.com/new")
        .expires_at(None);
    let changed = c.update(made.id, changes).await.unwrap();
    assert_eq!(changed.url, "https://example.com/new");
    assert!(changed.expires_at.is_none() && changed.has_password);
    assert_eq!(changed.targets.len(), 2);
    c.update(made.id, Changes::new().no_password().targets([]))
        .await
        .unwrap();
    let got = c.get(made.id).await.unwrap();
    assert!(!got.has_password && got.targets.is_empty());

    let rows = c
        .import(vec![
            NewLink::new("https://example.com/rust-1"),
            NewLink::new("nonsense://"),
            NewLink::new("https://example.com/rust-2"),
        ])
        .await;
    assert!(matches!(
        rows.unwrap()[..],
        [
            ImportResult::Made(_),
            ImportResult::Failed(_),
            ImportResult::Made(_)
        ]
    ));
    let mut links = c.all(ListOptions::new().query("example.com/rust-").limit(1));
    let mut listed = 0;
    while let Some(link) = links.next().await.unwrap() {
        assert_eq!(link.recent.len(), 14);
        listed += 1;
    }
    assert_eq!(listed, 2);

    assert_eq!(c.stats(made.id, 7).await.unwrap().days.len(), 7);
    assert!(c.qr_code("rust-sdk", None).await.unwrap().contains("<svg"));

    c.delete(made.id).await.unwrap();
    assert_eq!(
        c.get(made.id).await.unwrap_err().code(),
        Some(Code::NotFound)
    );
    let wrong = Client::new(&url, "sk_wrong").unwrap();
    let e = wrong.list(ListOptions::new()).await.unwrap_err();
    assert_eq!(e.code(), Some(Code::Unauthorized));
}

#[kinetio::test]
async fn users() {
    let Some((url, key)) = server() else { return };
    let c = Client::new(&url, key).unwrap();

    let email = "rust-viewer@example.com";
    let added = c.add_user(email, Role::Viewer).await.unwrap();
    let id = added.user.id;
    assert_eq!(
        (added.user.email.as_str(), added.user.role),
        (email, Role::Viewer)
    );
    assert!(!added.password.is_empty());
    let e = c.add_user(email, Role::Viewer).await.unwrap_err();
    assert_eq!(e.code(), Some(Code::Conflict));
    let Err(Error::Api(e)) = c.add_user("nonsense", Role::Viewer).await else {
        panic!("a bad address was taken")
    };
    assert!(e.fields.contains_key("email"));
    let boss = c.add_user("rust-boss@example.com", Role::Administrator);
    assert_eq!(boss.await.unwrap_err().code(), Some(Code::Forbidden));
    let changed = c.set_role(id, Role::Operator).await.unwrap();
    assert_eq!(changed.role, Role::Operator);
    assert_ne!(c.reset_password(id).await.unwrap(), added.password);

    let mut all = c.all_users(UserListOptions::new().limit(1));
    let mut ids = Vec::new();
    while let Some(user) = all.next().await.unwrap() {
        ids.push(user.id);
    }
    assert!(ids.len() >= 2 && ids.iter().filter(|i| **i == id).count() == 1);
    let find = || c.list_users(UserListOptions::new().query("rust-viewer"));
    c.remove_user(id).await.unwrap();
    assert!(find().await.unwrap().users.is_empty());
    c.restore_user(id).await.unwrap();
    let page = find().await.unwrap();
    assert_eq!((page.users.len(), page.next), (1, None));
    assert_eq!(page.users[0].role, Role::Operator);
    let e = c.remove_user(1 << 40).await.unwrap_err();
    assert_eq!(e.code(), Some(Code::NotFound));
}

#[kinetio::test]
async fn metrics() {
    let Some((url, key)) = server() else { return };
    let c = Client::new(&url, key).unwrap();

    // The first sample comes a moment after the server starts.
    let mut m = c.metrics(None).await.unwrap();
    for _ in 0..50 {
        if !m.samples.is_empty() {
            break;
        }
        kinetio::time::sleep(Duration::from_millis(100)).await;
        m = c.metrics(None).await.unwrap();
    }
    assert!(m.interval > Duration::ZERO && m.cores > 0 && m.database_bytes > 0);
    let last = m.samples.last().expect("a sample").at;
    let minute = Duration::from_secs(60);
    assert!(last > SystemTime::now() - minute && last < SystemTime::now() + minute);
    let later = c.metrics(Some(SystemTime::now() + minute)).await.unwrap();
    assert!(later.samples.is_empty());
    kinetio::time::sleep(m.interval + Duration::from_millis(200)).await;
    let newer = c.metrics(Some(last)).await.unwrap();
    assert!(newer.samples.first().expect("a newer sample").at > last);
}
