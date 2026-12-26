//! What is playing, for the mascot: music makes it dance, a film puts its glasses on, anything else leaves it be.
//! Strict on purpose: without clear evidence it is `Other` (a lecture must never start a dance).

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind { Music, Film, Other }

const MUSIC_APPS: [&str; 8] = ["spotify", "applemusic", "foobar2000", "aimp", "musicbee", "tidal", "deezer", "amazonmusic"];
const FILM_APPS: [&str; 9] = ["netflix", "primevideo", "disney", "zunevideo", "hbomax", "appletv", "crunchyroll", "iqiyi", "wetv"];
/// Players that play both: the file's ending or a named artist decides.
const PLAYERS: [&str; 5] = ["vlc", "mpv", "potplayer", "mpc-", "zunemusic"];
const BROWSERS: [&str; 7] = ["chrome", "msedge", "firefox", "308046b0af4a39cb", "brave", "opera", "vivaldi"];
const VIDEO_FILES: [&str; 6] = [".mkv", ".mp4", ".avi", ".mov", ".webm", ".m4v"];
/// Whole words or phrases in a title that say it is a song (punctuation counts as a space).
const MUSIC_WORDS: [&str; 52] = [
    "official video", "official music video", "official audio", "official mv", "official lyric", "official visualizer",
    "music video", "mv", "m v", "lyric", "lyrics", "lirik", "video lirik", "lirik lagu", "visualizer", "audio only",
    "karaoke", "instrumental", "remix", "remastered", "acoustic", "akustik", "unplugged", "cover by", "cover version",
    "song cover", "cover lagu", "lagu", "feat", "ft", "prod by", "lofi", "lo fi", "slowed", "reverb", "sped up",
    "nightcore", "mashup", "medley", "dj", "koplo", "dangdut", "full album", "playlist", "ost", "soundtrack",
    "original sound track", "live performance", "live at", "live session", "live music", "concert",
];
/// Words of a video that talks: they win over the song words above ("Tutorial gitar lagu ...").
const TALK_WORDS: [&str; 26] = [
    "tutorial", "how to", "cara", "belajar", "kursus", "kuliah", "lesson", "course", "review", "reaction", "reacts",
    "podcast", "interview", "wawancara", "news", "berita", "explained", "penjelasan", "gameplay", "documentary",
    "dokumenter", "trailer", "vlog", "ceramah", "kajian", "behind the scenes",
];
/// " a title like this " so that a phrase only matches whole words.
fn spaced(text: &str) -> String {
    format!(" {} ", text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
}
fn says(text: &str, words: &[&str]) -> bool { words.iter().any(|w| text.contains(&format!(" {w} "))) }
const STREAMING: [&str; 18] = [
    "netflix", "prime video", "disney+", "hbo max", "vidio", "iqiyi", "wetv", "viu", "iflix", "apple tv", "bein sports",
    "bstation", "bilibili", "crunchyroll", "curiosity stream", "curiositystream", "mubi", "iq.com",
];

/// A tab or page named after a streaming service: "Netflix - Google Chrome", "Loki | Disney+", "... - Watch on Crunchyroll".
fn streaming_page(name: &str) -> bool {
    name.split('|').flat_map(|p| p.split(" - ")).any(|part| {
        let part = part.trim_start();
        let part = part.strip_prefix("watch on ").unwrap_or(part);
        STREAMING.iter().any(|s| part.strip_prefix(s).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric())))
    })
}

/// An app that shows web pages, or plays films and music alike: by itself it says nothing about what plays.
#[cfg(not(win))]
pub(crate) fn shows_video(source: &str) -> bool { let s = source.to_lowercase(); BROWSERS.iter().chain(&PLAYERS).chain(&FILM_APPS).any(|a| s.contains(a)) }
/// Several things can play at once: a film wins over music, music over nothing.
pub(crate) fn busiest(kinds: impl IntoIterator<Item = Kind>) -> Kind {
    kinds.into_iter().fold(Kind::Other, |a, k| match (a, k) { (Kind::Film, _) | (_, Kind::Film) => Kind::Film, (Kind::Music, _) | (_, Kind::Music) => Kind::Music, _ => Kind::Other })
}

/// `windows` are the titles of the browser windows now open (only the front tab of each shows in one).
pub(crate) fn kind(source: &str, title: &str, artist: &str, album: &str, windows: &[String]) -> Kind {
    let [source, title, artist] = [source, title, artist].map(|s| s.trim().to_lowercase());
    let from = |list: &[&str]| list.iter().any(|a| source.contains(a));
    if from(&FILM_APPS) { return Kind::Film; }
    if from(&MUSIC_APPS) { return Kind::Music; }
    if from(&PLAYERS) {
        return if VIDEO_FILES.iter().any(|e| title.ends_with(e)) { Kind::Film } else if !artist.is_empty() { Kind::Music } else { Kind::Other };
    }
    if !from(&BROWSERS) { return Kind::Other; }
    let tab_on = |site: &str| !title.is_empty() && windows.iter().map(|w| w.to_lowercase()).any(|w| w.contains(site) && w.contains(&title));
    // What the site or the channel itself says: always music.
    if tab_on("youtube music") || artist.ends_with("- topic") || artist.contains("vevo") || !album.trim().is_empty() { return Kind::Music; }
    let words = spaced(&title);
    if !says(&words, &TALK_WORDS) && (says(&words, &MUSIC_WORDS) || says(&spaced(&artist), &["music", "records", "official music", "musik"])) { return Kind::Music; }
    // Any other YouTube video is watched.
    if tab_on("- youtube") { return Kind::Film; }
    // The page playing it is a streaming service's.
    if !title.is_empty() && windows.iter().map(|w| w.to_lowercase()).any(|w| w.contains(&title) && streaming_page(&w)) { return Kind::Film; }
    // A named channel or artist means the sound is not the streaming page left open in another window.
    if streaming_page(&title) || artist.is_empty() && windows.iter().any(|w| streaming_page(&w.to_lowercase())) { return Kind::Film; }
    Kind::Other
}

#[cfg(test)]
mod tests {
    use super::{busiest, kind, Kind};
    fn win(t: &str) -> Vec<String> { vec![t.to_string()] }
    #[test]
    fn only_clear_music_dances() {
        assert_eq!(kind("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Song", "Band", "", &[]), Kind::Music);
        assert_eq!(kind("Chrome", "Song", "Band - Topic", "", &[]), Kind::Music);
        assert_eq!(kind("MSEdge", "Band - Song (Official Music Video)", "Band", "", &[]), Kind::Music);
        assert_eq!(kind("Chrome", "Song", "Band", "Album", &[]), Kind::Music);
        assert_eq!(kind("Chrome", "Song", "Band", "", &win("Song | YouTube Music - Google Chrome")), Kind::Music);
        for song in ["Band - Judul (Lirik)", "Judul [Lyrics]", "Judul - Cover by Ani", "DJ Judul Remix", "Judul ft. Budi", "Judul (Akustik)", "Full Album 2024", "Judul | OST Film"] {
            assert_eq!(kind("Chrome", song, "Kanal", "", &[]), Kind::Music, "{song}");
        }
        assert_eq!(kind("Chrome", "Judul", "Aquarius Musikindo Records", "", &[]), Kind::Music);
    }
    #[test]
    fn other_youtube_videos_are_watched() {
        for video in ["Belajar Kalkulus integral", "Tutorial gitar lagu Judul", "Review album lirik terbaik", "Why Netflix raised prices", "Discover the software"] {
            assert_eq!(kind("Chrome", video, "Kanal", "", &win(&format!("(2) {video} - YouTube - Google Chrome"))), Kind::Film, "{video}");
        }
        // Without its tab in front there is no proof it is YouTube.
        assert_eq!(kind("Chrome", "Belajar Kalkulus", "Kanal", "", &win("Kotak masuk - Google Chrome")), Kind::Other);
        assert_eq!(kind("vlc.exe", "rekaman", "", "", &[]), Kind::Other);
        assert_eq!(kind("Zoom.exe", "Meeting", "", "", &[]), Kind::Other);
    }
    #[test]
    fn a_film_wins_over_music_playing_with_it() {
        assert_eq!(busiest([Kind::Music, Kind::Film]), Kind::Film);
        assert_eq!(busiest([Kind::Film, Kind::Music, Kind::Other]), Kind::Film);
        assert_eq!(busiest([Kind::Other, Kind::Music]), Kind::Music);
        assert_eq!(busiest([]), Kind::Other);
    }
    #[test]
    fn films_and_series() {
        assert_eq!(kind("4DF9E0F8.Netflix_mcm4njqhnhss8!Netflix.App", "Episode 1", "", "", &[]), Kind::Film);
        assert_eq!(kind("Chrome", "Netflix", "", "", &[]), Kind::Film);
        assert_eq!(kind("MSEdge", "Episode 1", "", "", &win("Netflix - Personal - Microsoft Edge")), Kind::Film);
        assert_eq!(kind("308046B0AF4A39CB", "Loki", "", "", &win("Loki | Disney+ — Mozilla Firefox")), Kind::Film);
        assert_eq!(kind("vlc.exe", "Film.2024.mkv", "", "", &[]), Kind::Film);
        for page in ["Apple TV+", "beIN SPORTS CONNECT", "Bstation", "Crunchyroll", "CuriosityStream", "iQIYI", "MUBI", "Viu", "WeTV", "iflix", "Prime Video"] {
            assert_eq!(kind("Chrome", "Episode 1", "", "", &win(&format!("{page} - Google Chrome"))), Kind::Film, "{page}");
        }
        assert_eq!(kind("Chrome", "Frieren", "Serial", "", &win("Frieren - Watch on Crunchyroll - Google Chrome")), Kind::Film);
        assert_eq!(kind("AppleInc.AppleTVWin_nzyj5cx40ttqa!App", "Episode 1", "", "", &[]), Kind::Film);
        // Netflix left open in another window does not turn a lecture into a film.
        assert_eq!(kind("Chrome", "Kuliah", "Dosen", "", &win("Netflix - Google Chrome")), Kind::Other);
        assert_eq!(kind("Chrome", "Klip", "", "", &win("Viusual design - Google Chrome")), Kind::Other);
    }
}
