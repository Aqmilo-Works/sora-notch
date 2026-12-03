package main

// The WhatsApp session (the linked device's identity keys and Signal sessions: whoever holds it can read and send as
// this account) is only ever on disk encrypted: SQLite through the "adiantum" VFS (XChaCha12 + AES, every 4 KiB page,
// temp files too), with a random 32-byte key kept sealed for this Windows account by DPAPI plus our own entropy
// (db.key). A copied session.enc, another Windows account, or a generic stealer that unseals DPAPI blobs without this
// entropy gets nothing readable. Code running as this user that imitates Sora can still get in: no program can stop
// that on its own PC. Adiantum does not detect tampering; a tampered page only breaks the session (relink).

import (
	"crypto/rand"
	"database/sql"
	"encoding/hex"
	"errors"
	"fmt"
	"os"
	"path/filepath"

	"github.com/ncruces/go-sqlite3"
	"github.com/ncruces/go-sqlite3/driver"
	_ "github.com/ncruces/go-sqlite3/vfs/adiantum"
)

// dpapi (os_windows.go, os_darwin.go) seals and opens the key. Mixed into the DPAPI seal: the key file only opens again with the same entropy.
var entropy = []byte{0x53, 0x6f, 0x72, 0x61, 0x2f, 0x77, 0x61, 0x2f, 0x31, 0x3a, 0x6b, 0x3d, 0xe2, 0x91, 0x0c, 0x5a, 0xb7, 0x38,
	0x44, 0xf0, 0x19, 0xa3, 0x7e, 0x62, 0xd5, 0x08, 0x9c, 0x31, 0xee, 0x47, 0xb2, 0x6d, 0x15, 0xc9, 0x80, 0x2f}

// dbKey returns the session key sealed in file, making one on first use. A key file that no longer opens is an error
// and stays as it is.
func dbKey(file string) ([]byte, error) {
	if sealed, err := os.ReadFile(file); err == nil {
		k, err := dpapi(sealed, false)
		if err != nil || len(k) != 32 {
			return nil, errors.New("The WhatsApp session key could not be unlocked.")
		}
		return k, nil
	}
	k := make([]byte, 32)
	if _, err := rand.Read(k); err != nil {
		return nil, err
	}
	sealed, err := dpapi(k, true)
	if err != nil {
		return nil, err
	}
	if err := os.WriteFile(file+".tmp", sealed, 0o600); err != nil {
		return nil, err
	}
	return k, os.Rename(file+".tmp", file)
}

// shred overwrites a plain-text file with zeros, then deletes it (best effort: an SSD may keep old blocks elsewhere).
func shred(file string) {
	if fi, err := os.Stat(file); err == nil {
		_ = os.WriteFile(file, make([]byte, fi.Size()), 0o600)
	}
	_ = os.Remove(file)
}

func uri(path string) string { return "file:" + filepath.ToSlash(path) }

// openSession opens the encrypted session database in dir: session.enc, keyed from db.key. A plain session.db left by
// an older Sora is copied in (SQLite backup), checked, and shredded; the account stays linked.
func openSession(dir string) (*sql.DB, error) {
	enc, plain, keyFile := filepath.Join(dir, "session.enc"), filepath.Join(dir, "session.db"), filepath.Join(dir, "db.key")
	if _, err := os.Stat(keyFile); os.IsNotExist(err) {
		// Without its key an old encrypted file can never open again: drop it and start unlinked.
		shred(enc)
	}
	key, err := dbKey(keyFile)
	if err != nil {
		return nil, err
	}
	hexKey := hex.EncodeToString(key)
	if _, err := os.Stat(plain); err == nil {
		if err := migrate(plain, enc, hexKey); err != nil {
			return nil, fmt.Errorf("Could not encrypt the WhatsApp session.")
		}
	}
	// The key goes in by PRAGMA right after each connection opens (not in the file name, where other code could see it).
	// The session is small (well under 1 MB): a 256 KB page cache per connection, temp tables in memory.
	return driver.Open(uri(enc)+"?vfs=adiantum", func(c *sqlite3.Conn) error {
		return c.Exec("PRAGMA hexkey='" + hexKey + "'; PRAGMA foreign_keys=1; PRAGMA busy_timeout=5000; PRAGMA cache_size=-256; PRAGMA temp_store=memory")
	})
}

// migrate copies the plain database into the encrypted one, checks the copy opens with the key, then shreds the plain
// files. On any failure the plain file stays, so nothing is lost.
func migrate(plain, enc, hexKey string) error {
	src, err := sqlite3.Open(uri(plain))
	if err != nil {
		return err
	}
	tmp := enc + ".new"
	shred(tmp)
	err = src.Backup("main", uri(tmp)+"?vfs=adiantum&hexkey="+hexKey)
	src.Close()
	if err != nil {
		shred(tmp)
		return err
	}
	check, err := sqlite3.Open(uri(tmp) + "?vfs=adiantum&hexkey=" + hexKey)
	if err == nil {
		err = check.Exec("PRAGMA quick_check")
		check.Close()
	}
	if err != nil {
		shred(tmp)
		return err
	}
	if err := os.Rename(tmp, enc); err != nil {
		return err
	}
	for _, f := range []string{plain, plain + "-wal", plain + "-shm", plain + "-journal"} {
		shred(f)
	}
	return nil
}
