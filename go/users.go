package short

import (
	"context"
	"encoding/json"
	"iter"
	"net/http"
	"net/url"
	"strconv"
	"time"
)

// Values of User.Role.
const (
	// RoleAdministrator may do everything.
	RoleAdministrator = "administrator"
	// RoleOperator may change the team's links.
	RoleOperator = "operator"
	// RoleViewer may only read the team's links.
	RoleViewer = "viewer"
	// RoleMember is for people who signed up by themselves. They have only
	// their own links.
	RoleMember = "member"
)

// User is someone with an account on the server.
//
// The calls for users need the key of an administrator, with the permission
// for users. No key can add, change or remove an administrator.
type User struct {
	ID    int64
	Email string
	// Role is RoleAdministrator, RoleOperator, RoleViewer or RoleMember.
	Role string
	// Links counts the links they made.
	Links     int64
	CreatedAt time.Time
	// Suspended is whether an administrator has shut them out.
	Suspended bool
}

// UnmarshalJSON reads a user as the server writes it.
func (u *User) UnmarshalJSON(data []byte) error {
	var w struct {
		ID        int64  `json:"id"`
		Email     string `json:"email"`
		Role      string `json:"role"`
		Links     int64  `json:"links"`
		CreatedAt int64  `json:"created_at"`
		Suspended bool   `json:"suspended"`
	}
	if err := json.Unmarshal(data, &w); err != nil {
		return err
	}
	*u = User{
		ID: w.ID, Email: w.Email, Role: w.Role, Links: w.Links,
		CreatedAt: fromUnix(w.CreatedAt), Suspended: w.Suspended,
	}
	return nil
}

// AddedUser is a new user with their first password.
type AddedUser struct {
	User User `json:"user"`
	// Password is what they sign in with. The server does not show it again.
	Password string `json:"password"`
}

// UserListOptions narrow a list of users. The zero value lists all.
type UserListOptions struct {
	// Query keeps only users whose address contains it.
	Query string
	// Limit is how many users a page has; zero for the server's choice.
	Limit int
	// Cursor is UserPage.Next of the page before.
	Cursor string
}

// UserPage is a part of a list.
type UserPage struct {
	Users []User `json:"users"`
	// Next is the cursor of the next page; empty on the last.
	Next string `json:"next"`
}

// ListUsers reads one page of the server's users. [Client.AllUsers] reads
// them all.
func (c *Client) ListUsers(ctx context.Context, opts UserListOptions) (*UserPage, error) {
	q := url.Values{}
	if opts.Query != "" {
		q.Set("query", opts.Query)
	}
	if opts.Cursor != "" {
		q.Set("cursor", opts.Cursor)
	}
	if opts.Limit != 0 {
		q.Set("limit", strconv.Itoa(opts.Limit))
	}
	return fetch[UserPage](ctx, c, call{method: http.MethodGet, path: "users", query: q, repeatable: true})
}

// AllUsers goes through the server's users, reading pages as they are
// needed. It ends after the first error.
func (c *Client) AllUsers(ctx context.Context, opts UserListOptions) iter.Seq2[User, error] {
	return pages(opts.Cursor, func(cursor string) ([]User, string, error) {
		opts := opts
		opts.Cursor = cursor
		page, err := c.ListUsers(ctx, opts)
		if err != nil {
			return nil, "", err
		}
		return page.Users, page.Next, nil
	})
}

// AddUser makes an account for someone and returns their first password. It
// is an [ErrConflict] when the address has an account.
//
// If the connection breaks, the account may have been made without its
// password reaching you. Then find it with [Client.ListUsers] and give it a
// new one with [Client.ResetPassword].
func (c *Client) AddUser(ctx context.Context, email, role string) (*AddedUser, error) {
	body := struct {
		Email string `json:"email"`
		Role  string `json:"role"`
	}{email, role}
	return fetch[AddedUser](ctx, c, call{method: http.MethodPost, path: "users", body: body})
}

// SetRole changes what someone may do, and returns them as they are now.
func (c *Client) SetRole(ctx context.Context, id int64, role string) (*User, error) {
	body := struct {
		Role string `json:"role"`
	}{role}
	return fetch[User](ctx, c, call{method: http.MethodPatch, path: userPath(id), body: body, repeatable: true})
}

// RemoveUser removes someone from the team, which keeps their links.
// [Client.RestoreUser] brings them back within a day. It is an [ErrConflict]
// for a RoleMember, whose links are their own: give them another role first.
func (c *Client) RemoveUser(ctx context.Context, id int64) error {
	return c.do(ctx, call{method: http.MethodDelete, path: userPath(id)}, nil)
}

// RestoreUser brings back someone who was removed less than a day ago.
func (c *Client) RestoreUser(ctx context.Context, id int64) error {
	return c.do(ctx, call{method: http.MethodPost, path: userPath(id) + "/restore"}, nil)
}

// ResetPassword gives someone a new password and returns it. The server does
// not show it again.
func (c *Client) ResetPassword(ctx context.Context, id int64) (string, error) {
	out, err := fetch[struct {
		Password string `json:"password"`
	}](ctx, c, call{method: http.MethodPost, path: userPath(id) + "/password", repeatable: true})
	if err != nil {
		return "", err
	}
	return out.Password, nil
}

func userPath(id int64) string { return "users/" + strconv.FormatInt(id, 10) }
