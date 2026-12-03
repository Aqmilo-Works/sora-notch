package main

import (
	"context"
	"testing"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/proto/waAdv"
	"go.mau.fi/whatsmeow/store/sqlstore"
	"go.mau.fi/whatsmeow/types"
	waLog "go.mau.fi/whatsmeow/util/log"
)

func TestASenderByHiddenIdGetsTheNameSavedUnderTheirNumber(t *testing.T) {
	ctx := context.Background()
	db, err := openSession(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	container := sqlstore.NewWithDB(db, "sqlite", waLog.Noop)
	if err := container.Upgrade(ctx); err != nil {
		t.Fatal(err)
	}
	dev := container.NewDevice()
	dev.ID = &types.JID{User: "620000000", Server: types.DefaultUserServer}
	dev.Account = &waAdv.ADVSignedDeviceIdentity{Details: []byte{1}, AccountSignature: make([]byte, 64), AccountSignatureKey: make([]byte, 32), DeviceSignature: make([]byte, 64)}
	if err := container.PutDevice(ctx, dev); err != nil {
		t.Fatal(err)
	}
	n := newNames(whatsmeow.NewClient(dev, waLog.Noop))

	pn := types.JID{User: "628111222333", Server: types.DefaultUserServer}
	lid := types.JID{User: "99887766554433", Server: types.HiddenUserServer}
	// The SQL store takes (first name, full name).
	if err := dev.Contacts.PutContactName(ctx, pn, "Danang", "Danang Prasetyo"); err != nil {
		t.Fatal(err)
	}
	if _, _, err := dev.Contacts.PutPushName(ctx, lid, "As"); err != nil {
		t.Fatal(err)
	}
	if err := dev.LIDs.PutLIDMapping(ctx, lid, pn); err != nil {
		t.Fatal(err)
	}
	if got, err := dev.LIDs.GetPNForLID(ctx, lid); err != nil || got != pn {
		t.Fatalf("mapping: %v %v", got, err)
	}
	if c, _ := dev.Contacts.GetContact(ctx, pn); c.FullName == "" {
		t.Fatalf("contact: %+v", c)
	}

	if got := n.person(lid, types.EmptyJID, "As"); got != "Danang Prasetyo" {
		t.Fatalf("by LID with a mapping: %q", got)
	}
	other := types.JID{User: "11223344556677", Server: types.HiddenUserServer}
	if got := n.person(other, pn, "As"); got != "Danang Prasetyo" {
		t.Fatalf("by LID with the number as the alternative address: %q", got)
	}
	stranger := types.JID{User: "55554444333322", Server: types.HiddenUserServer}
	if got := n.person(stranger, types.EmptyJID, "Budi"); got != "Budi" {
		t.Fatalf("not a contact: the name they gave themselves: %q", got)
	}
	if got := n.person(types.JID{User: "6281999", Server: types.DefaultUserServer}, types.EmptyJID, ""); got != "+6281999" {
		t.Fatalf("nothing known: the number: %q", got)
	}
}
