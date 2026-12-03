// sora-wa: Sora's WhatsApp helper, a linked device built on whatsmeow (unofficial; WhatsApp may limit the account).
// Sora starts it and talks to it in JSON lines: commands on stdin, events on stdout. No network port is opened.
// It quits when stdin closes (Sora went away). Message text is never logged.
//
//	sora-wa --dir <session folder> [--pair]
//
// Events:   {"t":"qr","code":...} {"t":"state","state":"linked|unlinked|offline|error","me":...,"error":...}
//
//	{"t":"msg","id","chat","name","sender","group","text","ts","quiet"} {"t":"sent","req"} {"t":"error","req","error"}
//
// Commands: {"op":"send","req":1,"chat":"<jid>","text":"..."} {"op":"logout"}
package main

import (
	"bufio"
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"runtime/debug"
	"strings"
	"sync"
	"time"

	"go.mau.fi/whatsmeow"
	"go.mau.fi/whatsmeow/proto/waE2E"
	"go.mau.fi/whatsmeow/store"
	"go.mau.fi/whatsmeow/store/sqlstore"
	"go.mau.fi/whatsmeow/types"
	"go.mau.fi/whatsmeow/types/events"
	waLog "go.mau.fi/whatsmeow/util/log"
	"google.golang.org/protobuf/proto"
)

var (
	outMu sync.Mutex
	out   = json.NewEncoder(os.Stdout)
)

func emit(v map[string]any) {
	outMu.Lock()
	defer outMu.Unlock()
	_ = out.Encode(v)
}

func state(s, errText string, me string) {
	emit(map[string]any{"t": "state", "state": s, "error": errText, "me": me})
}

func main() {
	dir := flag.String("dir", "", "session folder")
	pair := flag.Bool("pair", false, "show a QR code when not linked")
	flag.Parse()
	// Small and steady on a 4 GB laptop: the heap is collected sooner (GC at +50 %), and harder once it nears 32 MB.
	// A soft limit: a burst (the sync after linking) can still go over it rather than fail.
	debug.SetGCPercent(50)
	debug.SetMemoryLimit(32 << 20)
	if *dir == "" {
		state("error", "No session folder.", "")
		os.Exit(2)
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	if err := run(ctx, *dir, *pair); err != nil {
		state("error", err.Error(), "")
		os.Exit(1)
	}
}

func run(ctx context.Context, dir string, pair bool) error {
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return fmt.Errorf("Could not open the session folder.")
	}
	// The phone lists this PC under Linked devices by this name.
	store.SetOSInfo("Sora", [3]uint32{1, 0, 0})
	store.DeviceProps.RequireFullSync = proto.Bool(false)
	// Announce the newest WhatsApp Web version, as the official web client does: an old one stands out and gets refused.
	vctx, vcancel := context.WithTimeout(ctx, 10*time.Second)
	if v, err := whatsmeow.GetLatestVersion(vctx, nil); err == nil {
		store.SetWAVersion(*v)
	}
	vcancel()
	// Encrypted on disk (store.go). Spare connections close when idle (each keeps its own page cache), so SQLite does
	// not hold tens of MB for nothing.
	db, err := openSession(dir)
	if err != nil {
		return err
	}
	db.SetMaxIdleConns(1)
	db.SetConnMaxIdleTime(30 * time.Second)
	container := sqlstore.NewWithDB(db, "sqlite", waLog.Noop)
	if err := container.Upgrade(ctx); err != nil {
		return fmt.Errorf("Could not open the WhatsApp session.")
	}
	device, err := container.GetFirstDevice(ctx)
	if err != nil {
		return fmt.Errorf("Could not read the WhatsApp session.")
	}
	client := whatsmeow.NewClient(device, waLog.Noop)
	configure(client)

	names := newNames(client)
	done := make(chan struct{})
	var once sync.Once
	quit := func() { once.Do(func() { close(done) }) }

	client.AddEventHandler(func(evt any) {
		switch e := evt.(type) {
		case *events.Connected:
			state("linked", "", me(client))
			go trimLater()
		case *events.Disconnected:
			state("offline", "", me(client))
		case *events.LoggedOut:
			_ = client.Store.Delete(context.Background())
			state("unlinked", "This PC was removed from Linked devices.", "")
			quit()
		case *events.StreamReplaced:
			state("error", "WhatsApp was opened on another Sora with this session.", "")
			quit()
		case *events.TemporaryBan:
			// WhatsApp warned this account: stop at once (Sora does not restart a helper that ended in "error"), so
			// nothing makes it worse; the user switches WhatsApp on again later.
			state("error", "WhatsApp temporarily limited this account ("+e.String()+"). Sora stopped WhatsApp to protect it: switch it on again later.", "")
			quit()
		case *events.ClientOutdated:
			state("error", "WhatsApp changed. Update Sora to reconnect.", "")
			quit()
		case *events.ConnectFailure:
			// whatsmeow does not retry these: quit as "offline", and Sora starts the helper again after a wait.
			state("offline", "WhatsApp refused the connection. Sora tries again shortly.", me(client))
			quit()
		case *events.Message:
			onMessage(client, e, names)
		}
	})

	if client.Store.ID == nil {
		if !pair {
			state("unlinked", "", "")
			return nil
		}
		qr, err := client.GetQRChannel(ctx)
		if err != nil {
			return fmt.Errorf("Could not start linking.")
		}
		if err := client.Connect(); err != nil {
			return fmt.Errorf("Could not reach WhatsApp.")
		}
		go func() {
			for item := range qr {
				switch item.Event {
				case "code":
					emit(map[string]any{"t": "qr", "code": item.Code})
				case "success":
				case "timeout":
					state("unlinked", "The code expired. Try again.", "")
					quit()
				default:
					if item.Error != nil {
						state("unlinked", "Linking failed. Try again.", "")
						quit()
					}
				}
			}
		}()
	} else if err := client.Connect(); err != nil {
		state("offline", "Could not reach WhatsApp.", me(client))
	}

	go commands(ctx, client, quit)
	go wake(client)
	<-done
	client.Disconnect()
	return nil
}

// configure sets how the client behaves. A linked PC retries when the first connection fails (Sora starts with
// Windows, often before the network is up; the same after sleep): whatsmeow itself only retries a connection that had
// worked. Not while pairing, where the failure must be shown.
func configure(client *whatsmeow.Client) {
	// Old chats are not downloaded: Sora only answers new messages.
	client.ManualHistorySyncDownload = true
	client.InitialAutoReconnect = client.Store.ID != nil
}

// wake reconnects after the PC slept: the wall clock jumps while the connection went quiet without an error.
// (Round(0) drops the monotonic reading, which on Windows does not count the time asleep.)
func wake(client *whatsmeow.Client) {
	last := time.Now().Round(0)
	for range time.Tick(10 * time.Second) {
		now := time.Now().Round(0)
		if now.Sub(last) > 45*time.Second && client.Store.ID != nil {
			client.Disconnect()
			if err := client.Connect(); err != nil {
				state("offline", "Could not reach WhatsApp.", me(client))
			}
		}
		last = now
	}
}

func me(c *whatsmeow.Client) string {
	if c.Store.ID == nil {
		return ""
	}
	return "+" + c.Store.ID.User
}

// commands reads Sora's requests until stdin closes.
func commands(ctx context.Context, client *whatsmeow.Client, quit func()) {
	in := bufio.NewScanner(os.Stdin)
	in.Buffer(make([]byte, 64*1024), 64*1024)
	for in.Scan() {
		var c struct {
			Op   string `json:"op"`
			Req  uint64 `json:"req"`
			Chat string `json:"chat"`
			Text string `json:"text"`
			On   bool   `json:"on"`
		}
		if json.Unmarshal(in.Bytes(), &c) != nil {
			continue
		}
		switch c.Op {
		case "send":
			go send(ctx, client, c.Req, c.Chat, c.Text)
		case "typing":
			go typing(ctx, client, c.Chat, c.On)
		case "logout":
			lctx, cancel := context.WithTimeout(ctx, 10*time.Second)
			if err := client.Logout(lctx); err != nil {
				_ = client.Store.Delete(context.Background())
			}
			cancel()
			state("unlinked", "", "")
			quit()
			return
		}
	}
	quit()
}

func send(ctx context.Context, client *whatsmeow.Client, req uint64, chat, text string) {
	fail := func(msg string) { emit(map[string]any{"t": "error", "req": req, "error": msg}) }
	jid, err := types.ParseJID(chat)
	text = strings.TrimSpace(text)
	if err != nil || jid.User == "" || text == "" {
		fail("Unknown chat.")
		return
	}
	if !client.IsConnected() || !client.IsLoggedIn() {
		fail("WhatsApp is not connected.")
		return
	}
	sctx, cancel := context.WithTimeout(ctx, 15*time.Second)
	defer cancel()
	// As any WhatsApp app does when you answer: online for a moment, the chat's messages read, typing stopped, then the reply.
	active(sctx, client)
	markRead(sctx, client, jid)
	_ = client.SendChatPresence(sctx, jid, types.ChatPresencePaused, "")
	resp, err := client.SendMessage(sctx, jid, &waE2E.Message{Conversation: proto.String(text)})
	if err != nil {
		fail("WhatsApp did not take the message.")
		return
	}
	emit(map[string]any{"t": "sent", "req": req, "id": resp.ID})
}

// typing tells the chat the user is writing (only while they really type in Sora's reply box).
func typing(ctx context.Context, client *whatsmeow.Client, chat string, on bool) {
	jid, err := types.ParseJID(chat)
	if err != nil || jid.User == "" || !client.IsLoggedIn() {
		return
	}
	state := types.ChatPresencePaused
	if on {
		active(ctx, client)
		state = types.ChatPresenceComposing
	}
	_ = client.SendChatPresence(ctx, jid, state, "")
}

// Presence: Sora is "online" only while the user types or sends a reply, and offline again 20 s later, like a web
// client that has focus for a moment. Staying offline otherwise keeps the phone's own notifications coming.
var (
	presenceMu sync.Mutex
	online     bool
	offline    *time.Timer
)

func active(ctx context.Context, client *whatsmeow.Client) {
	presenceMu.Lock()
	defer presenceMu.Unlock()
	if !online && client.SendPresence(ctx, types.PresenceAvailable) == nil {
		online = true
	}
	if offline != nil {
		offline.Stop()
	}
	offline = time.AfterFunc(20*time.Second, func() {
		presenceMu.Lock()
		defer presenceMu.Unlock()
		if online {
			_ = client.SendPresence(context.Background(), types.PresenceUnavailable)
			online = false
		}
	})
}

// unread: the messages Sora showed, per chat, until a reply marks them read (whatsmeow sends "read-self" instead when
// the account has read receipts turned off). Nothing is marked read just by arriving.
type shownMessage struct {
	id     types.MessageID
	sender types.JID
}

var (
	unreadMu sync.Mutex
	unread   = map[types.JID][]shownMessage{}
)

func markRead(ctx context.Context, client *whatsmeow.Client, chat types.JID) {
	unreadMu.Lock()
	list := unread[chat]
	delete(unread, chat)
	unreadMu.Unlock()
	bySender := map[types.JID][]types.MessageID{}
	for _, m := range list {
		bySender[m.sender] = append(bySender[m.sender], m.id)
	}
	for sender, ids := range bySender {
		_ = client.MarkRead(ctx, ids, time.Now(), chat, sender)
	}
}

// quiet: the chat is muted or archived on the phone (synced into the session store), so Sora shows no notice for it.
// ids are the addresses the chat goes by; empty ones are skipped.
func quiet(ctx context.Context, settings store.ChatSettingsStore, ids ...types.JID) bool {
	for _, id := range ids {
		if id.IsEmpty() {
			continue
		}
		s, err := settings.GetChatSettings(ctx, id.ToNonAD())
		if err == nil && s.Found && (s.Archived || s.MutedUntil.After(time.Now())) {
			return true
		}
	}
	return false
}

func onMessage(client *whatsmeow.Client, e *events.Message, names *names) {
	info := e.Info
	if info.IsFromMe || info.Chat.Server == types.BroadcastServer || info.Chat.Server == types.NewsletterServer {
		return
	}
	text := textOf(e.Message)
	if text == "" {
		return
	}
	unreadMu.Lock()
	if list := append(unread[info.Chat], shownMessage{info.ID, info.Sender}); len(list) > 50 {
		unread[info.Chat] = list[len(list)-50:]
	} else {
		unread[info.Chat] = list
	}
	unreadMu.Unlock()
	sender := names.person(info.Sender, info.SenderAlt, info.PushName)
	chat := sender
	if info.IsGroup {
		chat = names.group(info.Chat)
	}
	ids := []types.JID{info.Chat}
	if !info.IsGroup {
		ids = append(ids, info.SenderAlt)
		if other, err := client.Store.LIDs.GetPNForLID(context.Background(), info.Chat); err == nil {
			ids = append(ids, other)
		}
		if other, err := client.Store.LIDs.GetLIDForPN(context.Background(), info.Chat); err == nil {
			ids = append(ids, other)
		}
	}
	emit(map[string]any{"t": "msg", "quiet": quiet(context.Background(), client.Store.ChatSettings, ids...), "id": info.ID, "chat": info.Chat.String(), "name": chat, "sender": sender,
		"group": info.IsGroup, "text": text, "kind": kindOf(e.Message), "ts": info.Timestamp.Unix()})
}

// kindOf names what a message is, for a notch card that hides the text (Sora's notices::chat).
func kindOf(m *waE2E.Message) string {
	switch {
	case m.GetImageMessage() != nil:
		return "photo"
	case m.GetPtvMessage() != nil:
		return "video_note"
	case m.GetVideoMessage() != nil:
		if m.GetVideoMessage().GetGifPlayback() {
			return "gif"
		}
		return "video"
	case m.GetAudioMessage() != nil:
		if m.GetAudioMessage().GetPTT() {
			return "voice"
		}
		return "audio"
	case m.GetDocumentMessage() != nil:
		return "document"
	case m.GetStickerMessage() != nil:
		return "sticker"
	case m.GetContactMessage() != nil:
		return "contact"
	case m.GetLocationMessage() != nil, m.GetLiveLocationMessage() != nil:
		return "location"
	case m.GetPollCreationMessage() != nil:
		return "poll"
	}
	return "text"
}

// textOf is what a notice shows: the text, a caption, or what kind of message it is. Reactions, edits and the like: "".
func textOf(m *waE2E.Message) string {
	if m == nil {
		return ""
	}
	with := func(kind, caption string) string {
		if caption = strings.TrimSpace(caption); caption != "" {
			return kind + ": " + caption
		}
		return kind
	}
	switch {
	case m.GetConversation() != "":
		return m.GetConversation()
	case m.GetExtendedTextMessage() != nil:
		return m.GetExtendedTextMessage().GetText()
	case m.GetImageMessage() != nil:
		return with("Photo", m.GetImageMessage().GetCaption())
	case m.GetVideoMessage() != nil:
		return with("Video", m.GetVideoMessage().GetCaption())
	case m.GetAudioMessage() != nil:
		if m.GetAudioMessage().GetPTT() {
			return "Voice message"
		}
		return "Audio"
	case m.GetDocumentMessage() != nil:
		return with("Document", m.GetDocumentMessage().GetFileName())
	case m.GetStickerMessage() != nil:
		return "Sticker"
	case m.GetContactMessage() != nil:
		return with("Contact", m.GetContactMessage().GetDisplayName())
	case m.GetLocationMessage() != nil, m.GetLiveLocationMessage() != nil:
		return "Location"
	case m.GetPollCreationMessage() != nil:
		return with("Poll", m.GetPollCreationMessage().GetName())
	}
	return ""
}

// names: a contact's or a group's name, as this account knows it; group names are asked once.
type names struct {
	client *whatsmeow.Client
	mu     sync.Mutex
	groups map[types.JID]string
}

func newNames(c *whatsmeow.Client) *names { return &names{client: c, groups: map[types.JID]string{}} }

// person names a sender the way this account's own contact list does. WhatsApp now often addresses people by a hidden
// id (LID, "...@lid") instead of their number, while the name saved in the phone's contacts sits under the number: so
// the sender, its alternative address, and their LID<->number mapping are all tried for a saved name before falling
// back to a business name, then the name they gave themselves (push name), then the number.
func (n *names) person(jid, alt types.JID, pushName string) string {
	ctx := context.Background()
	ids := []types.JID{jid.ToNonAD()}
	if !alt.IsEmpty() {
		ids = append(ids, alt.ToNonAD())
	}
	for _, id := range append([]types.JID(nil), ids...) {
		var other types.JID
		var err error
		switch id.Server {
		case types.HiddenUserServer:
			other, err = n.client.Store.LIDs.GetPNForLID(ctx, id)
		case types.DefaultUserServer:
			other, err = n.client.Store.LIDs.GetLIDForPN(ctx, id)
		}
		if err == nil && !other.IsEmpty() {
			ids = append(ids, other.ToNonAD())
		}
	}
	var business, push, number string
	for _, id := range ids {
		if id.Server == types.DefaultUserServer && number == "" {
			number = "+" + id.User
		}
		c, err := n.client.Store.Contacts.GetContact(ctx, id)
		if err != nil || !c.Found {
			continue
		}
		for _, s := range []string{c.FullName, c.FirstName} {
			if s != "" {
				return s
			}
		}
		if business == "" {
			business = c.BusinessName
		}
		if push == "" {
			push = c.PushName
		}
	}
	for _, s := range []string{business, pushName, push, number} {
		if s != "" {
			return s
		}
	}
	return "WhatsApp"
}

func (n *names) group(jid types.JID) string {
	n.mu.Lock()
	name, ok := n.groups[jid]
	n.mu.Unlock()
	if ok {
		return name
	}
	ctx, cancel := context.WithTimeout(context.Background(), 8*time.Second)
	defer cancel()
	if g, err := n.client.GetGroupInfo(ctx, jid); err == nil && g.Name != "" {
		name = g.Name
	} else {
		name = "Group"
	}
	n.mu.Lock()
	n.groups[jid] = name
	n.mu.Unlock()
	return name
}
