use super::{ai, config, key_get, signature, CloudConfig, Value, MODEL};
use crate::{cloud_ai::{base_url, endpoint_ok, model_ok, service_label}, desktop::Preferences};
use serde_json::json;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

fn cache(app: &AppHandle, provider: &str) -> Result<PathBuf,String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join(format!("{provider}-meeting-models.json")))
}

fn gemini_audio(id: &str) -> bool {
    id.starts_with("gemini-") && !["image","tts","embedding","robotic","live","computer-use","research","audio-dialog","translate"].iter().any(|tag| id.contains(tag))
}
fn speech_name(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    lower.contains("whisper") || lower.contains("transcrib") || lower.contains("transcription") || lower.contains("-asr")
}
pub(super) fn catalog(c: &CloudConfig, key: &str, v: &Value) -> Value {
    let mut ids = Vec::new();
    let mut speech = Vec::new();
    let mut audio_chat = Vec::new();
    if c.provider == "gemini" {
        ids = crate::cloud_ai::gemini_models(v);
        speech.extend(ids.iter().filter(|s| gemini_audio(s)).cloned());
    } else {
        for item in v["data"].as_array().into_iter().flatten() {
            let Some(id) = item["id"].as_str().filter(|id| model_ok(id)) else { continue };
            let has = |p: &str, tag: &str| item.pointer(p).and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v == tag));
            let transcribes = item.pointer("/capabilities/transcription")==Some(&Value::Bool(true)) || has("/endpoints","/v1/audio/transcriptions") || has("/supported_endpoints","/audio/transcriptions") || speech_name(id);
            if transcribes { speech.push(id.to_string()); }
            if has("/architecture/input_modalities","audio") || has("/input_modalities","audio") {
                audio_chat.push(id.to_string());
            }
            if !transcribes && !["embedding","moderation","-tts","image-generation","-realtime"].iter().any(|s|id.contains(s)) { ids.push(id.to_string()); }
        }
    }
    json!({"key":signature(key),"base":base_url(c),"summaries":ids,"speech":speech,"chat_audio":audio_chat})
}
pub(crate) fn remember(app:&AppHandle,c:&CloudConfig,key:&str,status:u16,v:&Value)->Result<(),String> {
    if key_get(app,&speech_key(c)).unwrap_or_default() != key {return Ok(())}
    if matches!(status,401|403) {
        if matches!(c.provider.as_str(),"speech"|"audio-chat"|"deepgram"){
            if separate(app).as_ref()==Some(c){if let Some(path)=separate_file(app){ai::atomic_save(&path,&serde_json::to_vec(&(c,"")).map_err(|e|e.to_string())?)?;}}
        }else if verified_list(app,c).is_some(){
            let _=std::fs::remove_file(cache(app,&c.provider)?);
        }
        return Ok(())
    }
    let current=config(app);
    if current.provider!=c.provider || base_url(&current)!=base_url(c){return Ok(())}
    let p=cache(app,&c.provider)?;
    if status==200 {ai::atomic_save(&p,&serde_json::to_vec(&catalog(c,key,v)).map_err(|e|e.to_string())?)?;}
    Ok(())
}
fn verified_list(app:&AppHandle,c:&CloudConfig)->Option<Value>{
    if !c.on || (c.provider=="other" && !endpoint_ok(&c.url)) {return None}
    let key=key_get(app,&c.provider).unwrap_or_default();
    if key.is_empty() && !(c.provider=="other" && reqwest::Url::parse(&c.url).is_ok_and(|u| matches!(u.host_str(),Some("localhost"|"127.0.0.1"|"[::1]")))) {return None}
    let mut v:Value=serde_json::from_slice(&std::fs::read(cache(app,&c.provider).ok()?).ok()?).ok()?;
    if c.provider=="openai" && v.get("base").is_none() && v["audio"]==true {
        v["base"]=json!(base_url(c)); v["speech"]=json!([MODEL]);
    }
    (v["key"]==signature(&key) && v["base"]==base_url(c)).then_some(v)
}
fn contains(v:&Value,field:&str,id:&str)->bool {v[field].as_array().is_some_and(|a|a.iter().any(|s|s==id))}
#[derive(Clone)]
pub(crate) struct Route {
    pub audio:CloudConfig,
    pub model:String,
    pub chat:bool,
    pub local:bool,
    pub target:String,
    pub label:String,
}
fn picked(v:&Value,c:&CloudConfig,custom:&str)->Option<(String,bool)> {
    if c.provider=="other" && !custom.is_empty() {
        if !model_ok(custom) {return None}
        return Some((custom.into(),contains(v,"chat_audio",custom) && !contains(v,"speech",custom)));
    }
    if c.provider=="gemini" && contains(v,"speech",&c.model) {return Some((c.model.clone(),false))}
    let speech=v["speech"].as_array()?;
    for preferred in [MODEL,"whisper-large-v3-turbo","whisper-large-v3","whisper-1"] {
        if speech.iter().any(|m|m==preferred) {return Some((preferred.into(),false))}
    }
    let id=speech.iter().filter_map(Value::as_str).find(|s|s.contains("flash") && !s.contains("preview")).or_else(||speech.first()?.as_str());
    if let Some(id)=id {return Some((id.into(),false))}
    if contains(v,"chat_audio",&c.model) {return Some((c.model.clone(),true))}
    v["chat_audio"].as_array()?.first()?.as_str().map(|s|(s.into(),true))
}

pub(crate) fn route(app:&AppHandle,summary:&CloudConfig,p:&Preferences)->Option<Route>{
    let list=verified_list(app,summary)?;
    if !contains(&list,"summaries",&summary.model) {return None}
    let service=match p.meeting_speech_service.as_str() {
        ""|"auto"=>summary.provider.as_str(),
        "local"|"openai"|"gemini"|"other"|"separate"=>p.meeting_speech_service.as_str(),
        _=>return None,
    };
    let audio=if service=="separate" {separate(app)?} else {CloudConfig{provider:service.into(),..summary.clone()}};
    let selected=if service=="separate" {Some((audio.model.clone(),audio.provider=="audio-chat"))}else if service=="local" || service=="claude" {None} else {
        let models=if service==summary.provider {Some(list)} else {verified_list(app,&audio)};
        models.and_then(|v|picked(&v,&audio,&p.meeting_speech_model))
    };
    let local=selected.is_none();
    if local && (!(matches!(p.meeting_speech_service.as_str(),""|"auto"|"local")) || !p.feature_local_ai || !ai::has_meeting_asr(app)) {return None}
    let (model,chat)=selected.unwrap_or_default();
    let audio_base=if local {"local"}else{base_url(&audio)};
    let target=format!("{}|{}|{}|{}",summary.provider,base_url(summary),if local {"local"}else{service},audio_base);
    let label=if local {"On device".into()}else{service_label(&audio)};
    Some(Route{audio,model,chat,local,target,label})
}
pub(crate) fn speech_key(c:&CloudConfig)->String {
    if matches!(c.provider.as_str(),"speech"|"audio-chat"|"deepgram"){format!("speech-{}",signature(&c.url))}else{c.provider.clone()}
}
fn separate_file(app:&AppHandle)->Option<PathBuf>{Some(app.path().app_data_dir().ok()?.join("meeting-speech.json"))}
fn stored_speech(app:&AppHandle)->Option<(CloudConfig,String)>{
    serde_json::from_slice(&std::fs::read(separate_file(app)?).ok()?).ok()
}
pub(crate) fn speech_settings(app:&AppHandle)->Option<CloudConfig>{stored_speech(app).map(|(c,_)|c)}
pub(crate) fn separate(app:&AppHandle)->Option<CloudConfig>{
    let (c,stamp)=stored_speech(app)?;
    (endpoint_ok(&c.url) && model_ok(&c.model) && key_get(app,&speech_key(&c)).is_some_and(|k|signature(&k)==stamp)).then_some(c)
}
pub(crate) async fn setup(app:&AppHandle,url:String,model:String,key:String,chat:bool)->Result<(),String>{
    let path=separate_file(app).ok_or("No settings folder.")?;
    let old=speech_settings(app);
    let url=url.trim().trim_end_matches('/');
    if url.is_empty() {
        if let Some(c)=old {crate::cloud_ai::key_set(app,&speech_key(&c),"")?;}
        if path.is_file(){std::fs::remove_file(path).map_err(|e|e.to_string())?;}
        return Ok(())
    }
    let addr=reqwest::Url::parse(url).map_err(|_|"Enter a valid API base URL.")?;
    if !endpoint_ok(url) || addr.query().is_some() || addr.fragment().is_some() || !model_ok(model.trim()) {return Err("Enter a secure API base URL and a transcription model ID.".into())}
    let provider=if addr.host_str()==Some("api.deepgram.com"){"deepgram"}else if chat{"audio-chat"}else{"speech"};
    let c=CloudConfig{on:true,provider:provider.into(),url:url.into(),model:model.trim().into()};
    let slot=speech_key(&c);
    let key=if key.trim().is_empty(){key_get(app,&slot).unwrap_or_default()}else{key.trim().to_string()};
    if key.is_empty() || key.len()>400 || key.chars().any(|c|c.is_control() || c.is_whitespace()){return Err("Enter the API key for this speech service.".into())}
    let http=super::client()?;
    let probe=super::Upload::wav(&[0;32000]);
    let verify=||super::transcription_request(&http,url,provider,&c.model,chat,&key,&probe,"auto");
    let (status,v)=match verify().await {
        Err(super::SpeechError::Retry(wait)) if wait.as_secs()<=5 => {
            tokio::time::sleep(wait.max(std::time::Duration::from_secs(1))).await;
            verify().await?
        }
        result => result?,
    };
    if !(200..300).contains(&status){return Err(super::api_error(&service_label(&c),status,&v))}
    super::response_text(provider,chat,&v)?;
    crate::cloud_ai::key_set(app,&slot,&key)?;
    ai::atomic_save(&path,&serde_json::to_vec(&(&c,signature(&key))).map_err(|e|e.to_string())?)?;
    if let Some(old)=old {if speech_key(&old)!=slot {crate::cloud_ai::key_set(app,&speech_key(&old),"")?;}}
    Ok(())
}
pub(crate) fn consent(p:&Preferences,r:&Route,c:&CloudConfig)->bool {
    p.meeting_cloud_audio && (p.meeting_cloud_target==r.target || (p.meeting_cloud_target.is_empty() && c.provider=="openai" && r.audio.provider=="openai" && !r.local))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discover_different_audio_protocols_without_billing() {
        let c=CloudConfig{provider:"other".into(),url:"https://example.org/v1".into(),..Default::default()};
        let v=catalog(&c,"key",&json!({"data":[{"id":"speech/custom","supported_endpoints":["/audio/transcriptions"]},{"id":"text"},{"id":"chat","architecture":{"input_modalities":["text","audio"]}}]}));
        assert_eq!(picked(&v,&c,""),Some(("speech/custom".into(),false)));
        assert_eq!(picked(&v,&c,"chat"),Some(("chat".into(),true)));
        assert!(contains(&v,"summaries","text"));
        assert!(!contains(&v,"summaries","speech/custom"));
    }
}
