package short

import (
	"errors"
	"os"
	"strings"
	"testing"
	"time"
)

// TestLive runs against a real server. test/live.sh starts one.
func TestLive(t *testing.T) {
	address, key := os.Getenv("SHORT_URL"), os.Getenv("SHORT_KEY")
	if address == "" {
		t.Skip("SHORT_URL is not set")
	}
	c, err := New(address, key)
	if err != nil {
		t.Fatal(err)
	}
	ctx := t.Context()
	must := func(err error) {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
	}

	end := time.Now().Add(time.Hour).Truncate(time.Second)
	in := NewLink{
		URL: "https://example.com/go", Alias: "go-sdk", ExpiresAt: end, Password: "secret", RequestID: "go-1",
		Targets: []Target{{URL: "https://id.example", Country: "ID", Device: Phone}, {URL: "https://b.example", Weight: 3}},
	}
	made, err := c.Shorten(ctx, in)
	must(err)
	if made.ShortURL != address+"/go-sdk" || !made.HasPassword || !made.ExpiresAt.Equal(end) || made.Status != StatusActive ||
		len(made.Targets) != 2 || made.Targets[0].Device != Phone || made.Targets[1].Weight != 3 {
		t.Errorf("made: %+v", made)
	}
	again, err := c.Shorten(ctx, in)
	must(err)
	if again.ID != made.ID {
		t.Error("the same request made another link")
	}

	in.RequestID = ""
	_, err = c.Shorten(ctx, in)
	var e *Error
	if !errors.Is(err, ErrConflict) || !errors.As(err, &e) || e.Fields["alias"] == "" {
		t.Errorf("a taken alias: %v", err)
	}
	if _, err = c.Shorten(ctx, NewLink{URL: "ftp://example.com"}); !errors.Is(err, ErrInvalid) {
		t.Errorf("a bad address: %v", err)
	}

	changed, err := c.Update(ctx, made.ID, Changes{URL: new("https://example.com/new"), ExpiresAt: new(time.Time{})})
	must(err)
	if changed.URL != "https://example.com/new" || !changed.ExpiresAt.IsZero() || !changed.HasPassword || len(changed.Targets) != 2 {
		t.Errorf("changed: %+v", changed)
	}
	_, err = c.Update(ctx, made.ID, Changes{Password: new(""), Targets: new([]Target{})})
	must(err)
	got, err := c.Get(ctx, made.ID)
	must(err)
	if got.HasPassword || len(got.Targets) != 0 {
		t.Errorf("got: %+v", got)
	}

	rows, err := c.Import(ctx, []NewLink{{URL: "https://example.com/go-1"}, {URL: "nonsense://"}, {URL: "https://example.com/go-2"}})
	must(err)
	if len(rows) != 3 || rows[0].ShortURL == "" || rows[1].Error == "" || rows[2].Error != "" {
		t.Errorf("imported: %+v", rows)
	}

	n := 0
	for l, err := range c.All(ctx, ListOptions{Query: "example.com/go-", Limit: 1}) {
		must(err)
		if n++; len(l.Recent) != 14 {
			t.Errorf("listed: %+v", l)
		}
	}
	if n != 2 {
		t.Errorf("%d links listed", n)
	}

	stats, err := c.Stats(ctx, made.ID, 7)
	must(err)
	if len(stats.Days) != 7 || stats.Days[6].Start.IsZero() {
		t.Errorf("stats: %+v", stats)
	}
	svg, err := c.QRCode(ctx, "go-sdk", "")
	must(err)
	if !strings.Contains(svg, "<svg") {
		t.Errorf("QR code: %.80s", svg)
	}

	must(c.Delete(ctx, made.ID))
	if _, err = c.Get(ctx, made.ID); !errors.Is(err, ErrNotFound) {
		t.Errorf("a deleted link: %v", err)
	}
	wrong, err := New(address, "sk_wrong")
	must(err)
	if _, err = wrong.List(ctx, ListOptions{}); !errors.Is(err, ErrUnauthorized) {
		t.Errorf("a wrong key: %v", err)
	}
}
