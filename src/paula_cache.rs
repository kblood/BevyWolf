//! PCM derived on the PC from the player's own AUDIOT archives.
use std::path::{Path, PathBuf};
use wolf_core::data::WolfData;

pub const RATE: u32 = 11_025;

pub fn folder(assets: &Path, data: &WolfData) -> PathBuf {
    assets.join("PAULA").join(format!("v2-{}", data.audio_id))
}

pub fn file(folder: &Path, kind: &str, name: &str) -> Option<PathBuf> {
    (!name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')).then(|| folder.join(format!("{kind}-{name}.pcm")))
}

#[cfg(feature = "pc")]
pub fn prepare(assets: &Path, data: &WolfData) -> std::io::Result<()> {
    use std::{fs, io, time::Instant};

    if data.audio.songs.is_empty() {
        return Err(io::Error::other("No music was found in the selected AUDIOHED/AUDIOT data."));
    }
    let start = Instant::now();
    let folder = folder(assets, data);
    fs::create_dir_all(&folder)?;
    let mut tracks = 0;
    let mut effects = 0;
    let mut bytes = 0;
    let mut save = |kind, name, samples: &[f32]| -> io::Result<bool> {
        let Some(path) = file(&folder, kind, name) else { return Ok(false) };
        let mut pcm = Vec::with_capacity(samples.len().div_ceil(2).next_multiple_of(2));
        for pair in samples.chunks(2) {
            let average = pair.iter().sum::<f32>() / pair.len() as f32;
            pcm.push((average.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8);
        }
        // Paula takes whole words. Keep the final partial word silent.
        pcm.resize(pcm.len().next_multiple_of(2), 0);
        if pcm.is_empty() {
            return Ok(false);
        }
        fs::write(path, &pcm)?;
        bytes += pcm.len();
        Ok(true)
    };
    for (name, commands) in &data.audio.songs {
        tracks += usize::from(save("music", name, &wolf_core::audio::render_song(commands))?);
    }
    for (name, effect) in &data.audio.effects {
        if crate::sound::digitized(data, name).is_none() {
            effects += usize::from(save("effect", name, &effect.render())?);
        }
    }
    println!(
        "{tracks} songs and {effects} AdLib effects at {RATE} Hz, {bytes} bytes in {:.2}s\n{}",
        start.elapsed().as_secs_f64(),
        folder.display()
    );
    Ok(())
}
