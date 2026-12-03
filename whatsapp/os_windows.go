package main

// The Windows side: the session key sealed by DPAPI, and memory handed back to Windows after the first sync.

import (
	"errors"
	"runtime/debug"
	"syscall"
	"time"
	"unsafe"

	"golang.org/x/sys/windows"
)

func dpapi(data []byte, protect bool) ([]byte, error) {
	if len(data) == 0 {
		return nil, errors.New("empty")
	}
	in := windows.DataBlob{Size: uint32(len(data)), Data: &data[0]}
	ent := windows.DataBlob{Size: uint32(len(entropy)), Data: &entropy[0]}
	var out windows.DataBlob
	var err error
	if protect {
		name, _ := windows.UTF16PtrFromString("Sora WhatsApp")
		err = windows.CryptProtectData(&in, name, &ent, 0, nil, windows.CRYPTPROTECT_UI_FORBIDDEN, &out)
	} else {
		err = windows.CryptUnprotectData(&in, nil, &ent, 0, nil, windows.CRYPTPROTECT_UI_FORBIDDEN, &out)
	}
	if err != nil {
		return nil, err
	}
	defer windows.LocalFree(windows.Handle(unsafe.Pointer(out.Data)))
	return append([]byte(nil), unsafe.Slice(out.Data, out.Size)...), nil
}

// trimLater hands memory touched only by the sync after connecting back to Windows, once that sync is over: the helper
// then idles at what it really uses. (Windows would page it out under pressure anyway; this does it up front.)
func trimLater() {
	time.Sleep(45 * time.Second)
	debug.FreeOSMemory()
	k := syscall.NewLazyDLL("kernel32.dll")
	self, _, _ := k.NewProc("GetCurrentProcess").Call()
	_, _, _ = k.NewProc("SetProcessWorkingSetSize").Call(self, ^uintptr(0), ^uintptr(0))
}
