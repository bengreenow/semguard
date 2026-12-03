package shop

import (
	"context"
	"crypto/tls"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"math/rand"
	"net/http"
	"os"
	"os/exec"
	"regexp"
	"strings"
	"sync"
	"time"
)

// Positive for no-mutable-globals (off by default).
var globalCounter = 0

// Negatives for no-mutable-globals: sentinel error, regexp, interface check.
var ErrNotFound = errors.New("not found")
var idPattern = regexp.MustCompile("^[a-z]+$")
var _ fmt.Stringer = (*safeBox)(nil)

type safeBox struct{ mu sync.Mutex }

func (s *safeBox) String() string { return "safe" }

// Positive for no-init-side-effects: does I/O in init.
func init() {
	_, _ = os.ReadFile("config.json")
}

// Positive for no-discarded-error (uncommented).
func discardBad(data []byte) {
	_ = json.Unmarshal(data, &globalCounter)
}

// Negative for no-discarded-error: comment explains why.
func discardDocumented(data []byte) {
	_ = json.Unmarshal(data, &globalCounter) // best-effort cache warm
}

// Positive for defer-in-loop.
func deferLoopBad(paths []string) {
	for _, p := range paths {
		f, _ := os.Open(p)
		defer f.Close()
	}
}

// Negative for defer-in-loop: wrapped in closure.
func deferLoopGood(paths []string) {
	for _, p := range paths {
		func() {
			f, _ := os.Open(p)
			defer f.Close()
		}()
	}
}

// Positive for lock-without-unlock.
func lockBad(s *safeBox) {
	s.mu.Lock()
	globalCounter++
}

// Negative for lock-without-unlock.
func lockGood(s *safeBox) {
	s.mu.Lock()
	defer s.mu.Unlock()
	globalCounter++
}

// Positive for no-context-background-in-library.
func bgBad() context.Context {
	return context.Background()
}

// Positive for http-without-timeout.
func httpBad(url string) {
	_, _ = http.Get(url)
	_ = http.DefaultClient
	_ = &http.Client{}
}

// Negative for http-without-timeout.
func httpGood() *http.Client {
	return &http.Client{Timeout: 5 * time.Second}
}

// Positive for error-wrap-without-w.
func wrapBad(err error) error {
	return fmt.Errorf("failed: %v", err)
}

// Negative for error-wrap-without-w.
func wrapGood(err error) error {
	return fmt.Errorf("failed: %w", err)
}

// Positive for error-string-compare.
func errCompareBad(err error) bool {
	return err.Error() == "not found" || strings.Contains(err.Error(), "timeout")
}

// Negative for error-string-compare.
func errCompareGood(err error) bool {
	return errors.Is(err, ErrNotFound)
}

// Positive for no-insecure-tls.
func tlsBad() *tls.Config {
	return &tls.Config{InsecureSkipVerify: true}
}

// Negative for no-insecure-tls.
func tlsGood() *tls.Config {
	return &tls.Config{InsecureSkipVerify: false}
}

// Positive for no-shell-exec.
func shellBad(arg string) *exec.Cmd {
	return exec.Command("sh", "-c", arg)
}

// Negative for no-shell-exec.
func shellGood(arg string) *exec.Cmd {
	return exec.Command("git", "status", arg)
}

// Positive for sql-string-building.
func sqlBad(db *sql.DB, id string) {
	_, _ = db.Query(fmt.Sprintf("SELECT * FROM orders WHERE id = %s", id))
	_, _ = db.Exec("DELETE FROM orders WHERE id = " + id)
}

// Negative for sql-string-building.
func sqlGood(db *sql.DB, id string) {
	_, _ = db.Query("SELECT * FROM orders WHERE id = $1", id)
}

// Positive for no-goroutine-in-loop-without-wait (off by default).
func goLoopBad(items []int) {
	for _, it := range items {
		go func(v int) { _ = v }(it)
	}
}

// Negative for no-goroutine-in-loop-without-wait: uses WaitGroup.
func goLoopGood(items []int) {
	var wg sync.WaitGroup
	for _, it := range items {
		wg.Add(1)
		go func(v int) {
			defer wg.Done()
			_ = v
		}(it)
	}
	wg.Wait()
}

// Positive for no-math-rand-for-secrets.
func generateSecretToken() int {
	return rand.Int()
}

// Negative for no-math-rand-for-secrets: non-secret shuffle.
func pickSample() int {
	return rand.Int()
}

// Positive for time-after-in-loop.
func timeAfterBad(ch <-chan int) {
	for {
		select {
		case <-ch:
			return
		case <-time.After(time.Second):
			return
		}
	}
}

// Negative for time-after-in-loop: outside loop.
func timeAfterGood(ch <-chan int) {
	select {
	case <-ch:
	case <-time.After(time.Second):
	}
}
