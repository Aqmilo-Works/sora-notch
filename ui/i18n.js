// English / Indonesian for the Settings window. The page is written in English; when Indonesian is on, every text
// node and label under <body> is swapped through ID below, including text the code sets later (a MutationObserver
// watches). Text not in the table (names, paths, errors from Rust) stays as it is.
const KEY = 'sora.lang';
const ID = {
  'Use your AI service for meeting notes.':'Pakai layanan AI untuk catatan meeting.',
  'API address':'Alamat API', 'API key saved':'Kunci API tersimpan', 'Using server address':'Menggunakan alamat server',
  'Edit connection':'Edit koneksi', 'Save model':'Simpan model', 'Connect':'Hubungkan',
  'Process meetings automatically':'Proses meeting otomatis', 'Transcription options':'Opsi transkripsi',
  'Choose a source':'Pilih sumber', 'Automatic':'Otomatis', 'Separate API':'API terpisah',
  'Speech API base URL':'Alamat API transkrip', 'Speech model':'Model transkrip', 'Speech API key':'Kunci API transkrip',
  'Use audio chat endpoint':'Gunakan endpoint chat audio', 'Verify and save':'Verifikasi dan simpan',
  'Verification sends one second of synthetic silence.':'Verifikasi mengirim satu detik audio hening sintetis.',
  'Automatic meeting AI':'AI meeting otomatis', 'Set up speech and summary services.':'Siapkan layanan transkrip dan ringkasan.',
  'Summary service':'Layanan ringkasan','Summary model':'Model ringkasan','Choose where meeting notes are written.':'Pilih layanan untuk merangkum meeting.',
  'Transcription service':'Layanan transkrip','Transcription model ID':'ID model transkrip','Auto-detect':'Deteksi otomatis',
  'Use a service configured above or a local model.':'Pakai layanan yang sudah disiapkan atau model lokal.',
  'Use a saved service for meeting notes.':'Gunakan layanan tersimpan untuk catatan meeting.',
  'Verify the summary service and set up speech to text.':'Verifikasi layanan ringkasan dan siapkan transkripsi.',
  'Verify access to transcription and a summary model.': 'Verifikasi akses ke model transkrip dan ringkasan.',
  'Record, transcribe and summarize meetings.': 'Rekam, transkripsikan, dan ringkas meeting.',
  'Meeting AI': 'AI Meeting', 'Local': 'Lokal', 'Use cloud AI': 'Gunakan Cloud AI',
  'Cloud transcription': 'Transkripsi cloud', 'Allow meeting audio to be sent to OpenAI.': 'Izinkan audio meeting dikirim ke OpenAI.',
  'OpenAI transcribes and summarizes.': 'OpenAI membuat transkrip dan ringkasan.', 'Runs on this device.': 'Diproses di perangkat ini.',
  'Set up a transcript model or Cloud AI.': 'Pasang model transkrip atau siapkan Cloud AI.', 'Uploads audio during the meeting.': 'Audio diunggah saat meeting berlangsung.',
  'Summarize a saved transcript.': 'Ringkas transkrip yang sudah tersimpan.',
  'Transcript models': 'Model transkrip', 'Summary models': 'Model ringkasan',
  'After meeting': 'Setelah meeting', 'During meeting': 'Saat meeting', 'Local transcript': 'Transkrip lokal', 'Local summary': 'Ringkasan lokal',
  'Starts after recording.': 'Mulai setelah rekaman selesai.', 'Higher CPU and RAM use.': 'CPU dan RAM bekerja lebih berat.',
  'Meeting packages': 'Paket Meeting', 'Transcript and summary': 'Transkrip dan ringkasan', 'In use': 'Sedang dipakai',
  'Use': 'Gunakan',
  'Comparing devices…': 'Membandingkan perangkat…',
  // window, sidebar, headers
  'Search': 'Cari', 'Search settings': 'Cari pengaturan', 'Settings sections': 'Bagian pengaturan', 'Minimize window': 'Kecilkan jendela', 'Close window': 'Tutup jendela',
  'General': 'Umum', 'Settings': 'Pengaturan', 'Advanced': 'Lanjutan', 'Advanced settings': 'Pengaturan lanjutan', 'Chat': 'Chat', "What's New": 'Yang Baru', 'Search results': 'Hasil pencarian', 'No settings match.': 'Tidak ada pengaturan yang cocok.',
  'Language, startup and updates.': 'Bahasa, startup, dan pembaruan.', 'Shortcut, behavior and appearance.': 'Pintasan, perilaku, dan tampilan.', 'Appearance': 'Tampilan', 'Notch size': 'Ukuran notch', 'Panel size': 'Ukuran panel', 'Notification size': 'Ukuran notifikasi',
  'Coding agents in the notch. You approve every action.': 'Agent coding di notch. Setiap aksi butuh persetujuanmu.',
  'Record calls and transcribe them on this PC.': 'Rekam panggilan dan buat transkripnya di PC ini.', 'Reply to messages right from the notch.': 'Balas pesan langsung dari notch.',
  'What changed in this version.': 'Perubahan di versi ini.',
  // macOS
  'Open at login': 'Buka saat login', 'When the Mac is not used for': 'Saat Mac tidak dipakai selama',
  'macOS permissions': 'Izin macOS', 'Allow': 'Izinkan', 'Allowed': 'Diizinkan', 'Open': 'Buka',
  'Switched on, but not Allowed here? Quit Sora and open it again.': 'Sudah dinyalakan tapi di sini belum Diizinkan? Keluar dari Sora, lalu buka lagi.',
  'Screen & System Audio Recording': 'Rekaman Layar & Audio Sistem', 'Knows the film, video or call you are in, and records calls.': 'Mengenali film, video, atau panggilan yang kamu buka, dan merekam panggilan.', 'Records the sound of the call app.': 'Merekam suara aplikasi panggilan.',
  'Microphone': 'Mikrofon', 'Records your voice in a call.': 'Merekam suaramu saat panggilan.',
  'Full Disk Access': 'Akses Disk Penuh', 'Shows chats from other apps. Not in the list? Press + and choose Sora.': 'Menampilkan chat dari aplikasi lain. Tidak ada di daftar? Tekan + lalu pilih Sora.',
  'Accessibility': 'Aksesibilitas', 'Types a dropped file’s path into Terminal.': 'Mengetik lokasi file yang kamu seret ke Terminal.',
  'Local Network': 'Jaringan Lokal', 'Finds phones and computers for Send.': 'Menemukan HP dan komputer untuk Send.',
  'Record calls and transcribe them on this Mac.': 'Rekam panggilan dan buat transkripnya di Mac ini.',
  // General
  'Check': 'Cek', 'Check again': 'Cek lagi',
  'Language': 'Bahasa', 'Start with Windows': 'Jalan saat Windows mulai', 'Updates': 'Pembaruan', 'Sora updates': 'Pembaruan Sora',
  'Uninstall Sora': 'Uninstall Sora', 'Deletes Sora and everything it saved': 'Menghapus Sora dan semua yang disimpannya', 'Uninstall': 'Uninstall', 'Uninstall Sora?': 'Uninstall Sora?', 'Sora closes, and the app and everything it saved are deleted: settings, history, Board, reminders and connected agents. This cannot be undone.': 'Sora ditutup, lalu aplikasi dan semua yang disimpannya dihapus: pengaturan, riwayat, Board, pengingat, dan agent yang terhubung. Tidak bisa dibatalkan.',
  'Checks GitHub. Every download is verified.': 'Cek ke GitHub. Setiap unduhan diverifikasi.', 'Check for updates': 'Cek pembaruan', 'Checking…': 'Mengecek…', 'Check again': 'Cek lagi',
  'Updates are not set up for this build.': 'Pembaruan belum diatur untuk build ini.', 'You are up to date.': 'Sora sudah versi terbaru.', 'Could not check for updates.': 'Gagal mengecek pembaruan.',
  'Sora will restart when the download finishes.': 'Sora akan restart setelah unduhan selesai.', 'Could not save. Please try again.': 'Gagal menyimpan. Coba lagi.',
  'Startup preference unavailable. Reopen Settings to retry.': 'Pengaturan startup tidak tersedia. Buka ulang Settings.',
  // Mascot
  'Mascot': 'Maskot', 'Head': 'Kepala', 'Circle': 'Lingkaran', 'Square': 'Kotak',
  'Falls asleep': 'Tertidur', 'When the PC is not used for': 'Saat PC tidak dipakai selama', '1 min': '1 mnt', '3 min': '3 mnt', '10 min': '10 mnt', 'Never': 'Jangan',
  // Notch
  'Shortcut': 'Pintasan', 'Show or hide the notch': 'Tampilkan atau sembunyikan notch', 'Record shortcut': 'Rekam pintasan', 'Placement': 'Posisi', 'Behavior': 'Perilaku',
  'Position': 'Letak', 'Left': 'Kiri', 'Center': 'Tengah', 'Right': 'Kanan', 'Display': 'Layar', 'Primary': 'Utama', 'Size': 'Ukuran',
  'While closed': 'Saat tertutup', 'While open': 'Saat terbuka', 'Chat cards and reminders': 'Kartu chat dan pengingat',
  'Notch size': 'Ukuran notch', 'Panel size': 'Ukuran panel', 'Notification size': 'Ukuran notifikasi',
  'Keep chat history': 'Simpan riwayat chat', 'Older messages are deleted from the History tab': 'Pesan yang lebih lama dihapus dari tab History', '7 days': '7 hari', '30 days': '30 hari', '90 days': '90 hari',
  'Hide message text': 'Sembunyikan isi pesan', 'Chat cards say only what was sent, like "Sent a photo"': 'Kartu chat hanya menyebut jenisnya, seperti "Sent a photo"',
  'Hide when maximized': 'Sembunyikan saat jendela penuh', 'Top bump': 'Jendolan atas', 'A small bump stays at the top while hidden. Click it to open.': 'Jendolan kecil tetap di atas saat tersembunyi. Klik untuk membuka.',
  'Game Mode': 'Mode Game', 'Hide Sora during games': 'Sembunyikan Sora saat main game', 'Off': 'Mati', 'Auto': 'Otomatis', 'Always': 'Selalu',
  'Press Ctrl first…': 'Tekan Ctrl dulu…', 'Press a shortcut…': 'Tekan pintasan…',
  'Hold Ctrl, optionally Alt or Shift, then a key. Esc cancels.': 'Tahan Ctrl (boleh plus Alt atau Shift), lalu satu tombol. Esc untuk batal.',
  'Hold Ctrl, Alt, Shift or Win, then a key. Esc cancels.': 'Tahan Ctrl, Alt, Shift, atau Win, lalu satu tombol. Esc untuk batal.',
  'Could not record a shortcut. Try again.': 'Gagal merekam pintasan. Coba lagi.', 'Press and hold Ctrl first.': 'Tekan dan tahan Ctrl dulu.',
  'Use Ctrl + key, with either Alt or Shift.': 'Pakai Ctrl + tombol, dengan Alt atau Shift.', 'Hold Ctrl, Alt, Shift or Win first.': 'Tahan Ctrl, Alt, Shift, atau Win dulu.',
  'Use a letter, number, F-key, or navigation key.': 'Pakai huruf, angka, tombol F, atau tombol navigasi.',
  'Shortcut unavailable. Record another combination.': 'Pintasan tidak tersedia. Rekam kombinasi lain.', 'Could not load preferences. Reopen Settings to retry.': 'Gagal memuat pengaturan. Buka ulang Settings.',
  // AI Agent
  'AI Agent': 'AI Agent', 'Alerts': 'Peringatan', 'Sounds': 'Suara', 'Weekly recap': 'Rekap mingguan', 'Plan usage': 'Pemakaian paket',
  'Connect': 'Hubungkan', 'Disconnect': 'Putuskan', 'Reconnect': 'Hubungkan ulang', 'Reconnect: some hooks no longer reach this Sora.': 'Hubungkan ulang: sebagian hook tidak lagi sampai ke Sora ini.', 'Then run /hooks once': 'Lalu jalankan /hooks sekali', 'View only': 'Hanya lihat', 'Restart it once': 'Restart sekali',
  'View only. Restart it once': 'Hanya lihat. Restart sekali', 'View only. Run hermes plugins enable sora': 'Hanya lihat. Jalankan hermes plugins enable sora',
  'More options': 'Opsi lain', 'Approve Antigravity commands': 'Setujui perintah Antigravity', 'Reconnect Antigravity after changing': 'Hubungkan ulang Antigravity setelah diubah',
  'Sounds folder': 'Folder suara', 'Your own finish.wav, approval.wav, question.wav': 'finish.wav, approval.wav, question.wav milikmu', 'Open': 'Buka',
  'Other agents': 'Agent lain', 'Sends each event as JSON on stdin': 'Mengirim tiap event sebagai JSON lewat stdin', 'Copy command': 'Salin perintah',
  'What each agent can do': 'Kemampuan tiap agent', 'Agent': 'Agent', 'Activity': 'Aktivitas', 'Approval': 'Persetujuan', 'Questions': 'Pertanyaan', 'Changes': 'Perubahan',
  "Copied. Replace my-agent with the tool's name.": 'Tersalin. Ganti my-agent dengan nama tool-nya.',
  'File': 'File', 'Backup': 'Cadangan', 'Cancel': 'Batal', 'Install': 'Pasang', 'Remove': 'Hapus', 'None (the file is new)': 'Tidak ada (file baru)', 'No change.': 'Tidak ada perubahan.',
  // Meeting
  'Meeting': 'Meeting', 'Meeting recorder': 'Perekam meeting', 'Tell people when you record.': 'Beri tahu peserta saat kamu merekam.', 'Recording': 'Rekaman',
  'Save to': 'Simpan ke', 'Change': 'Ubah', 'Transcript language': 'Bahasa transkrip', 'Picking one is more accurate than Auto.': 'Pilih satu agar lebih akurat.',
  'Indonesian': 'Indonesia', 'English': 'Inggris', 'Transcript': 'Transkrip', 'Summary': 'Ringkasan', 'Optional': 'Opsional',
  'Lite': 'Ringan', 'Balanced': 'Seimbang', 'Powerful': 'Kuat', 'Short': 'Singkat', 'Standard': 'Standar', 'Deep': 'Mendalam',
  // package details from src/local_ai.rs
  'Fast, 4 GB RAM': 'Cepat, RAM 4 GB', 'Accurate, 8 GB RAM': 'Akurat, RAM 8 GB', 'Most accurate, 16 GB RAM': 'Paling akurat, RAM 16 GB',
  'Key points only': 'Poin penting saja', 'Topics and action items': 'Topik dan tindak lanjut', 'Detailed, for long meetings': 'Detail, untuk meeting panjang', 'Tells speakers apart': 'Membedakan pembicara',
  'Recommended': 'Disarankan',
  // Chat
  'Chat apps': 'Aplikasi chat', 'Other apps': 'Aplikasi lain', 'Notifications': 'Notifikasi',
  'WhatsApp replies': 'Balas WhatsApp', 'Answer WhatsApp messages from the notch.': 'Balas pesan WhatsApp dari notch.',
  'Unofficial WhatsApp.': 'WhatsApp tidak resmi.',
  ' Sora connects as a linked device. WhatsApp may limit or ban your account. Be careful!': ' Sora terhubung sebagai perangkat tertaut. WhatsApp bisa membatasi atau memblokir akunmu. Hati-hati!',
  'Account': 'Akun', 'Link': 'Tautkan', 'New code': 'Kode baru', 'Unlink': 'Lepas', 'QR code to link WhatsApp': 'Kode QR untuk menautkan WhatsApp',
  'On your phone open WhatsApp, then Settings, Linked devices, Link a device, and scan this code.': 'Di HP, buka WhatsApp, lalu Setelan, Perangkat tertaut, Tautkan perangkat, dan pindai kode ini.',
  'Not linked': 'Belum tertaut', 'Connecting…': 'Menghubungkan…', 'Scan the code below': 'Pindai kode di bawah', 'Let one more device in': 'Izinkan satu perangkat lagi', 'Press refresh to add another device': 'Tekan segarkan untuk menambah perangkat', 'Linked': 'Tertaut', 'Linked, offline': 'Tertaut, offline',
  'Not connected': 'Tidak terhubung', 'Offline': 'Offline', 'Helper missing': 'Helper tidak ada', 'Linking': 'Menautkan',
  'Not signed in': 'Belum masuk', 'Sign out': 'Keluar', 'Phone number': 'Nomor HP', 'Code': 'Kode', 'Two-step password': 'Kata sandi dua langkah', 'Next': 'Lanjut',
  'Starting…': 'Memulai…', 'Waiting for the code': 'Menunggu kode',
  'Waiting for your password': 'Menunggu kata sandi', 'Signed in': 'Sudah masuk', 'Signing out…': 'Keluar…', 'Not set up': 'Belum disiapkan',
  'Notification access': 'Akses notifikasi', 'Needed to show other chat apps': 'Dibutuhkan untuk aplikasi chat lain',
  'Discord, Instagram, Messenger, LINE, Signal, Slack and more show from their Windows notifications. A click opens the chat in its own app.': 'Discord, Instagram, Messenger, LINE, Signal, Slack, dan lainnya tampil dari notifikasi Windows. Klik untuk membuka chat di aplikasinya.',
  // What's New
  'New Settings': 'Settings baru', 'A cleaner layout, an Advanced section, and English or Indonesian.': 'Tampilan lebih rapi, bagian Lanjutan, dan pilihan bahasa Inggris atau Indonesia.',
  'Chat in the notch': 'Chat di notch', 'Chat apps show messages in the notch. Click one to open that chat.': 'Pesan dari aplikasi chat tampil di notch. Klik untuk membuka chat itu.',
  'Reminders from the notch': 'Pengingat dari notch', 'Timer and calendar reminders grow out of the notch.': 'Pengingat timer dan kalender muncul dari notch.',
  'Calmer floating notch': 'Notch melayang lebih tenang', 'Other windows never change it. A click opens it.': 'Jendela lain tidak mengubahnya. Klik untuk membuka.',
  // errors made in this page
  'Run Sora.exe to change settings': 'Jalankan Sora.exe untuk mengubah pengaturan', 'Something went wrong.': 'Terjadi kesalahan.',
};
// Text with a value inside: [English pattern, Indonesian with $1].
const PATTERNS = [
  [/^(.+) receives audio and transcripts\.$/, '$1 menerima audio dan transkrip.'],
  [/^Only the transcript goes to (.+)\.$/, 'Hanya transkrip yang dikirim ke $1.'],
  [/^Audio to (.+) · transcript to (.+)$/, 'Audio ke $1 · transkrip ke $2'],
  [/^Version (.+) is ready\.$/, 'Versi $1 siap dipasang.'], [/^Update to v(.*)$/, 'Perbarui ke v$1'], [/^Downloading (\d+)%$/, 'Mengunduh $1%'],
  [/^Display (\d+)$/, 'Layar $1'], [/^Install hooks for (.+)$/, 'Pasang hook untuk $1'], [/^Remove hooks from (.+)$/, 'Hapus hook dari $1'],
  [/^Linked as (.+)$/, 'Tertaut sebagai $1'], [/^Linked, offline as (.+)$/, 'Tertaut, offline sebagai $1'], [/^Signed in as (.+)$/, 'Masuk sebagai $1'],
];
const ATTRS = ['placeholder', 'aria-label'];
let lang = 'en';
try { lang = localStorage.getItem(KEY) === 'id' ? 'id' : 'en'; } catch {}

export const getLang = () => lang;
// The page is written for a PC: what a Mac calls these.
const MAC = {
  'When the PC is not used for': 'When the Mac is not used for',
  'Use an https:// address, or http:// only for a server on this PC.': 'Use an https:// address, or http:// only for a server on this Mac.',
};
const isMac = /Macintosh|Mac OS X/.test(navigator.userAgent);
export function t(en) {
  if (isMac && Object.hasOwn(MAC, en)) en = MAC[en];
  if (lang !== 'id' || !en) return en;
  if (Object.hasOwn(ID, en)) return ID[en];
  for (const [re, out] of PATTERNS) if (re.test(en)) return en.replace(re, out);
  return en;
}

// Per node: the English it was written with and what we last showed. A value that differs from what we showed was
// set by the page code, so it is the new English.
const textEn = new WeakMap(), attrEn = new WeakMap();
const skip = n => !!n.parentElement?.closest('script,style,code,pre,[data-no-i18n]');
function doText(node) {
  if (skip(node)) return;
  const shown = node.nodeValue, seen = textEn.get(node);
  const en = seen && seen.shown === shown ? seen.en : shown, want = t(en);
  textEn.set(node, { en, shown: want });
  if (shown !== want) node.nodeValue = want;
}
function doAttrs(el) {
  let saved = attrEn.get(el); if (!saved) attrEn.set(el, saved = {});
  for (const a of ATTRS) {
    if (!el.hasAttribute(a)) continue;
    const shown = el.getAttribute(a), seen = saved[a];
    const en = seen && seen.shown === shown ? seen.en : shown, want = t(en);
    saved[a] = { en, shown: want };
    if (shown !== want) el.setAttribute(a, want);
  }
}
function walk(root) {
  if (root.nodeType === 3) return doText(root);
  if (root.nodeType !== 1) return;
  doAttrs(root);
  for (const el of root.querySelectorAll('[placeholder],[aria-label]')) doAttrs(el);
  const it = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = it.nextNode(); n; n = it.nextNode()) if (n.nodeValue.trim()) doText(n);
}
const watcher = new MutationObserver(records => {
  for (const r of records) {
    if (r.type === 'characterData') doText(r.target);
    else if (r.type === 'attributes') doAttrs(r.target);
    else r.addedNodes.forEach(walk);
  }
  watcher.takeRecords(); // our own edits above
});

export function setLang(next) {
  lang = next === 'id' ? 'id' : 'en';
  try { localStorage.setItem(KEY, lang); } catch {}
  document.documentElement.lang = lang;
  walk(document.body); watcher.takeRecords();
}
export function startI18n() {
  document.documentElement.lang = lang;
  walk(document.body);
  watcher.observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ATTRS });
}
