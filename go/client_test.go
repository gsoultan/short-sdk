package short

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"
)

type answer struct {
	status int
	body   string
	header map[string]string
}

type request struct {
	method, url, auth string
	body              map[string]any
}

// serve answers calls in turn, and records them. After the last answer it
// repeats that one.
func serve(t *testing.T, answers ...answer) (*Client, func() []request) {
	t.Helper()
	var got []request
	var mu sync.Mutex
	s := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		in := request{method: r.Method, url: r.URL.String(), auth: r.Header.Get("Authorization")}
		if data, _ := io.ReadAll(r.Body); len(data) > 0 {
			if err := json.Unmarshal(data, &in.body); err != nil {
				t.Errorf("body: %v", err)
			}
		}
		mu.Lock()
		defer mu.Unlock()
		a := answers[min(len(got), len(answers)-1)]
		got = append(got, in)
		if a.status == 0 {
			panic(http.ErrAbortHandler)
		}
		for k, v := range a.header {
			w.Header().Set(k, v)
		}
		w.WriteHeader(a.status)
		_, _ = io.WriteString(w, a.body)
	}))
	t.Cleanup(s.Close)
	c, err := New(s.URL+"/", "sk_test")
	if err != nil {
		t.Fatal(err)
	}
	c.wait = time.Millisecond
	return c, func() []request {
		mu.Lock()
		defer mu.Unlock()
		return slices.Clone(got)
	}
}

const oneLink = `{"id":1,"code":"one","host":"sho.rt","short_url":"https://sho.rt/one","url":"https://example.com/","status":"active","clicks":7,"expires_at":0,"has_password":false,"created_at":1798469762,"weight":1,"targets":[{"id":4,"url":"https://e.com/","country":"ID","device":null,"weight":1}],"recent":[]}`

func TestShorten(t *testing.T) {
	c, got := serve(t, answer{status: 201, body: oneLink})
	l, err := c.Shorten(t.Context(), NewLink{URL: "https://example.com", Alias: "one", ExpiresAt: time.Unix(1900000000, 0)})
	if err != nil {
		t.Fatal(err)
	}
	if l.ID != 1 || l.ShortURL != "https://sho.rt/one" || !l.ExpiresAt.IsZero() || l.CreatedAt.Unix() != 1798469762 ||
		len(l.Targets) != 1 || l.Targets[0].Country != "ID" || l.Targets[0].Device != "" {
		t.Errorf("link: %+v", l)
	}
	r := got()[0]
	if r.method != "POST" || r.url != "/api/v1/links" || r.auth != "Bearer sk_test" {
		t.Errorf("request: %+v", r)
	}
	if r.body["alias"] != "one" || r.body["expires_at"] != 1.9e9 || r.body["password"] != nil {
		t.Errorf("body: %v", r.body)
	}
}

func TestTryAgainWithTheSameRequestID(t *testing.T) {
	c, got := serve(t, answer{}, answer{status: 502}, answer{status: 201, body: oneLink})
	if _, err := c.Shorten(t.Context(), NewLink{URL: "https://example.com"}); err != nil {
		t.Fatal(err)
	}
	if len(got()) != 3 {
		t.Fatalf("%d tries", len(got()))
	}
	id := got()[0].body["request_id"]
	if id == "" || id == nil || id != got()[2].body["request_id"] {
		t.Errorf("request ids: %v", got())
	}
}

func TestWhatIsTriedAgain(t *testing.T) {
	get := func(c *Client) error { _, err := c.Get(context.Background(), 1); return err }
	remove := func(c *Client) error { return c.Delete(context.Background(), 1) }
	for name, tt := range map[string]struct {
		call  func(*Client) error
		first answer
		tries int
	}{
		"busy":             {get, answer{status: 503}, 4},
		"lost":             {get, answer{}, 4},
		"wrong":            {get, answer{status: 400}, 1},
		"broken":           {get, answer{status: 500}, 1},
		"nonsense":         {get, answer{status: 200, body: "<html>"}, 1},
		"long wait":        {get, answer{status: 429, header: map[string]string{"Retry-After": "3600"}}, 1},
		"delete, busy":     {remove, answer{status: 429}, 4},
		"delete, lost":     {remove, answer{}, 1},
		"delete, bad gate": {remove, answer{status: 502}, 1},
	} {
		t.Run(name, func(t *testing.T) {
			c, got := serve(t, tt.first)
			// A connection that was used before is tried again by net/http.
			c.http.Transport = &http.Transport{DisableKeepAlives: true}
			if err := tt.call(c); err == nil {
				t.Error("no error")
			}
			if len(got()) != tt.tries {
				t.Errorf("%d tries, not %d", len(got()), tt.tries)
			}
		})
	}
}

func TestCancelWhileWaiting(t *testing.T) {
	c, _ := serve(t, answer{status: 503})
	c.wait = 20 * time.Second
	ctx, cancel := context.WithTimeout(t.Context(), 50*time.Millisecond)
	defer cancel()
	_, err := c.Get(ctx, 1)
	var e *Error
	if !errors.Is(err, context.DeadlineExceeded) || !errors.As(err, &e) || e.Status != 503 {
		t.Errorf("error: %v", err)
	}
}

func TestErrors(t *testing.T) {
	c, _ := serve(t, answer{status: 409, body: `{"error":{"code":"conflict","message":"Taken.","fields":{"alias":"Taken."}}}`})
	_, err := c.Shorten(t.Context(), NewLink{})
	var e *Error
	if !errors.As(err, &e) || e.Status != 409 || e.Fields["alias"] != "Taken." || !errors.Is(err, ErrConflict) || errors.Is(err, ErrNotFound) {
		t.Errorf("error: %#v", err)
	}

	c, got := serve(t, answer{status: 301, header: map[string]string{"Location": "https://sho.rt/api/v1/links"}})
	_, err = c.Shorten(t.Context(), NewLink{})
	if err == nil || !strings.Contains(err.Error(), "https://sho.rt/") || len(got()) != 1 {
		t.Errorf("redirect: %v", err)
	}
}

func TestUpdateSendsOnlyChanges(t *testing.T) {
	c, got := serve(t, answer{status: 200, body: oneLink})
	for _, tt := range []struct {
		changes Changes
		want    string
	}{
		{Changes{}, `{}`},
		{Changes{URL: new("https://b.example")}, `{"url":"https://b.example"}`},
		{Changes{ExpiresAt: new(time.Time{}), Password: new(""), Targets: new([]Target(nil))},
			`{"expires_at":0,"password":"","targets":{"items":[]}}`},
	} {
		if _, err := c.Update(t.Context(), 1, tt.changes); err != nil {
			t.Fatal(err)
		}
		sent, _ := json.Marshal(got()[len(got())-1].body)
		if string(sent) != tt.want {
			t.Errorf("sent %s, not %s", sent, tt.want)
		}
	}
}

func TestAll(t *testing.T) {
	c, got := serve(t,
		answer{status: 200, body: `{"links":[` + oneLink + `,` + oneLink + `],"next":"7.1"}`},
		answer{status: 200, body: `{"links":[` + oneLink + `],"next":""}`},
	)
	n := 0
	for _, err := range c.All(t.Context(), ListOptions{Query: "a&b", Sort: SortClicks}) {
		if err != nil {
			t.Fatal(err)
		}
		n++
	}
	if n != 3 || got()[0].url != "/api/v1/links?query=a%26b&sort=clicks" || !strings.Contains(got()[1].url, "cursor=7.1") {
		t.Errorf("%d links from %+v", n, got())
	}

	c, _ = serve(t, answer{status: 401})
	n = 0
	for _, err := range c.All(t.Context(), ListOptions{}) {
		if n++; err == nil {
			t.Error("no error")
		}
	}
	if n != 1 {
		t.Errorf("went on %d times", n)
	}
}

func TestNew(t *testing.T) {
	for _, bad := range []string{"", "sho.rt", "ftp://sho.rt", "https://", "https://sho.rt/?a=b"} {
		if _, err := New(bad, "sk_x"); err == nil {
			t.Errorf("%q was taken", bad)
		}
	}
	if _, err := New("https://sho.rt", ""); err == nil {
		t.Error("an empty key was taken")
	}
}
