package main

import (
	"context"
	"testing"
	"time"

	"go.mau.fi/whatsmeow/store"
	"go.mau.fi/whatsmeow/store/sqlstore"
	"go.mau.fi/whatsmeow/types"
	waLog "go.mau.fi/whatsmeow/util/log"
)

func TestAMutedOrArchivedChatMakesNoNotice(t *testing.T) {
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
	device := container.NewDevice()
	own := types.NewJID("628000000000", types.DefaultUserServer)
	device.ID = &own
	settings := sqlstore.NewSQLStore(container, own)
	chat := func(n string) types.JID { return types.NewJID(n, types.DefaultUserServer) }
	must := func(err error) {
		if err != nil {
			t.Fatal(err)
		}
	}
	// Chat settings hang off the device row.
	device.Account = nil
	_, err = db.Exec(`INSERT INTO whatsmeow_device (jid, registration_id, noise_key, identity_key, signed_pre_key, signed_pre_key_id, signed_pre_key_sig, adv_key, adv_details, adv_account_sig, adv_account_sig_key, adv_device_sig) VALUES (?, 1, zeroblob(32), zeroblob(32), zeroblob(32), 1, zeroblob(64), x'00', x'00', zeroblob(64), zeroblob(32), zeroblob(64))`, own.String())
	must(err)
	must(settings.PutMutedUntil(ctx, chat("1"), store.MutedForever))
	must(settings.PutMutedUntil(ctx, chat("2"), time.Now().Add(time.Hour)))
	must(settings.PutMutedUntil(ctx, chat("3"), time.Now().Add(-time.Hour)))
	must(settings.PutArchived(ctx, chat("4"), true))

	for name, want := range map[string]bool{"1": true, "2": true, "3": false, "4": true, "5": false} {
		if got := quiet(ctx, settings, chat(name)); got != want {
			t.Errorf("chat %s: quiet = %v, want %v", name, got, want)
		}
	}
	// WhatsApp may file the setting under the chat's other address (number or hidden id).
	if !quiet(ctx, settings, chat("5"), types.EmptyJID, chat("4")) {
		t.Error("the other address of a chat counts too")
	}
}
