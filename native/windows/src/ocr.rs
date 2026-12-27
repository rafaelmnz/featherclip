//! OCR with Windows' built-in engine (`Windows.Media.Ocr`): offline, no downloads. A language
//! is available when its Windows language pack includes optical character recognition
//! (Settings › Time & language › Language & region).
use featherclip_core::history;
use featherclip_desktop::OcrLanguage;
use windows::{
    Globalization::Language,
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
};

/// The Windows language tag prefix of a FeatherClip OCR language (Tesseract codes in the
/// shared list).
fn tag(language: &OcrLanguage) -> Option<&'static str> {
    Some(match language.code {
        "eng" => "en",
        "por" => "pt",
        "spa" => "es",
        "fra" => "fr",
        "rus" => "ru",
        "chi_sim" => "zh-Hans",
        _ => return None,
    })
}

/// The installed recognizer language for `language`, if any.
fn installed(language: &OcrLanguage) -> Option<Language> {
    let prefix = tag(language)?.to_ascii_lowercase();
    let languages = OcrEngine::AvailableRecognizerLanguages().ok()?;
    languages.into_iter().find(|candidate| {
        candidate.LanguageTag().is_ok_and(|name| {
            let name = name.to_string_lossy().to_ascii_lowercase();
            name == prefix || name.starts_with(&format!("{prefix}-"))
        })
    })
}

pub fn available(language: &OcrLanguage) -> bool {
    installed(language).is_some()
}

pub fn recognize(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
    read(png, languages, false)
}

/// For "Copy text" when the first pass found nothing: small images are enlarged.
pub fn recognize_thorough(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
    read(png, languages, true)
}

fn read(png: &[u8], languages: &[&OcrLanguage], thorough: bool) -> history::Result<String> {
    // Runs on a worker thread: Windows Runtime calls need COM there.
    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
    let mut image = featherclip_desktop::images::decode_image(png)?;
    let longest = image.width().max(image.height());
    let limit = OcrEngine::MaxImageDimension().unwrap_or(10_000);
    if thorough && longest < 2000 && longest * 2 <= limit {
        image = image::imageops::resize(&image, image.width() * 2, image.height() * 2, image::imageops::FilterType::CatmullRom);
    } else if longest > limit {
        let scale = f64::from(limit) / f64::from(longest);
        let (width, height) = ((f64::from(image.width()) * scale) as u32, (f64::from(image.height()) * scale) as u32);
        image = image::imageops::resize(&image, width.max(1), height.max(1), image::imageops::FilterType::Triangle);
    }
    let engine = languages
        .iter()
        .find_map(|language| installed(language))
        .and_then(|language| OcrEngine::TryCreateFromLanguage(&language).ok())
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
        .ok_or("No OCR language is installed in Windows")?;
    let (width, height) = (image.width(), image.height());
    let mut bgra = image.into_raw();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let buffer = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, width as i32, height as i32)?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut lines = Vec::new();
    for line in result.Lines()? {
        lines.push(line.Text()?.to_string_lossy());
    }
    Ok(lines.join("\n"))
}

/// Windows installs OCR languages with its language packs: open that settings page.
pub fn download(language: &OcrLanguage) -> history::Result<()> {
    let _ = crate::files::open_url("ms-settings:regionlanguage");
    Err(format!(
        "Add {} in Windows Settings › Time & language › Language & region, then come back",
        language.name
    )
    .into())
}
