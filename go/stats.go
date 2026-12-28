package short

import (
	"context"
	"encoding/json"
	"net/http"
	"net/url"
	"strconv"
	"time"
)

// Stats are the clicks of one link over a period.
type Stats struct {
	Clicks int64 `json:"clicks"`
	// Visitors counts different visitors.
	Visitors int64 `json:"visitors"`
	// Days has every day of the period, oldest first.
	Days []Day `json:"days"`
	// The rest have the most clicked first.

	// Referrers are the sites the clicks came from.
	Referrers []Share `json:"referrers"`
	// Countries are codes such as "ID".
	Countries []Share `json:"countries"`
	// Devices are Phone, Tablet and Computer.
	Devices  []Share `json:"devices"`
	Browsers []Share `json:"browsers"`
	// Targets are the addresses of the link.
	Targets []TargetClicks `json:"targets"`
}

// Day is the clicks on one day.
type Day struct {
	// Start is the start of the day in UTC.
	Start  time.Time
	Clicks int64
}

// UnmarshalJSON reads a day as the server writes it.
func (d *Day) UnmarshalJSON(data []byte) error {
	var w struct {
		Start  int64 `json:"start"`
		Clicks int64 `json:"clicks"`
	}
	if err := json.Unmarshal(data, &w); err != nil {
		return err
	}
	*d = Day{Start: time.Unix(w.Start, 0).UTC(), Clicks: w.Clicks}
	return nil
}

// Share is how many clicks had one value, such as one country.
type Share struct {
	// Name is the value; empty when it is not known.
	Name   string `json:"name"`
	Clicks int64  `json:"clicks"`
}

// TargetClicks is how many clicks went to one address of a link.
type TargetClicks struct {
	// TargetID is Target.ID; zero for the link's own URL.
	TargetID int64 `json:"target_id"`
	Clicks   int64 `json:"clicks"`
	Visitors int64 `json:"visitors"`
}

// Stats reads the clicks of a link over some days, ending today (UTC): 1 to
// 730, or 0 for 30. The period is shorter if the account keeps clicks for
// less long.
func (c *Client) Stats(ctx context.Context, id int64, days int) (*Stats, error) {
	return fetch[Stats](ctx, c, call{
		method: http.MethodGet, path: linkPath(id) + "/stats",
		query: url.Values{"days": {strconv.Itoa(days)}}, repeatable: true,
	})
}
