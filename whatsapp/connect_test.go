package main

import (
	"context"
	"testing"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/store/sqlstore"
	"go.mau.fi/whatsmeow/types"
	waLog "go.mau.fi/whatsmeow/util/log"
)

// A linked PC that starts before the network is up must keep trying instead of staying offline for good.
func TestALinkedClientWithoutNetworkKeepsTrying(t *testing.T) {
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
	jid := types.NewJID("628123456789", types.DefaultUserServer)
	device.ID = &jid
	client := whatsmeow.NewClient(device, waLog.Noop)
	if err := client.SetProxyAddress("http://127.0.0.1:1"); err != nil {
		t.Fatal(err)
	}
	configure(client)
	defer client.Disconnect()
	if err := client.Connect(); err != nil {
		t.Fatalf("no network at start must be retried in the background, got %v", err)
	}
}

// While pairing there is nothing to reconnect: a failure has to reach the user, not leave "Connecting…" forever.
func TestPairingWithoutNetworkStillFails(t *testing.T) {
	client := whatsmeow.NewClient((&sqlstore.Container{}).NewDevice(), waLog.Noop)
	configure(client)
	if client.InitialAutoReconnect {
		t.Fatal("pairing must not retry silently")
	}
}
