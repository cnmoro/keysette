//! The UI publishes a timestamp only. The WASAPI event thread owns synthesis,
//! the beat clock, both decks and all effect storage.
use crate::{
    engine::Config,
    player::{Controls, Player},
};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::{thread, time::Duration};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{Com::*, Threading::*},
    },
    core::{Interface, Result, w},
};

struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
struct Priority(HANDLE);
impl Drop for Priority {
    fn drop(&mut self) {
        unsafe {
            let _ = AvRevertMmThreadCharacteristics(self.0);
        }
    }
}

pub fn launch(c: Arc<Controls>, cfg: Config) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        // This dedicated thread creates, uses and releases every COM object.
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        let mut player = None;
        while !c.stop.load(Relaxed) {
            let _ = stream(&c, cfg, &mut player);
            c.online.store(false, Relaxed);
            for _ in 0..20 {
                if c.stop.load(Relaxed) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
        unsafe {
            CoUninitialize();
        }
    })
}

// Ask for a supported period near 5 ms. Drivers with a locked shared engine
// or without IAudioClient3 get a fresh client at the default device period.
fn open(device: &IMMDevice) -> Result<(IAudioClient, u32)> {
    unsafe {
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let mix = client.GetMixFormat()?;
        let rate = (*mix).nSamplesPerSec;
        let stereo_float = (*mix).nChannels == 2
            && (*mix).wBitsPerSample == 32
            && ((*mix).wFormatTag == 3
                || ((*mix).wFormatTag == 0xfffe
                    && (*mix).cbSize >= 22
                    && (*mix.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat.data1 == 3));
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_NOPERSIST;
        let mut ready = false;
        if stereo_float && let Ok(modern) = client.cast::<IAudioClient3>() {
            let (mut default, mut unit, mut min, mut max) = (0, 0, 0, 0);
            if modern
                .GetSharedModeEnginePeriod(mix, &mut default, &mut unit, &mut min, &mut max)
                .is_ok()
                && unit > 0
                && min <= max
            {
                let period = ((rate / 200).div_ceil(unit) * unit).clamp(min, max);
                ready = modern
                    .InitializeSharedAudioStream(flags, period, mix, None)
                    .is_ok();
            }
        }
        CoTaskMemFree(Some(mix.cast()));
        if ready {
            return Ok((client, rate));
        }
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: rate,
            nAvgBytesPerSec: rate * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            0,
            0,
            &format,
            None,
        )?;
        Ok((client, rate))
    }
}

fn stream(c: &Controls, mut cfg: Config, player: &mut Option<Player>) -> Result<()> {
    // WASAPI supplies an interleaved float stereo buffer for the format above.
    // A slice exists only from GetBuffer to its matching ReleaseBuffer.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let event = Event(CreateEventW(None, false, false, None)?);
        let (client, rate) = open(&device)?;
        client.SetEventHandle(event.0)?;
        let writer: IAudioRenderClient = client.GetService()?;
        let size = client.GetBufferSize()?;
        if let Some(p) = player
            && p.rate != rate
        {
            cfg.seed = p.engine.seed();
            *player = None;
        }
        let p = player.get_or_insert_with(|| Player::new(rate, cfg));
        c.frames.store(size, Relaxed);
        c.rate.store(rate, Relaxed);
        let mut index = 0;
        let _priority = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut index)
            .ok()
            .map(Priority);
        writer.GetBuffer(size)?;
        writer.ReleaseBuffer(size, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
        client.Start()?;

        while !c.stop.load(Relaxed) || !p.stopped() {
            if WaitForSingleObject(event.0, 650) != WAIT_OBJECT_0 {
                break;
            }
            let frames = size.saturating_sub(client.GetCurrentPadding()?);
            if frames == 0 {
                continue;
            }
            let data = writer.GetBuffer(frames)?;
            let output = std::slice::from_raw_parts_mut(data.cast::<[f32; 2]>(), frames as usize);
            p.fill(c, output);
            writer.ReleaseBuffer(frames, 0)?;
        }
        client.Stop()?;
        Ok(())
    }
}

#[test]
#[ignore = "opens the default audio endpoint silently"]
fn wasapi_smoke() {
    let conf = Config {
        seed: crate::random::Seed(1),
        seconds: 60,
        low: 64.,
        high: 118.,
        volume: 0,
        follow: true,
    };
    let c = Controls::new(conf);
    let h = launch(c.clone(), conf);
    for _ in 0..60 {
        thread::sleep(Duration::from_millis(50));
        if c.online.load(Relaxed) {
            break;
        }
    }
    let online = c.online.load(Relaxed);
    for i in 1..=12 {
        c.tap.store(i * 100_000, Relaxed);
        thread::sleep(Duration::from_millis(100));
    }
    let fast = c.bpm.load(Relaxed);
    thread::sleep(Duration::from_millis(3200));
    let slow = c.bpm.load(Relaxed);
    c.stop.store(true, Relaxed);
    h.join().unwrap();
    println!(
        "{} Hz, {} frames, fast {} then slow {} BPM",
        c.rate.load(Relaxed),
        c.frames.load(Relaxed),
        fast as f32 / 10.,
        slow as f32 / 10.
    );
    assert!(online && (700..860).contains(&fast) && slow < 680);
}
