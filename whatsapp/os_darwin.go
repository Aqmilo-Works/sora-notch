package main

// The macOS side: the session key lives in the login Keychain (through macOS's own `security` tool, as this helper is
// built without cgo); db.key only names its Keychain item. Code running as this user can still ask the Keychain, as
// on Windows no program can stop that on its own Mac.

import (
	"bytes"
	"crypto/rand"
	"encoding/hex"
	"errors"
	"os/exec"
	"runtime/debug"
	"strings"
	"time"
)

const keychainService = "Sora WhatsApp"

var keychainMark = []byte("SORAKC1:")

func dpapi(data []byte, protect bool) ([]byte, error) {
	if len(data) == 0 {
		return nil, errors.New("empty")
	}
	if protect {
		id := make([]byte, 16)
		if _, err := rand.Read(id); err != nil {
			return nil, err
		}
		account := hex.EncodeToString(id)
		if err := exec.Command("security", "add-generic-password", "-U", "-s", keychainService, "-a", account, "-w", hex.EncodeToString(data)).Run(); err != nil {
			return nil, errors.New("the Keychain did not keep the WhatsApp session key")
		}
		return append(append([]byte(nil), keychainMark...), account...), nil
	}
	if !bytes.HasPrefix(data, keychainMark) {
		return nil, errors.New("not a Keychain key file")
	}
	out, err := exec.Command("security", "find-generic-password", "-s", keychainService, "-a", string(data[len(keychainMark):]), "-w").Output()
	if err != nil {
		return nil, errors.New("the Keychain has no WhatsApp session key")
	}
	return hex.DecodeString(strings.TrimSpace(string(out)))
}

// trimLater gives memory touched only by the first sync back to macOS once that sync is over.
func trimLater() {
	time.Sleep(45 * time.Second)
	debug.FreeOSMemory()
}
