//go:build windows

package main

import (
	"bytes"
	"os"
	"path/filepath"
	"testing"

	"github.com/ncruces/go-sqlite3"
	"golang.org/x/sys/windows"
)

func TestAnOldPlainSessionIsMovedIntoTheEncryptedOne(t *testing.T) {
	dir := t.TempDir()
	plain := filepath.Join(dir, "session.db")
	c, err := sqlite3.Open(uri(plain))
	if err != nil {
		t.Fatal(err)
	}
	if err := c.Exec(`CREATE TABLE whatsmeow_device (jid TEXT); INSERT INTO whatsmeow_device VALUES ('628123456789@s.whatsapp.net')`); err != nil {
		t.Fatal(err)
	}
	c.Close()

	db, err := openSession(dir)
	if err != nil {
		t.Fatal(err)
	}
	var jid string
	if err := db.QueryRow(`SELECT jid FROM whatsmeow_device`).Scan(&jid); err != nil || jid != "628123456789@s.whatsapp.net" {
		t.Fatalf("got %q %v", jid, err)
	}
	if _, err := db.Exec(`INSERT INTO whatsmeow_device VALUES ('second')`); err != nil {
		t.Fatal(err)
	}
	db.Close()

	if _, err := os.Stat(plain); !os.IsNotExist(err) {
		t.Fatal("the plain session is still there")
	}
	raw, _ := os.ReadFile(filepath.Join(dir, "session.enc"))
	if len(raw) == 0 || bytes.HasPrefix(raw, []byte("SQLite format 3")) || bytes.Contains(raw, []byte("628123456789")) || bytes.Contains(raw, []byte("whatsmeow_device")) {
		t.Fatal("the session file is readable")
	}
	sealed, _ := os.ReadFile(filepath.Join(dir, "db.key"))
	in := windows.DataBlob{Size: uint32(len(sealed)), Data: &sealed[0]}
	var out windows.DataBlob
	if windows.CryptUnprotectData(&in, nil, nil, 0, nil, windows.CRYPTPROTECT_UI_FORBIDDEN, &out) == nil {
		t.Fatal("the key opened without our entropy")
	}

	// Opens again with the same key; the row written after the move is there.
	db, err = openSession(dir)
	if err != nil {
		t.Fatal(err)
	}
	var n int
	db.QueryRow(`SELECT count(*) FROM whatsmeow_device`).Scan(&n)
	db.Close()
	if n != 2 {
		t.Fatalf("rows after reopening: %d", n)
	}

	// The wrong key reads nothing.
	other, err := sqlite3.Open(uri(filepath.Join(dir, "session.enc")) + "?vfs=adiantum&hexkey=" + "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff")
	if err == nil {
		err = other.Exec(`SELECT count(*) FROM whatsmeow_device`)
		other.Close()
	}
	if err == nil {
		t.Fatal("opened with another key")
	}

	// A lost key: the file that can never open again is dropped, and a fresh empty session starts.
	os.Remove(filepath.Join(dir, "db.key"))
	db, err = openSession(dir)
	if err != nil {
		t.Fatal(err)
	}
	if err := db.QueryRow(`SELECT count(*) FROM whatsmeow_device`).Scan(&n); err == nil {
		t.Fatal("old data came back without its key")
	}
	db.Close()
}
