# short-sdk

Clients for the API of [short](https://github.com/gsoultan/short), the URL
shortener you run yourself.

| | |
| --- | --- |
| [Go](go) | No dependencies. Go 1.26 or later. |
| [Rust](rust) | Async on [kinetio](https://github.com/gsoultan/kinetio), without Tokio. Rust 1.88 or later. |

Both do the same:

- Make, import, list, read, change and delete links, read their clicks, and
  draw their QR codes.
- Try again when the server is busy or cannot be reached, without ever making
  a link twice.
- Check and read webhook messages.

You need an API key, from API keys in the app. A key is only for links:
domains, webhooks and settings are changed in the app.

## Develop

```sh
(cd go && go test ./...)
(cd rust && cargo test)

# Against a real server, built from the short repository:
test/live.sh ../short/target/debug/short go test -C go -run Live -v .
test/live.sh ../short/target/debug/short cargo test --manifest-path rust/Cargo.toml --test live
```

`test/live.sh` needs `curl` and `jq`.

### Release

Each has its own version. For Go it is the tag, which starts with the folder:

```sh
git tag go/v0.1.0 && git push origin go/v0.1.0
```

For Rust it is in `rust/Cargo.toml`:

```sh
(cd rust && cargo publish)
```

## Licence

[MIT](LICENSE)
