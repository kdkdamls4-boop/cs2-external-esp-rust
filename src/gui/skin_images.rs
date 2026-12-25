//! Asynchronous loader/cache for CS2 inventory skin images.
//!
//! Images are downloaded from the ByMykel/CSGO-API dataset URLs (Steam CDN),
//! stored on disk next to the executable and decoded into egui textures.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use tracing::debug;

const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

pub struct SkinImageCache {
    textures: HashMap<String, TextureHandle>,
    sizes: HashMap<String, [usize; 2]>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    sender: Sender<(String, Result<Vec<u8>, String>)>,
    receiver: Receiver<(String, Result<Vec<u8>, String>)>,
    cache_dir: PathBuf,
}

impl Default for SkinImageCache {
    fn default() -> Self {
        let (sender, receiver) = channel();
        let cache_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("skin_cache")))
            .unwrap_or_else(|| std::env::temp_dir().join("cs2-external-esp-skin-cache"));
        let _ = fs::create_dir_all(&cache_dir);
        Self {
            textures: HashMap::new(),
            sizes: HashMap::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            sender,
            receiver,
            cache_dir,
        }
    }
}

impl SkinImageCache {
    /// Starts loading `url` in the background if it is not already cached.
    pub fn request(&mut self, url: &str) {
        if url.is_empty()
            || self.textures.contains_key(url)
            || self.pending.contains(url)
            || self.failed.contains(url)
        {
            return;
        }
        self.pending.insert(url.to_string());
        let sender = self.sender.clone();
        let url_owned = url.to_string();
        let cache_path = self.cache_dir.join(format!("{}.img", fnv_hex(url)));
        thread::spawn(move || {
            let result = load_image_bytes(&url_owned, &cache_path);
            let _ = sender.send((url_owned, result));
        });
    }

    /// Decodes finished downloads on the UI thread into egui textures.
    pub fn poll(&mut self, ctx: &Context) {
        while let Ok((url, result)) = self.receiver.try_recv() {
            self.pending.remove(&url);
            match result {
                Ok(bytes) => match decode_image(&bytes) {
                    Some((image, size)) => {
                        let texture = ctx.load_texture(
                            format!("skin-image:{url}"),
                            image,
                            TextureOptions::LINEAR,
                        );
                        self.sizes.insert(url.clone(), size);
                        self.textures.insert(url, texture);
                    }
                    None => {
                        debug!("Failed to decode skin image {url}");
                        self.failed.insert(url);
                    }
                },
                Err(error) => {
                    debug!("Failed to download skin image {url}: {error}");
                    self.failed.insert(url);
                }
            }
        }
    }

    pub fn texture(&self, url: &str) -> Option<&TextureHandle> {
        self.textures.get(url)
    }

    pub fn size(&self, url: &str) -> Option<[usize; 2]> {
        self.sizes.get(url).copied()
    }

    pub fn is_failed(&self, url: &str) -> bool {
        self.failed.contains(url)
    }
}

fn load_image_bytes(url: &str, cache_path: &PathBuf) -> Result<Vec<u8>, String> {
    if let Ok(bytes) = fs::read(cache_path) {
        if !bytes.is_empty() {
            return Ok(bytes);
        }
    }

    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(Duration::from_secs(15)))
        .https_only(true)
        .max_redirects(3)
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION")
        ))
        .build();
    let agent = config.new_agent();
    let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_IMAGE_BYTES)
        .read_to_vec()
        .map_err(|error| error.to_string())?;
    if !bytes.is_empty() {
        if let Some(parent) = cache_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(cache_path, &bytes);
    }
    Ok(bytes)
}

fn decode_image(bytes: &[u8]) -> Option<(ColorImage, [usize; 2])> {
    let decoded = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [decoded.width() as usize, decoded.height() as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
    Some((image, size))
}

fn fnv_hex(value: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in value.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::fnv_hex;

    #[test]
    fn fnv_hash_is_stable() {
        assert_eq!(fnv_hex("a"), "af63dc4c8601ec8c");
        assert_ne!(fnv_hex("a"), fnv_hex("b"));
    }
}
