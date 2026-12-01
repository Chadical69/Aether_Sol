use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::{cell::RefCell, time::Duration};
use tauri::{AppHandle, Emitter, Manager};

thread_local! {
    static MEDIA: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

pub fn install(app: &AppHandle) {
    #[cfg(target_os="windows")]
    let hwnd = app.get_webview_window("main").and_then(|window| window.hwnd().ok()).map(|handle| handle.0.cast());
    #[cfg(not(target_os="windows"))]
    let hwnd = None;

    let Ok(mut controls) = MediaControls::new(PlatformConfig { display_name:"Aether",dbus_name:"Aether",hwnd }) else { return; };
    let listener = app.clone();
    if controls.attach(move |event| {
        let (name, value) = match event {
            MediaControlEvent::Play => ("play",None),
            MediaControlEvent::Pause => ("pause",None),
            MediaControlEvent::Toggle => ("toggle",None),
            MediaControlEvent::Next => ("next",None),
            MediaControlEvent::Previous => ("previous",None),
            MediaControlEvent::Stop => ("stop",None),
            MediaControlEvent::SetPosition(position) => ("position",Some(position.0.as_secs_f64())),
            MediaControlEvent::Seek(direction) => ("relative",Some(signed(direction,10.0))),
            MediaControlEvent::SeekBy(direction,amount) => ("relative",Some(signed(direction,amount.as_secs_f64()))),
            MediaControlEvent::SetVolume(volume) => ("volume",Some(volume)),
            MediaControlEvent::Raise => {
                if let Some(window) = listener.get_webview_window("main") { let _ = window.show(); let _ = window.set_focus(); }
                return;
            }
            _ => return,
        };
        let _ = listener.emit("media-action",(name,value));
    }).is_ok() {
        MEDIA.with(|slot| slot.replace(Some(controls)));
    }
}

fn signed(direction: SeekDirection, seconds: f64) -> f64 {
    match direction { SeekDirection::Forward => seconds, SeekDirection::Backward => -seconds }
}

#[tauri::command]
pub fn media_state(app: AppHandle, info: Option<crate::Track>, playing: bool, running: bool, position: f64) {
    let _ = app.run_on_main_thread(move || MEDIA.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(controls) = slot.as_mut() else { return; };
        if let Some(track) = &info {
            let _ = controls.set_metadata(MediaMetadata {
                title:Some(&track.title), album:Some(&track.album), artist:Some(&track.artist), cover_url:None,
                duration:Duration::try_from_secs_f64(track.duration).ok(),
            });
        }
        let progress = Duration::try_from_secs_f64(position).ok().map(MediaPosition);
        let state = if !running { MediaPlayback::Stopped }
            else if playing { MediaPlayback::Playing {progress} }
            else { MediaPlayback::Paused {progress} };
        let _ = controls.set_playback(state);
    }));
}

