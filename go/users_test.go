package short

import (
	"net/http"
	"testing"
)

const oneUser = `{"id":3,"email":"ann@example.com","role":"viewer","links":2,"created_at":1798469762,"suspended":false}`

func TestUsers(t *testing.T) {
	ctx := t.Context()
	c, got := serve(t,
		answer{status: 200, body: `{"users":[` + oneUser + `],"next":"3"}`},
		answer{status: 200, body: `{"users":[` + oneUser + `],"next":""}`},
		answer{status: 201, body: `{"user":` + oneUser + `,"password":"pw"}`},
		answer{status: 200, body: oneUser},
		answer{status: 200, body: `{}`},
		answer{status: 200, body: `{}`},
		answer{status: 200, body: `{"password":"new"}`},
	)
	check := func(err error) {
		t.Helper()
		if err != nil {
			t.Fatal(err)
		}
	}
	n := 0
	for user, err := range c.AllUsers(ctx, UserListOptions{Query: "ann", Limit: 1}) {
		check(err)
		if user.ID != 3 || user.Role != RoleViewer || user.Links != 2 || user.CreatedAt.Unix() != 1798469762 {
			t.Errorf("%+v", user)
		}
		n++
	}
	if n != 2 {
		t.Errorf("%d users", n)
	}
	added, err := c.AddUser(ctx, "ann@example.com", RoleViewer)
	check(err)
	if added.User.ID != 3 || added.Password != "pw" {
		t.Errorf("%+v", added)
	}
	_, err = c.SetRole(ctx, 3, RoleOperator)
	check(err)
	check(c.RemoveUser(ctx, 3))
	check(c.RestoreUser(ctx, 3))
	password, err := c.ResetPassword(ctx, 3)
	check(err)
	if password != "new" {
		t.Error(password)
	}
	for i, want := range []string{
		"GET /api/v1/users?limit=1&query=ann",
		"GET /api/v1/users?cursor=3&limit=1&query=ann",
		"POST /api/v1/users",
		"PATCH /api/v1/users/3",
		"DELETE /api/v1/users/3",
		"POST /api/v1/users/3/restore",
		"POST /api/v1/users/3/password",
	} {
		if r := got()[i]; r.method+" "+r.url != want {
			t.Errorf("%s %s, not %s", r.method, r.url, want)
		}
	}
	if b := got()[2].body; b["email"] != "ann@example.com" || b["role"] != "viewer" {
		t.Errorf("sent %v", b)
	}
	if b := got()[3].body; b["role"] != "operator" {
		t.Errorf("sent %v", b)
	}
}

func TestAddUserIsNotSentTwice(t *testing.T) {
	c, got := serve(t, answer{})
	c.http.Transport = &http.Transport{DisableKeepAlives: true}
	if _, err := c.AddUser(t.Context(), "ann@example.com", RoleViewer); err == nil {
		t.Error("no error")
	}
	if len(got()) != 1 {
		t.Errorf("%d tries", len(got()))
	}
}
