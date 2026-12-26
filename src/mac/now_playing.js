// What is playing on this Mac, in any app (a browser's YouTube tab, VLC, Podcasts ...), one line of JSON a second.
// macOS 15.4 and later tell this to Apple's own programs only; osascript is one, so it runs this for Sora (now_playing.rs).
// It ends by itself when Sora is gone (nobody reads its lines), and now and then to give its memory back.
ObjC.import('Foundation');
function run() {
    $.NSBundle.bundleWithPath('/System/Library/PrivateFrameworks/MediaRemote.framework/').load;
    const media = $.NSClassFromString('MRNowPlayingRequest');
    const out = $.NSFileHandle.fileHandleWithStandardOutput;
    const text = v => { try { const s = ObjC.unwrap(v); return s === undefined || s === null ? '' : String(s); } catch (_) { return ''; } };
    const number = v => { const n = Number(text(v)); return isFinite(n) ? n : 0; };
    let shown = '', cover = '';
    for (let i = 0; i < 900; i++) {
        let line = { ok: false };
        try {
            const item = media.localNowPlayingItem;
            line.ok = true;
            const info = item.nowPlayingInfo;
            const get = k => info.objectForKey('kMRMediaRemoteNowPlayingInfo' + k);
            line.title = text(get('Title'));
            if (line.title) {
                line.artist = text(get('Artist'));
                line.album = text(get('Album'));
                line.duration = number(get('Duration'));
                line.rate = number(get('PlaybackRate'));
                line.position = number(get('ElapsedTime'));
                try { const at = get('Timestamp').timeIntervalSinceNow; if (line.rate > 0 && at < 0) line.position -= at * line.rate; } catch (_) {}
                line.playing = line.rate > 0;
                try { line.playing = !!media.localIsPlaying; } catch (_) {}
                const client = media.localNowPlayingPlayerPath.client;
                // A web page plays in a helper of its browser.
                line.app = text(client.parentApplicationBundleIdentifier) || text(client.bundleIdentifier);
                // The picture only once for each title: it is large.
                const key = line.app + '|' + line.title + '|' + line.artist;
                if (key !== shown) { shown = key; cover = ''; }
                if (!cover) {
                    try { const data = get('ArtworkData'); if (data.length > 0 && data.length < 4194304) { cover = 'sent'; line.art = text(data.base64EncodedStringWithOptions(0)); line.mime = text(get('ArtworkMIMEType')); } } catch (_) {}
                }
            }
        } catch (_) {}
        out.writeData($(JSON.stringify(line) + '\n').dataUsingEncoding($.NSUTF8StringEncoding));
        $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(1));
    }
}
