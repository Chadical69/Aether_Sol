use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::{cell::RefCell, time::Duration};

thread_local! {
    static MEDIA: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

pub fn install(hwnd: Option<*mut std::ffi::c_void>, listener: async_channel::Sender<(&'static str,Option<f64>)>) {
    let Ok(mut controls) = MediaControls::new(PlatformConfig { display_name:"Aether",dbus_name:"Aether",hwnd }) else { return; };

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
            _ => return,
        };
        let _ = listener.try_send((name,value));
    }).is_ok() {
        MEDIA.with(|slot| slot.replace(Some(controls)));
    }
}

fn signed(direction: SeekDirection, seconds: f64) -> f64 {
    match direction { SeekDirection::Forward => seconds, SeekDirection::Backward => -seconds }
}

pub fn media_state(info: Option<&crate::Track>, playing: bool, running: bool, position: f64) {
    MEDIA.with(|slot| {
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
    });
}


pub fn hotkeys(tx:async_channel::Sender<(&'static str,Option<f64>)>){
    use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*,WindowsAndMessaging::*};
    std::thread::spawn(move||unsafe{
        let keys=[(VK_SPACE,"toggle"),(VK_RIGHT,"next"),(VK_LEFT,"previous")];
        for (i,(key,_)) in keys.iter().enumerate(){
            RegisterHotKey(std::ptr::null_mut(),i as i32,MOD_CONTROL|MOD_SHIFT|MOD_NOREPEAT,*key as u32);
        }
        let mut msg:MSG=std::mem::zeroed();
        while GetMessageW(&mut msg,std::ptr::null_mut(),WM_HOTKEY,WM_HOTKEY)>0 {
            if let Some((_,action))=keys.get(msg.wParam){
                if tx.try_send((*action,None)).is_err(){break}
            }
        }
    });
}
