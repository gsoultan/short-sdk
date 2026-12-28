package short_test

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log"
	"net/http"
	"time"

	short "github.com/gsoultan/short-sdk/go"
)

func Example() {
	ctx := context.Background()
	client, err := short.New("https://sho.rt", "sk_…")
	if err != nil {
		log.Fatal(err)
	}
	link, err := client.Shorten(ctx, short.NewLink{
		URL:       "https://example.com/a/long/address",
		Alias:     "launch",
		ExpiresAt: time.Now().AddDate(0, 1, 0),
	})
	if errors.Is(err, short.ErrConflict) {
		log.Fatal("The alias is taken.")
	} else if err != nil {
		log.Fatal(err)
	}
	fmt.Println(link.ShortURL)
}

func ExampleParseWebhook() {
	const secret = "whsec_…"
	http.HandleFunc("POST /short", func(w http.ResponseWriter, r *http.Request) {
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
	})
}
