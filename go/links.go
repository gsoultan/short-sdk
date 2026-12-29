package short

import (
	"context"
	"crypto/rand"
	"encoding/json"
	"iter"
	"net/http"
	"net/url"
	"strconv"
	"time"
)

// MaxImport is the most links one [Client.Import] takes.
const MaxImport = 200

// Values of Link.Status and ListOptions.Status.
const (
	StatusActive  = "active"
	StatusExpired = "expired"
	StatusBlocked = "blocked"
)

// Values of Target.Device.
const (
	Phone    = "phone"
	Tablet   = "tablet"
	Computer = "computer"
)

// Values of ListOptions.Sort.
const (
	SortNewest = "newest"
	SortClicks = "clicks"
)

// Link is a short link.
type Link struct {
	ID int64
	// Code is the part after the slash.
	Code string
	// Host is the domain it is on.
	Host string
	// ShortURL is the whole short address.
	ShortURL string
	// URL is where it leads.
	URL string
	// Status is StatusActive, StatusExpired or StatusBlocked.
	Status string
	// Clicks counts every click so far.
	Clicks int64
	// ExpiresAt is when it stops working; zero for never.
	ExpiresAt   time.Time
	HasPassword bool
	CreatedAt   time.Time
	// Weight is URL's share of an A/B split.
	Weight int
	// Targets are country and device rules, and the other sides of an A/B
	// split.
	Targets []Target
	// Recent has the clicks on each of the last 14 days (UTC), oldest
	// first. Only links from a list have it.
	Recent []int64
}

// UnmarshalJSON reads a link as the server writes it.
func (l *Link) UnmarshalJSON(data []byte) error {
	var w struct {
		ID          int64    `json:"id"`
		Code        string   `json:"code"`
		Host        string   `json:"host"`
		ShortURL    string   `json:"short_url"`
		URL         string   `json:"url"`
		Status      string   `json:"status"`
		Clicks      int64    `json:"clicks"`
		ExpiresAt   int64    `json:"expires_at"`
		HasPassword bool     `json:"has_password"`
		CreatedAt   int64    `json:"created_at"`
		Weight      int      `json:"weight"`
		Targets     []Target `json:"targets"`
		Recent      []int64  `json:"recent"`
	}
	if err := json.Unmarshal(data, &w); err != nil {
		return err
	}
	*l = Link{
		ID: w.ID, Code: w.Code, Host: w.Host, ShortURL: w.ShortURL, URL: w.URL,
		Status: w.Status, Clicks: w.Clicks, ExpiresAt: fromUnix(w.ExpiresAt),
		HasPassword: w.HasPassword, CreatedAt: fromUnix(w.CreatedAt),
		Weight: w.Weight, Targets: w.Targets, Recent: w.Recent,
	}
	return nil
}

// Target is another address a link can lead to. With a Country or Device it
// is a rule: visitors who match go there. With neither it is a side of an
// A/B split.
type Target struct {
	// ID is the server's; zero for a new one. Keep it in an update to keep
	// the target's click counts.
	ID  int64  `json:"id,omitempty"`
	URL string `json:"url"`
	// Country is a code such as "ID"; empty for any.
	Country string `json:"country,omitempty"`
	// Device is Phone, Tablet or Computer; empty for any.
	Device string `json:"device,omitempty"`
	// Weight is its share of an A/B split, from 1 to 1,000; zero is 1.
	Weight int `json:"weight,omitempty"`
}

// NewLink is a link to make. Only URL is needed.
type NewLink struct {
	URL string
	// Alias is an ending of your own; empty for a random one.
	Alias string
	// Host is one of your verified domains; empty for the main one.
	Host string
	// ExpiresAt is when it stops working; zero for never.
	ExpiresAt time.Time
	// Password is what visitors must enter; empty for none.
	Password string
	// Weight is URL's share of an A/B split, from 1 to 1,000; zero is 1.
	Weight  int
	Targets []Target
	// RequestID is your own name for this request, at most 64 characters.
	// Sending it again returns the link it made before. Set it to repeat a
	// call after your program restarts; without one, each call makes a new
	// link.
	RequestID string
}

type targetList struct {
	Items []Target `json:"items"`
}

type newLink struct {
	URL       string      `json:"url"`
	Alias     string      `json:"alias,omitempty"`
	Host      string      `json:"host,omitempty"`
	ExpiresAt int64       `json:"expires_at,omitempty"`
	Password  string      `json:"password,omitempty"`
	Weight    int         `json:"weight,omitempty"`
	Targets   *targetList `json:"targets,omitempty"`
	RequestID string      `json:"request_id"`
}

func (n NewLink) wire() newLink {
	w := newLink{
		URL: n.URL, Alias: n.Alias, Host: n.Host, ExpiresAt: toUnix(n.ExpiresAt),
		Password: n.Password, Weight: n.Weight, RequestID: n.RequestID,
	}
	if len(n.Targets) > 0 {
		w.Targets = &targetList{n.Targets}
	}
	if w.RequestID == "" {
		// What makes it safe to try again.
		w.RequestID = rand.Text()
	}
	return w
}

// Changes are what to change about a link. A nil field stays as it is; set
// one with new, as in Changes{Password: new("secret")}.
type Changes struct {
	URL *string
	// ExpiresAt is the new end; the zero time removes it.
	ExpiresAt *time.Time
	// Password is the new password; "" removes it.
	Password *string
	Weight   *int
	// Targets replaces all targets; an empty slice removes them.
	Targets *[]Target
}

// ListOptions narrow and order a list of links. The zero value lists all,
// newest first.
type ListOptions struct {
	// Query keeps only links whose code or address contains it.
	Query string
	// Status keeps only links with this status.
	Status string
	// Sort is SortNewest or SortClicks.
	Sort string
	// Limit is how many links a page has, at most 200; zero for 50.
	Limit int
	// Cursor is Page.Next of the page before.
	Cursor string
}

// Page is a part of a list.
type Page struct {
	Links []Link `json:"links"`
	// Next is the cursor of the next page; empty on the last.
	Next string `json:"next"`
}

// ImportResult is what became of one imported link.
type ImportResult struct {
	// ShortURL is its short address, when it worked.
	ShortURL string `json:"short_url"`
	// Error is what was wrong, when it did not.
	Error string `json:"error"`
}

// Shorten makes a short link.
func (c *Client) Shorten(ctx context.Context, link NewLink) (*Link, error) {
	return fetch[Link](ctx, c, call{method: http.MethodPost, path: "links", body: link.wire(), repeatable: true})
}

// Import makes up to [MaxImport] links. The results are in the order of
// links, and one that fails does not stop the others, so look at each
// Error.
func (c *Client) Import(ctx context.Context, links []NewLink) ([]ImportResult, error) {
	body := struct {
		Links []newLink `json:"links"`
	}{make([]newLink, len(links))}
	for i, l := range links {
		body.Links[i] = l.wire()
	}
	out, err := fetch[struct {
		Rows []ImportResult `json:"rows"`
	}](ctx, c, call{method: http.MethodPost, path: "links/import", body: body, repeatable: true})
	if err != nil {
		return nil, err
	}
	return out.Rows, nil
}

// Get reads a link.
func (c *Client) Get(ctx context.Context, id int64) (*Link, error) {
	return fetch[Link](ctx, c, call{method: http.MethodGet, path: linkPath(id), repeatable: true})
}

// Update changes a link and returns it as it is now.
func (c *Client) Update(ctx context.Context, id int64, changes Changes) (*Link, error) {
	body := struct {
		URL       *string     `json:"url,omitempty"`
		ExpiresAt *int64      `json:"expires_at,omitempty"`
		Password  *string     `json:"password,omitempty"`
		Weight    *int        `json:"weight,omitempty"`
		Targets   *targetList `json:"targets,omitempty"`
	}{URL: changes.URL, Password: changes.Password, Weight: changes.Weight}
	if changes.ExpiresAt != nil {
		body.ExpiresAt = new(toUnix(*changes.ExpiresAt))
	}
	if changes.Targets != nil {
		// Never null, which would leave them as they are.
		body.Targets = &targetList{append([]Target{}, *changes.Targets...)}
	}
	return fetch[Link](ctx, c, call{method: http.MethodPatch, path: linkPath(id), body: body, repeatable: true})
}

// Delete deletes a link. It can be brought back in the app for a day.
func (c *Client) Delete(ctx context.Context, id int64) error {
	return c.do(ctx, call{method: http.MethodDelete, path: linkPath(id)}, nil)
}

// List reads one page of the account's links. [Client.All] reads them all.
func (c *Client) List(ctx context.Context, opts ListOptions) (*Page, error) {
	q := url.Values{}
	set := func(name, value string) {
		if value != "" {
			q.Set(name, value)
		}
	}
	set("query", opts.Query)
	set("status", opts.Status)
	set("sort", opts.Sort)
	set("cursor", opts.Cursor)
	if opts.Limit != 0 {
		q.Set("limit", strconv.Itoa(opts.Limit))
	}
	return fetch[Page](ctx, c, call{method: http.MethodGet, path: "links", query: q, repeatable: true})
}

// All goes through the account's links, reading pages as they are needed.
// It ends after the first error.
//
//	for link, err := range client.All(ctx, short.ListOptions{}) {
//		if err != nil {
//			return err
//		}
//		fmt.Println(link.ShortURL, link.Clicks)
//	}
func (c *Client) All(ctx context.Context, opts ListOptions) iter.Seq2[Link, error] {
	return pages(opts.Cursor, func(cursor string) ([]Link, string, error) {
		opts := opts
		opts.Cursor = cursor
		page, err := c.List(ctx, opts)
		if err != nil {
			return nil, "", err
		}
		return page.Links, page.Next, nil
	})
}

// pages goes through a list, reading the page at each cursor when it gets
// there.
func pages[T any](cursor string, read func(cursor string) ([]T, string, error)) iter.Seq2[T, error] {
	return func(yield func(T, error) bool) {
		for next := cursor; ; {
			items, after, err := read(next)
			if err != nil {
				var none T
				yield(none, err)
				return
			}
			for _, item := range items {
				if !yield(item, nil) {
					return
				}
			}
			if after == "" {
				return
			}
			next = after
		}
	}
}

// QRCode draws the QR code of a link, as an SVG document. The host may be
// empty for the main domain.
func (c *Client) QRCode(ctx context.Context, code, host string) (string, error) {
	q := url.Values{"code": {code}}
	if host != "" {
		q.Set("host", host)
	}
	out, err := fetch[struct {
		SVG string `json:"svg"`
	}](ctx, c, call{method: http.MethodGet, path: "qr", query: q, repeatable: true})
	if err != nil {
		return "", err
	}
	return out.SVG, nil
}

func fetch[T any](ctx context.Context, c *Client, in call) (*T, error) {
	out := new(T)
	if err := c.do(ctx, in, out); err != nil {
		return nil, err
	}
	return out, nil
}

func linkPath(id int64) string { return "links/" + strconv.FormatInt(id, 10) }

func fromUnix(s int64) time.Time {
	if s == 0 {
		return time.Time{}
	}
	return time.Unix(s, 0)
}

func toUnix(t time.Time) int64 {
	if t.IsZero() {
		return 0
	}
	return t.Unix()
}
