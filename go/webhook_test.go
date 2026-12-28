package short

import (
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"testing"
	"time"
)

func TestParseWebhook(t *testing.T) {
	// The signature the server's own test has for "{}".
	const known = "t=1700000000,v1=be8cb8325f2202445260a855532f967e30ad2a9394ce28da66ee02880ddcb661"
	at := time.Unix(1700000000, 0)
	if _, err := parseWebhook("whsec_x", known, []byte("{}"), at.Add(4*time.Minute)); err != nil {
		t.Error(err)
	}
	for name, tt := range map[string]struct {
		secret, signature, body string
		now                     time.Time
	}{
		"other secret": {"whsec_y", known, "{}", at},
		"other body":   {"whsec_x", known, "{ }", at},
		"other time":   {"whsec_x", "t=1700000001" + known[12:], "{}", at},
		"old":          {"whsec_x", known, "{}", at.Add(6 * time.Minute)},
		"early":        {"whsec_x", known, "{}", at.Add(-6 * time.Minute)},
		"no signature": {"whsec_x", "", "{}", at},
		"no sum":       {"whsec_x", "t=1700000000", "{}", at},
		"not hex":      {"whsec_x", "t=1700000000,v1=zz", "{}", at},
	} {
		if _, err := parseWebhook(tt.secret, tt.signature, []byte(tt.body), tt.now); !errors.Is(err, ErrSignature) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if _, err := ParseWebhook("", known, []byte("{}")); err == nil {
		t.Error("an empty secret was taken")
	}

	body := `{"id":7,"event":"link.milestone","created_at":1700000000,"link":{"id":3,"code":"launch","short_url":"https://sho.rt/launch"},"clicks":1000}`
	mac := hmac.New(sha256.New, []byte("whsec_x"))
	mac.Write([]byte("1700000000." + body))
	e, err := parseWebhook("whsec_x", "t=1700000000,v1="+hex.EncodeToString(mac.Sum(nil)), []byte(body), at)
	if err != nil {
		t.Fatal(err)
	}
	if e.ID != 7 || e.Type != EventMilestone || e.Link.Code != "launch" || e.Clicks != 1000 || !e.CreatedAt.Equal(at) {
		t.Errorf("event: %+v", e)
	}
}
