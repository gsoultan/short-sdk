package short

import (
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"time"
)

// SignatureHeader is the header of a webhook message with its signature.
const SignatureHeader = "X-Short-Signature"

// Values of Event.Type.
const (
	// EventMilestone is a link that reached 100, 1,000, 10,000 or 100,000
	// clicks.
	EventMilestone = "link.milestone"
	// EventTest is a test sent from the app.
	EventTest = "test"
)

// ErrSignature means a webhook message is not from the server, or is old.
var ErrSignature = errors.New("short: the webhook signature is wrong or old")

// How far a message's time may be from ours.
const signatureAge = 5 * time.Minute

// Event is a webhook message.
type Event struct {
	// ID is the same when a message is sent again, so remember it to
	// handle each only once.
	ID int64
	// Type is EventMilestone or EventTest. Ignore others: a newer server
	// may send more.
	Type      string
	CreatedAt time.Time
	// Link is the link it is about; nil for a test.
	Link *EventLink
	// Clicks is the milestone; zero for a test.
	Clicks int64
}

// EventLink is the link a webhook message is about.
type EventLink struct {
	ID       int64  `json:"id"`
	Code     string `json:"code"`
	ShortURL string `json:"short_url"`
}

// ParseWebhook checks that a webhook message came from the server and reads
// it. Give it the webhook's signing secret, the message's [SignatureHeader]
// and its body as it arrived. A message that is not signed with the secret,
// or not in the last five minutes, gives [ErrSignature].
func ParseWebhook(secret, signature string, body []byte) (*Event, error) {
	return parseWebhook(secret, signature, body, time.Now())
}

func parseWebhook(secret, signature string, body []byte, now time.Time) (*Event, error) {
	// Anyone can sign with an empty key.
	if secret == "" {
		return nil, errors.New("short: the webhook secret is empty")
	}
	var at, sum string
	for part := range strings.SplitSeq(signature, ",") {
		switch name, value, _ := strings.Cut(strings.TrimSpace(part), "="); name {
		case "t":
			at = value
		case "v1":
			sum = value
		}
	}
	sent, err := strconv.ParseInt(at, 10, 64)
	if err != nil {
		return nil, ErrSignature
	}
	got, err := hex.DecodeString(sum)
	if err != nil {
		return nil, ErrSignature
	}
	mac := hmac.New(sha256.New, []byte(secret))
	mac.Write([]byte(at + "."))
	mac.Write(body)
	if !hmac.Equal(got, mac.Sum(nil)) || now.Sub(time.Unix(sent, 0)).Abs() > signatureAge {
		return nil, ErrSignature
	}
	var w struct {
		ID        int64      `json:"id"`
		Event     string     `json:"event"`
		CreatedAt int64      `json:"created_at"`
		Link      *EventLink `json:"link"`
		Clicks    int64      `json:"clicks"`
	}
	if err := json.Unmarshal(body, &w); err != nil {
		return nil, fmt.Errorf("short: webhook message: %w", err)
	}
	return &Event{ID: w.ID, Type: w.Event, CreatedAt: fromUnix(w.CreatedAt), Link: w.Link, Clicks: w.Clicks}, nil
}
