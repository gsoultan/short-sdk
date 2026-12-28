// Package short is a client for the API of a short server, the URL
// shortener at https://github.com/gsoultan/short.
//
// Make a key under API keys in the app, then:
//
//	client, err := short.New("https://sho.rt", "sk_…")
//	link, err := client.Shorten(ctx, short.NewLink{URL: "https://example.com/a/long/address"})
//	fmt.Println(link.ShortURL)
//
// Calls that fail in passing are tried again; see [WithRetries].
package short

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math/rand/v2"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"time"
)

const (
	defaultTimeout = 30 * time.Second
	defaultRetries = 3
	firstWait      = 500 * time.Millisecond
	// A server that asks for a longer wait than this gets no second try.
	longestWait = 30 * time.Second
)

// Client calls one short server with one API key. Use one for the whole
// program: it is safe for concurrent use and keeps connections open.
type Client struct {
	base    string
	key     string
	http    http.Client
	retries int
	wait    time.Duration
}

// Option changes how a [Client] works.
type Option func(*Client)

// WithHTTPClient sends requests with a copy of hc, for a proxy, a
// certificate or a time limit of your own. Redirects are never followed.
func WithHTTPClient(hc *http.Client) Option {
	return func(c *Client) { c.http = *hc }
}

// WithRetries sets how often a call is tried again, 3 times unless set; 0
// turns it off.
//
// A call is tried again when the server is busy or cannot be reached, after
// a wait that doubles each time. That never makes a link twice. [Client.Delete]
// is tried again only when the server has said that it did nothing.
func WithRetries(n int) Option {
	return func(c *Client) { c.retries = max(n, 0) }
}

// New returns a client for the server at baseURL, such as "https://sho.rt",
// that uses an API key.
func New(baseURL, key string, opts ...Option) (*Client, error) {
	u, err := url.Parse(baseURL)
	if err != nil {
		return nil, fmt.Errorf("short: server address: %w", err)
	}
	if (u.Scheme != "https" && u.Scheme != "http") || u.Host == "" || u.RawQuery != "" || u.Fragment != "" {
		return nil, fmt.Errorf("short: server address %q is not like https://sho.rt", baseURL)
	}
	if key == "" {
		return nil, errors.New("short: the API key is empty")
	}
	c := &Client{
		base:    strings.TrimRight(baseURL, "/"),
		key:     key,
		http:    http.Client{Timeout: defaultTimeout},
		retries: defaultRetries,
		wait:    firstWait,
	}
	for _, o := range opts {
		o(c)
	}
	// Following one would turn a POST into a GET.
	c.http.CheckRedirect = func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }
	return c, nil
}

// String names the server, and leaves the key out of logs.
func (c *Client) String() string { return "short.Client(" + c.base + ")" }

// GoString is [Client.String].
func (c *Client) GoString() string { return c.String() }

type call struct {
	method string
	path   string
	query  url.Values
	body   any
	// Whether sending it twice does the same as sending it once.
	repeatable bool
}

func (c *Client) do(ctx context.Context, in call, out any) error {
	var body []byte
	if in.body != nil {
		var err error
		if body, err = json.Marshal(in.body); err != nil {
			return fmt.Errorf("short: %w", err)
		}
	}
	address := c.base + "/api/v1/" + in.path
	if len(in.query) > 0 {
		address += "?" + in.query.Encode()
	}
	for try := 0; ; try++ {
		asked, err := c.once(ctx, in.method, address, body, out)
		if err == nil {
			return nil
		}
		wait := max(asked, c.backoff(try))
		if try >= c.retries || wait > longestWait || ctx.Err() != nil || !worthRetrying(err, in.repeatable) {
			return err
		}
		timer := time.NewTimer(wait)
		select {
		case <-ctx.Done():
			timer.Stop()
			return fmt.Errorf("short: %w; the last try: %w", ctx.Err(), err)
		case <-timer.C:
		}
	}
}

// once sends a request. The duration is how long the server asked to wait.
func (c *Client) once(ctx context.Context, method, address string, body []byte, out any) (time.Duration, error) {
	req, err := http.NewRequestWithContext(ctx, method, address, bytes.NewReader(body))
	if err != nil {
		return 0, fmt.Errorf("short: %w", err)
	}
	req.Header.Set("Authorization", "Bearer "+c.key)
	req.Header.Set("Accept", "application/json")
	req.Header.Set("User-Agent", "short-sdk-go")
	if body != nil {
		req.Header.Set("Content-Type", "application/json")
	}
	resp, err := c.http.Do(req)
	if err != nil {
		return 0, &transportError{err}
	}
	defer resp.Body.Close()
	data, err := io.ReadAll(resp.Body)
	if err != nil {
		return 0, &transportError{err}
	}
	if resp.StatusCode < 200 || resp.StatusCode > 299 {
		seconds, _ := strconv.Atoi(resp.Header.Get("Retry-After"))
		return time.Duration(max(seconds, 0)) * time.Second, readError(resp, data)
	}
	if out == nil {
		return 0, nil
	}
	if err := json.Unmarshal(data, out); err != nil {
		return 0, fmt.Errorf("short: the answer is not from a short server: %w", err)
	}
	return 0, nil
}

// backoff is the wait after a failed try: twice the one before, and up to
// half of it at random, so that clients do not all come back at once.
func (c *Client) backoff(try int) time.Duration {
	wait := min(c.wait<<min(try, 10), longestWait)
	return wait - rand.N(wait/2+1)
}

func worthRetrying(err error, repeatable bool) bool {
	if e, ok := errors.AsType[*Error](err); ok {
		switch e.Status {
		case http.StatusTooManyRequests, http.StatusServiceUnavailable:
			return true
		case http.StatusBadGateway, http.StatusGatewayTimeout:
			return repeatable
		}
		return false
	}
	// Anything else is an answer that made no sense.
	_, lost := errors.AsType[*transportError](err)
	return lost && repeatable
}
