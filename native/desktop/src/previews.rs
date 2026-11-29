use crate::{HistoryRow, HistoryWindow, history, images, link_preview};
use image::RgbaImage;
use slint::{ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer, SharedString};
use std::{
    collections::VecDeque,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

type Batch = Vec<(i32, SharedString)>;

pub struct Previews {
    images: mpsc::Sender<Batch>,
    links: mpsc::Sender<Batch>,
}

impl Previews {
    pub fn new(view: slint::Weak<HistoryWindow>) -> Self {
        let (images, image_requests) = mpsc::channel::<Batch>();
        let (links, link_requests) = mpsc::channel::<Batch>();
        let image_view = view.clone();
        thread::spawn(move || {
            let Ok(store) = preview_store() else { return };
            while let Ok(batch) = image_requests.recv() {
                let batch = image_requests.try_iter().last().unwrap_or(batch);
                for (id, fingerprint) in batch {
                    let Some(preview) = store
                        .preview_png(id, &fingerprint)
                        .ok()
                        .flatten()
                        .and_then(|bytes| images::decode_image(&bytes).ok())
                    else {
                        continue;
                    };
                    let preview = if preview.width() > 540 || preview.height() > 414 {
                        image::DynamicImage::ImageRgba8(preview)
                            .thumbnail(540, 414)
                            .into_rgba8()
                    } else {
                        preview
                    };
                    let pixels = pixel_buffer(preview);
                    update_row(&image_view, id, fingerprint, move |row| {
                        row.preview = Image::from_rgba8(pixels);
                    });
                }
            }
        });
        thread::spawn(move || load_links(view, link_requests));
        Self { images, links }
    }

    pub fn request(&self, ui: &HistoryWindow) {
        let items = ui.get_items();
        let visible = items
            .iter()
            .skip(ui.get_first_visible() as usize)
            .take(ui.get_visible_count() as usize);
        let mut images = Vec::new();
        let mut links = Vec::new();
        for row in visible {
            if row.preview.size().width > 0 {
                continue;
            }
            if row.kind == "image" {
                images.push((row.id, row.fingerprint));
            } else if row.kind == "link"
                && ui.get_link_previews()
                && row.link_title.is_empty()
                && row.link_description.is_empty()
            {
                links.push((row.id, row.fingerprint));
            }
        }
        if !images.is_empty() {
            let _ = self.images.send(images);
        }
        let _ = self.links.send(links);
    }
}

fn preview_store() -> history::Result<history::Store> {
    history::data_path().and_then(|path| history::Store::open_readonly_preview(&path))
}

fn load_links(view: slint::Weak<HistoryWindow>, requests: mpsc::Receiver<Batch>) {
    const CACHE_SIZE: usize = 8;
    const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);
    let Ok(store) = preview_store() else { return };
    let mut cache: VecDeque<(SharedString, Instant, Option<link_preview::Preview>)> =
        VecDeque::new();
    let mut pending = VecDeque::new();
    loop {
        if let Some(batch) = requests.try_iter().last() {
            pending = batch.into();
        }
        let Some((id, fingerprint)) = pending.pop_front() else {
            match requests.recv() {
                Ok(batch) => pending = batch.into(),
                Err(_) => break,
            }
            continue;
        };
        let now = Instant::now();
        cache.retain(|(_, saved, data)| data.is_some() || now.duration_since(*saved) < RETRY_AFTER);
        let item = match cache.iter().position(|(key, _, _)| *key == fingerprint) {
            Some(index) => cache.remove(index).expect("cache position exists"),
            None => {
                let Some(url) = store.preview_url(id, &fingerprint).ok().flatten() else {
                    continue;
                };
                let data = link_preview::fetch(&url);
                (fingerprint.clone(), now, data)
            }
        };
        if let Some(data) = &item.2 {
            let title = SharedString::from(data.title.as_str());
            let description = SharedString::from(data.description.as_str());
            let pixels = data.image.clone().map(pixel_buffer);
            update_row(&view, id, fingerprint, move |row| {
                row.link_title = title;
                row.link_description = description;
                if let Some(pixels) = pixels {
                    row.preview = Image::from_rgba8(pixels);
                }
            });
        }
        cache.push_back(item);
        if cache.len() > CACHE_SIZE {
            cache.pop_front();
        }
    }
}

fn pixel_buffer(image: RgbaImage) -> SharedPixelBuffer<Rgba8Pixel> {
    SharedPixelBuffer::clone_from_slice(image.as_raw(), image.width(), image.height())
}

fn update_row(
    view: &slint::Weak<HistoryWindow>,
    id: i32,
    fingerprint: SharedString,
    apply: impl FnOnce(&mut HistoryRow) + Send + 'static,
) {
    let _ = view.upgrade_in_event_loop(move |ui| {
        if !ui.window().is_visible() {
            return;
        }
        let items = ui.get_items();
        if let Some((index, mut row)) = items
            .iter()
            .enumerate()
            .find(|(_, row)| row.id == id && row.fingerprint == fingerprint)
        {
            apply(&mut row);
            items.set_row_data(index, row);
        }
    });
}
