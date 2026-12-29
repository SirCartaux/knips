//! Ton über WASAPI: Systemton mithören, Mikrofon aufnehmen, eigene Töne und Videoton abspielen.
use super::*;
use std::{sync::atomic::{AtomicBool, Ordering}, time::Duration};
use windows::Win32::{Devices::FunctionDiscovery::PKEY_Device_FriendlyName, Media::Audio::*, System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ}};
fn e(x: windows::core::Error) -> String { x.message() }
fn format(ch: u16) -> WAVEFORMATEX { WAVEFORMATEX { wFormatTag: 3, nChannels: ch, nSamplesPerSec: 48000, nAvgBytesPerSec: 48000 * 4 * u32::from(ch), nBlockAlign: 4 * ch, wBitsPerSample: 32, cbSize: 0 } }
/// Windows rechnet in unser Format um: 48 kHz, 32 Bit Fließkomma.
fn client(d: &IMMDevice, ch: u16, extra: u32) -> Result<IAudioClient, String> { unsafe { let c: IAudioClient = d.Activate(CLSCTX_ALL, None).map_err(e)?; c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | extra, 2_000_000, 0, &format(ch), None).map_err(e)?; Ok(c) } }
fn devices() -> Result<IMMDeviceEnumerator, String> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(e) }
/// Hört zu, bis `stop` gesetzt ist. `mic`: None = Systemton (zwei Kanäle), sonst Mikrofon (ein Kanal), leer = Standardgerät.
pub fn listen(mic: Option<&str>, stop: &AtomicBool, f: &mut dyn FnMut(f64, &[f32])) -> Result<(), String> {
    let _c = Com::new(); let ch = if mic.is_some() { 1u16 } else { 2 }; let mut bad = 0;
    while !stop.load(Ordering::Acquire) {
        let r = (|| -> Result<(), String> { unsafe {
            let en = devices()?; let d = match mic { None => en.GetDefaultAudioEndpoint(eRender, eConsole), Some("") => en.GetDefaultAudioEndpoint(eCapture, eConsole), Some(id) => en.GetDevice(p(&wide(id))).or_else(|_| en.GetDefaultAudioEndpoint(eCapture, eConsole)) }.map_err(e)?;
            let c = client(&d, ch, if mic.is_none() { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 })?; let cap: IAudioCaptureClient = c.GetService().map_err(e)?; c.Start().map_err(e)?;
            while !stop.load(Ordering::Acquire) { let mut n = cap.GetNextPacketSize().map_err(e)?; let t = crate::ffi::now(); let mut left = n; while n > 0 { let (mut b, mut k, mut fl) = (std::ptr::null_mut(), 0u32, 0u32); cap.GetBuffer(&mut b, &mut k, &mut fl, None, None).map_err(e)?; let v = if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 { vec![0f32; k as usize * ch as usize] } else { std::slice::from_raw_parts(b.cast::<f32>(), k as usize * ch as usize).to_vec() }; cap.ReleaseBuffer(k).map_err(e)?; f(t - f64::from(left.max(k)) / 48000.0, &v); n = cap.GetNextPacketSize().map_err(e)?; left = n; } std::thread::sleep(Duration::from_millis(8)); }
            let _ = c.Stop(); Ok(())
        } })();
        // Gerät abgezogen oder gewechselt: mit dem neuen Standardgerät weitermachen.
        if let Err(m) = r { bad += 1; if bad > 40 { return Err(m); } std::thread::sleep(Duration::from_millis(250)); }
    } Ok(())
}
/// Spielt ab, solange `f` Nachschub liefert (zwei Kanäle).
pub fn stream(f: &mut dyn FnMut(&mut [f32]) -> bool) {
    let _c = Com::new(); let r = (|| -> Result<(), String> { unsafe {
        let d = devices()?.GetDefaultAudioEndpoint(eRender, eConsole).map_err(e)?; let c = client(&d, 2, 0)?; let n = c.GetBufferSize().map_err(e)?; let out: IAudioRenderClient = c.GetService().map_err(e)?; let want = n.min(48 * 70); let mut on = false; let mut more = true;
        while more { let have = c.GetCurrentPadding().map_err(e)?; let k = want.saturating_sub(have); if k > 240 { let mut b = vec![0f32; k as usize * 2]; more = f(&mut b); let q = out.GetBuffer(k).map_err(e)?; std::ptr::copy_nonoverlapping(b.as_ptr(), q.cast::<f32>(), b.len()); out.ReleaseBuffer(k, 0).map_err(e)?; if !on { on = true; c.Start().map_err(e)?; } } std::thread::sleep(Duration::from_millis(5)); }
        for _ in 0..60 { if c.GetCurrentPadding().map_err(e)? == 0 { break; } std::thread::sleep(Duration::from_millis(5)); } let _ = c.Stop(); Ok(())
    } })(); if let Err(m) = r { eprintln!("Ton: {m}"); }
}
pub fn play(v: &[f32]) { let mut i = 0; stream(&mut |b| { for o in b.chunks_exact_mut(2) { let x = v.get(i).copied().unwrap_or(0.0); o.fill(x); i += 1; } i < v.len() }); }
pub fn beep() { unsafe { let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONWARNING); } }
pub fn mics() -> Vec<(String, String)> { std::thread::spawn(|| { let _c = Com::new(); (|| -> Result<Vec<(String, String)>, String> { unsafe { let l = devices()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE).map_err(e)?; let mut v = vec![]; for i in 0..l.GetCount().map_err(e)? { let d = l.Item(i).map_err(e)?; let id = d.GetId().map_err(e)?; let s = id.to_string().unwrap_or_default(); CoTaskMemFree(Some(id.0.cast())); let n = d.OpenPropertyStore(STGM_READ).and_then(|q| q.GetValue(&PKEY_Device_FriendlyName)).map(|v| v.to_string()).unwrap_or_default(); v.push((s, n)); } Ok(v) } })().unwrap_or_default() }).join().unwrap_or_default() }
/// Windows kann Programmen das Mikrofon sperren; dann ist der Wert „Deny“.
pub fn mic_state() -> isize { let mut b = [0u16; 32]; let mut n = 64u32; let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\microphone"), w!("Value"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) }; if r.is_ok() && text(&b) == "Deny" { 2 } else { 3 } }
