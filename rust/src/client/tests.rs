use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use super::*;
use crate::{Code, Sort, Status, Target};

struct Request {
    line: String,
    head: String,
    body: Value,
}

type Requests = Arc<Mutex<Vec<Request>>>;

/// Answers calls in turn, and records them. After the last answer it repeats
/// that one. An empty answer hangs up.
fn serve(answers: Vec<String>) -> (Client, Requests) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let requests = Requests::default();
    let log = requests.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                if stream.read_line(&mut line).unwrap() <= 2 {
                    break;
                }
                let line = line.to_ascii_lowercase();
                if let Some(n) = line.strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                head.push_str(&line);
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let mut log = log.lock().unwrap();
            let answer = &answers[log.len().min(answers.len() - 1)];
            log.push(Request {
                line: head.lines().next().unwrap_or_default().to_owned(),
                head,
                body: serde_json::from_slice(&body).unwrap_or(Value::Null),
            });
            stream.get_mut().write_all(answer.as_bytes()).unwrap();
        }
    });
    let mut client = Client::new(url, "sk_test").unwrap();
    client.retry.wait = Duration::from_millis(1);
    (client, requests)
}

fn answer(status: u16, headers: &str, body: &str) -> String {
    let length = body.len();
    format!(
        "HTTP/1.1 {status} X\r\nconnection: close\r\ncontent-length: {length}\r\n{headers}\r\n{body}"
    )
}

const LINK: &str = r#"{"id":1,"code":"one","host":"sho.rt","short_url":"https://sho.rt/one","url":"https://example.com/","status":"active","clicks":7,"expires_at":0,"has_password":false,"created_at":1798469762,"weight":1,"targets":[{"id":4,"url":"https://e.com/","country":"ID","device":null,"weight":1}],"recent":[]}"#;

#[tokio::test]
async fn shorten() {
    let (client, requests) = serve(vec![answer(201, "", LINK)]);
    let new = NewLink::new("https://example.com")
        .alias("one")
        .expires_at(UNIX_EPOCH + Duration::from_secs(1_900_000_000))
        .targets([Target::new("https://e.com").country("ID")])
        .request_id("r");
    let link = client.shorten(new).await.unwrap();
    assert_eq!((link.id, link.status), (1, Status::Active));
    assert_eq!((link.expires_at, link.targets[0].device), (None, None));
    let r = &requests.lock().unwrap()[0];
    assert_eq!(r.line, "post /api/v1/links http/1.1");
    assert!(r.head.contains("authorization: bearer sk_test"));
    assert_eq!(
        r.body,
        json!({"url": "https://example.com", "alias": "one", "expires_at": 1_900_000_000,
            "targets": {"items": [{"url": "https://e.com", "country": "ID"}]}, "request_id": "r"})
    );
}

#[tokio::test]
async fn tries_again_with_the_same_request_id() {
    let answers = vec![String::new(), answer(502, "", ""), answer(201, "", LINK)];
    let (client, requests) = serve(answers);
    client
        .shorten(NewLink::new("https://a.example"))
        .await
        .unwrap();
    let r = requests.lock().unwrap();
    assert_eq!(r.len(), 3);
    assert!(r[0].body["request_id"].is_string());
    assert_eq!(r[0].body, r[2].body);
}

#[tokio::test]
async fn what_is_tried_again() {
    let empty = |status| answer(status, "", "");
    for (name, delete, first, tries) in [
        ("busy", false, empty(503), 4),
        ("lost", false, String::new(), 4),
        ("wrong", false, empty(400), 1),
        ("broken", false, empty(500), 1),
        ("nonsense", false, answer(200, "", "<html>"), 1),
        (
            "long wait",
            false,
            answer(429, "retry-after: 3600\r\n", ""),
            1,
        ),
        ("delete, busy", true, empty(429), 4),
        ("delete, lost", true, String::new(), 1),
        ("delete, bad gateway", true, empty(502), 1),
    ] {
        let (client, requests) = serve(vec![first]);
        let failed = if delete {
            client.delete(1).await.is_err()
        } else {
            client.get(1).await.is_err()
        };
        assert!(failed, "{name}");
        assert_eq!(requests.lock().unwrap().len(), tries, "{name}");
    }
}

#[tokio::test]
async fn errors() {
    let body = r#"{"error":{"code":"conflict","message":"Taken.","fields":{"alias":"Taken."}}}"#;
    let (client, _) = serve(vec![answer(409, "", body)]);
    let Err(Error::Api(e)) = client.get(1).await else {
        panic!("no error")
    };
    assert_eq!((e.status, e.code), (409, Code::Conflict));
    assert_eq!(e.fields["alias"], "Taken.");

    let body = r#"{"error":{"code":"new_one","message":"New."}}"#;
    let (client, _) = serve(vec![answer(418, "", body)]);
    let e = client.get(1).await.unwrap_err();
    assert_eq!(
        (e.code(), e.to_string()),
        (Some(Code::Unknown), "New. (HTTP 418)".into())
    );

    let (client, requests) = serve(vec![answer(301, "location: https://sho.rt/\r\n", "")]);
    let e = client
        .shorten(NewLink::new("https://a.example"))
        .await
        .unwrap_err();
    assert!(e.to_string().contains("https://sho.rt/"), "{e}");
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn update_sends_only_changes() {
    let (client, requests) = serve(vec![answer(200, "", LINK)]);
    let removed = Changes::new().expires_at(None).no_password().targets([]);
    for (changes, sent) in [
        (Changes::new(), json!({})),
        (
            Changes::new().url("https://b.example"),
            json!({"url": "https://b.example"}),
        ),
        (
            removed,
            json!({"expires_at": 0, "password": "", "targets": {"items": []}}),
        ),
    ] {
        client.update(1, changes).await.unwrap();
        assert_eq!(requests.lock().unwrap().last().unwrap().body, sent);
    }
}

fn two_pages() -> Vec<String> {
    vec![
        answer(
            200,
            "",
            &format!(r#"{{"links":[{LINK},{LINK}],"next":"7.1"}}"#),
        ),
        answer(200, "", &format!(r#"{{"links":[{LINK}],"next":""}}"#)),
    ]
}

#[tokio::test]
async fn all_reads_every_page() {
    let (client, requests) = serve(two_pages());
    let mut links = client.all(ListOptions::new().query("a&b").sort(Sort::Clicks));
    let mut n = 0;
    while links.next().await.unwrap().is_some() {
        n += 1;
    }
    let r = requests.lock().unwrap();
    assert_eq!((n, r.len()), (3, 2));
    assert_eq!(
        r[0].line,
        "get /api/v1/links?query=a%26b&sort=clicks http/1.1"
    );
    assert!(r[1].line.contains("cursor=7.1"));
}

#[cfg(feature = "blocking")]
#[test]
fn blocking_reads_every_page() {
    let blocking = |client: &Client| {
        let url = client.base.as_str().trim_end_matches("api/v1/").to_owned();
        blocking::Client::new(url, "sk_test").unwrap()
    };
    let (client, requests) = serve(two_pages());
    let links: Result<Vec<Link>> = blocking(&client).all(ListOptions::new()).collect();
    assert_eq!(
        (links.unwrap().len(), requests.lock().unwrap().len()),
        (3, 2)
    );

    let (client, _) = serve(vec![answer(401, "", "")]);
    assert_eq!(blocking(&client).all(ListOptions::new()).count(), 1);
}

#[test]
fn settings() {
    for bad in [
        "",
        "sho.rt",
        "ftp://sho.rt",
        "https://",
        "https://sho.rt/?a=b",
        "https://sho.rt#a",
    ] {
        assert!(
            matches!(Client::new(bad, "sk_x"), Err(Error::Config(_))),
            "{bad}"
        );
    }
    for bad in ["", "sk_\n"] {
        assert!(
            matches!(Client::new("https://sho.rt", bad), Err(Error::Config(_))),
            "{bad:?}"
        );
    }
    let client = Client::new("https://sho.rt/", "sk_hidden").unwrap();
    assert_eq!(client.base.as_str(), "https://sho.rt/api/v1/");
    assert!(
        !format!(
            "{client:?} {:?}",
            Builder::new("https://sho.rt", "sk_hidden")
        )
        .contains("hidden")
    );
    let new = NewLink::new("https://a.example").password("hidden");
    assert!(!format!("{new:?} {:?}", Changes::new().password("hidden")).contains("hidden"));
}
