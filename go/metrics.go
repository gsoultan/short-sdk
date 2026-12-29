package short

import (
	"context"
	"encoding/json"
	"net/http"
	"net/url"
	"strconv"
	"time"
)

// Metrics are what the server uses of its machine. A nil field is one that
// the server cannot tell, as is common outside Linux.
type Metrics struct {
	// Samples has the last few minutes, oldest first.
	Samples []Sample
	// Interval is the time between two samples.
	Interval time.Duration
	// StartedAt is when the server started.
	StartedAt time.Time
	// Cores is how many processor cores the machine has.
	Cores int
	// MemoryTotal is the machine's memory in bytes.
	MemoryTotal *int64
	// DiskFree and DiskTotal are bytes of the disk with the server's data.
	DiskFree  *int64
	DiskTotal *int64
	// DatabaseBytes and HistoryBytes are the sizes of the links and of the
	// click history on disk.
	DatabaseBytes int64
	HistoryBytes  int64
	// ClicksDropped counts the clicks that were not recorded since the
	// start, because there were too many at once.
	ClicksDropped int64
}

// UnmarshalJSON reads metrics as the server writes them.
func (m *Metrics) UnmarshalJSON(data []byte) error {
	var w struct {
		Samples       []Sample `json:"samples"`
		IntervalMS    int64    `json:"interval_ms"`
		StartedAt     int64    `json:"started_at"`
		Cores         int      `json:"cores"`
		MemoryTotal   *int64   `json:"memory_total"`
		DiskFree      *int64   `json:"disk_free"`
		DiskTotal     *int64   `json:"disk_total"`
		DatabaseBytes int64    `json:"database_bytes"`
		HistoryBytes  int64    `json:"history_bytes"`
		ClicksDropped int64    `json:"clicks_dropped"`
	}
	if err := json.Unmarshal(data, &w); err != nil {
		return err
	}
	*m = Metrics{
		Samples: w.Samples, Interval: time.Duration(w.IntervalMS) * time.Millisecond,
		StartedAt: fromUnix(w.StartedAt), Cores: w.Cores, MemoryTotal: w.MemoryTotal,
		DiskFree: w.DiskFree, DiskTotal: w.DiskTotal, DatabaseBytes: w.DatabaseBytes,
		HistoryBytes: w.HistoryBytes, ClicksDropped: w.ClicksDropped,
	}
	return nil
}

// Sample is what the server used at one moment. A nil field is one that the
// server cannot tell.
type Sample struct {
	At time.Time
	// Visits is how many visits there were each second.
	Visits float64
	// CPU is the server's share of all cores, in percent.
	CPU *float64
	// MachineCPU is the share that everything on the machine uses.
	MachineCPU *float64
	// Memory is the bytes the server uses.
	Memory *int64
	// MachineMemory is the bytes that everything on the machine uses.
	MachineMemory *int64
}

// UnmarshalJSON reads a sample as the server writes it.
func (s *Sample) UnmarshalJSON(data []byte) error {
	var w struct {
		At            int64    `json:"at"`
		Visits        float64  `json:"visits"`
		CPU           *float64 `json:"cpu"`
		MachineCPU    *float64 `json:"machine_cpu"`
		Memory        *int64   `json:"memory"`
		MachineMemory *int64   `json:"machine_memory"`
	}
	if err := json.Unmarshal(data, &w); err != nil {
		return err
	}
	*s = Sample{
		At: time.UnixMilli(w.At), Visits: w.Visits, CPU: w.CPU, MachineCPU: w.MachineCPU,
		Memory: w.Memory, MachineMemory: w.MachineMemory,
	}
	return nil
}

// Metrics reads what the server uses of its machine. It has the samples
// after a moment, or all the server still has for the zero time. To follow
// them live, call it once every Metrics.Interval with the At of the newest
// sample you have.
//
// It needs the key of an administrator, with the permission for metrics.
func (c *Client) Metrics(ctx context.Context, after time.Time) (*Metrics, error) {
	q := url.Values{}
	if !after.IsZero() {
		q.Set("after", strconv.FormatInt(after.UnixMilli(), 10))
	}
	return fetch[Metrics](ctx, c, call{method: http.MethodGet, path: "metrics", query: q, repeatable: true})
}
