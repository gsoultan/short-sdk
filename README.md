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

Each SDK has its own version and its own tag, which starts with its folder.

- **Go:** the tag is the release. `git tag go/v0.1.0 && git push origin go/v0.1.0`
- **Rust:** set `version` in `rust/Cargo.toml` and merge that. Then
  `git tag rust/v0.1.0 && git push origin rust/v0.1.0` runs the tests and
  publishes to crates.io.

A release made on GitHub with such a tag does the same. A published version
cannot be changed or taken back, in either language.

The first Rust version needs a [crates.io token](https://crates.io/settings/tokens)
that may publish new crates, saved as a repository secret named
`CARGO_REGISTRY_TOKEN`. After it, you can add this repository as a
[trusted publisher](https://crates.io/docs/trusted-publishing) in the crate's
settings, with the workflow `release.yml` and the environment `release`, and
delete the secret and the token.

## Licence

[MIT](LICENSE)
