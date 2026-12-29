# short for Go

A client for the API of [short](https://github.com/gsoultan/short), the URL
shortener you run yourself.

```sh
go get github.com/gsoultan/short-sdk/go
```

```go
import short "github.com/gsoultan/short-sdk/go"

client, err := short.New("https://sho.rt", os.Getenv("SHORT_KEY"))
if err != nil {
	return err
}
link, err := client.Shorten(ctx, short.NewLink{
	URL:       "https://example.com/a/long/address",
	Alias:     "launch",
	ExpiresAt: time.Now().AddDate(0, 1, 0),
})
if errors.Is(err, short.ErrConflict) {
	// The alias is taken.
}
```

Make the key under API keys in the app.

## Calls

| | |
| --- | --- |
| `Shorten` | Make a link |
| `Import` | Make up to 200 links |
| `All`, `List` | Go through all links, or read one page |
| `Get`, `Update`, `Delete` | Read, change or delete one |
| `Stats` | Read its clicks |
| `QRCode` | Draw its QR code, as SVG |
| `AllUsers`, `ListUsers` | Go through all users, or read one page |
| `AddUser`, `SetRole` | Add someone, or change what they may do |
| `RemoveUser`, `RestoreUser` | Remove someone, or bring them back |
| `ResetPassword` | Give someone a new password |
| `Metrics` | Read the server's CPU, memory, disk and visits |

The calls for users and `Metrics` need the key of an administrator, with the
permission for each.

Follow the metrics live:

```go
var last time.Time
for {
	m, err := client.Metrics(ctx, last)
	if err != nil {
		return err
	}
	for _, s := range m.Samples {
		fmt.Println(s.At, s.Visits)
		last = s.At
	}
	time.Sleep(m.Interval)
}
```

`Update` changes only what is set:

```go
client.Update(ctx, link.ID, short.Changes{
	URL:       new("https://example.com/new"),
	ExpiresAt: new(time.Time{}), // never
})
```

Send people elsewhere by country or device, or split them:

```go
short.NewLink{
	URL: "https://example.com",
	Targets: []short.Target{
		{URL: "https://example.com/id", Country: "ID"},
		{URL: "https://apps.example.com", Device: short.Phone},
		{URL: "https://example.com/b", Weight: 1}, // half of the others
	},
}
```

## Errors

An answer that says no is a `*short.Error`, with a message fit to show people
and the problem with each field. Compare it with `short.ErrNotFound` and the
others.

A call is tried again up to 3 times when the server is busy or cannot be
reached. To repeat a `Shorten` after your program restarts, give it a
`RequestID` of your own.

## Webhooks

```go
func handle(w http.ResponseWriter, r *http.Request) {
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, 1<<20))
	if err != nil {
		return
	}
	event, err := short.ParseWebhook(secret, r.Header.Get(short.SignatureHeader), body)
	if err != nil {
		http.Error(w, "bad signature", http.StatusBadRequest)
		return
	}
	if event.Type == short.EventMilestone {
		log.Printf("%s reached %d clicks", event.Link.ShortURL, event.Clicks)
	}
}
```

The same message can arrive twice, with the same `event.ID`.
