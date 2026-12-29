package short

import (
	"testing"
	"time"
)

func TestMetrics(t *testing.T) {
	c, got := serve(t, answer{status: 200, body: `{"samples":[{"at":1798469762123,"visits":1.5,"cpu":0.2,"memory":4096},{"at":1798469763123,"visits":0,"cpu":null}],
		"interval_ms":1000,"started_at":1798469000,"cores":4,"memory_total":8192,"database_bytes":1,"history_bytes":2,"clicks_dropped":3}`})
	m, err := c.Metrics(t.Context(), time.Time{})
	if err != nil {
		t.Fatal(err)
	}
	first, last := m.Samples[0], m.Samples[1]
	if first.Visits != 1.5 || *first.CPU != 0.2 || *first.Memory != 4096 || first.MachineCPU != nil || last.CPU != nil {
		t.Errorf("%+v", m.Samples)
	}
	if m.Interval != time.Second || m.StartedAt.Unix() != 1798469000 || m.Cores != 4 || *m.MemoryTotal != 8192 || m.DiskFree != nil ||
		m.DatabaseBytes != 1 || m.HistoryBytes != 2 || m.ClicksDropped != 3 {
		t.Errorf("%+v", m)
	}
	if _, err := c.Metrics(t.Context(), last.At); err != nil {
		t.Fatal(err)
	}
	if a, b := got()[0].url, got()[1].url; a != "/api/v1/metrics" || b != "/api/v1/metrics?after=1798469763123" {
		t.Errorf("asked %s and %s", a, b)
	}
}
