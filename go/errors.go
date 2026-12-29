package short

import (
	"encoding/json"
	"fmt"
	"net/http"
)

// What [errors.Is] can compare an error of a call with.
var (
	// ErrInvalid means something in the request is wrong. Error.Fields says
	// what.
	ErrInvalid = &Error{Code: "invalid"}
	// ErrUnauthorized means the API key is wrong or was turned off.
	ErrUnauthorized = &Error{Code: "unauthorized"}
	// ErrForbidden means the key may not do this.
	ErrForbidden = &Error{Code: "forbidden"}
	// ErrNotFound means there is no such link or user.
	ErrNotFound = &Error{Code: "not_found"}
	// ErrConflict means the alias or a user's address is taken, or that the
	// user cannot be changed this way.
	ErrConflict = &Error{Code: "conflict"}
	// ErrRateLimited means there were too many calls. Wait a minute.
	ErrRateLimited = &Error{Code: "rate_limited"}
)

// Error is an answer that says a call failed. Get it with [errors.As], or
// compare with [ErrNotFound] and the others with [errors.Is].
type Error struct {
	// Status is the HTTP status.
	Status int
	// Code is the kind of failure, such as "not_found". It is empty when
	// the answer came from something else, such as a proxy.
	Code string
	// Message says what went wrong, in words fit to show people.
	Message string
	// Fields has the problem with each field that had one, such as "alias".
	Fields map[string]string
}

func (e *Error) Error() string {
	if e.Code == "" {
		return fmt.Sprintf("short: %s (HTTP %d)", e.Message, e.Status)
	}
	return fmt.Sprintf("short: %s: %s", e.Code, e.Message)
}

// Is reports whether target is an *Error with the same code.
func (e *Error) Is(target error) bool {
	t, ok := target.(*Error)
	return ok && t.Code != "" && t.Code == e.Code
}

func readError(resp *http.Response, body []byte) *Error {
	var answer struct {
		Error struct {
			Code    string            `json:"code"`
			Message string            `json:"message"`
			Fields  map[string]string `json:"fields"`
		} `json:"error"`
	}
	e := &Error{Status: resp.StatusCode}
	if json.Unmarshal(body, &answer) == nil && answer.Error.Code != "" {
		e.Code, e.Message, e.Fields = answer.Error.Code, answer.Error.Message, answer.Error.Fields
		return e
	}
	e.Message = http.StatusText(resp.StatusCode)
	if to := resp.Header.Get("Location"); to != "" {
		e.Message = "the server's address redirects to " + to + "; use the address it leads to"
	}
	return e
}

// transportError is a request that got no whole answer.
type transportError struct{ err error }

func (e *transportError) Error() string { return "short: " + e.err.Error() }
func (e *transportError) Unwrap() error { return e.err }
