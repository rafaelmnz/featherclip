pub use featherclip_core::ocr_languages::*;
use crate::history::{self, Result};
use std::{
    io::{Cursor, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

fn system_english_model() -> Result<PathBuf> {
    let output = Command::new("timeout")
        .args(["5s", "tesseract", "--list-langs"])
        .env("LC_ALL", "C")
        .output()?;
    if output.status.success()
        && let Some(directory) = String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .and_then(|header| header.split('"').nth(1))
    {
        let model = ENGLISH.model_file(Path::new(directory));
        if model.is_file() {
            return Ok(model.canonicalize()?);
        }
    }
    Err("Could not find the system English language pack. Download it in OCR.".into())
}

// Tesseract accepts a single model directory. When the order uses both the
// system English model and downloaded packs, expose them together for this run.
struct ActiveModels<'a> {
    languages: Vec<&'a Language>,
    directory: Option<PathBuf>,
    _staged: Option<tempfile::TempDir>,
}

fn active_models<'a>(languages: &[&'a Language]) -> Result<ActiveModels<'a>> {
    let directory = model_directory()?;
    let mut active: Vec<_> = languages
        .iter()
        .copied()
        .filter(|language| {
            language.code == ENGLISH.code || language.model_file(&directory).is_file()
        })
        .collect();
    if active.is_empty() {
        active.push(&ENGLISH);
    }
    let system_english = active.iter().any(|language| language.code == ENGLISH.code)
        && !ENGLISH.model_file(&directory).is_file();
    if !system_english {
        return Ok(ActiveModels {
            languages: active,
            directory: Some(directory),
            _staged: None,
        });
    }
    if active.len() == 1 {
        return Ok(ActiveModels {
            languages: active,
            directory: None,
            _staged: None,
        });
    }
    let system = system_english_model()?;
    let staged = tempfile::tempdir()?;
    for language in &active {
        let model = if language.code == ENGLISH.code {
            system.clone()
        } else {
            language.model_file(&directory).canonicalize()?
        };
        std::os::unix::fs::symlink(model, language.model_file(staged.path()))?;
    }
    Ok(ActiveModels {
        languages: active,
        directory: Some(staged.path().to_path_buf()),
        _staged: Some(staged),
    })
}

pub fn recognize(png: &[u8], languages: &[&Language]) -> Result<String> {
    read(png, languages, false)
}

/// For "Copy text" when the first pass found nothing: small images are enlarged and
/// Tesseract looks for sparse text anywhere in the image (page segmentation mode 11).
pub fn recognize_thorough(png: &[u8], languages: &[&Language]) -> Result<String> {
    let enlarged = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .ok()
        .filter(|image| image.width().max(image.height()) < 2000)
        .and_then(|image| {
            let larger = image.resize(image.width() * 2, image.height() * 2, image::imageops::FilterType::CatmullRom);
            let mut bytes = Vec::new();
            larger.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).ok()?;
            Some(bytes)
        });
    read(enlarged.as_deref().unwrap_or(png), languages, true)
}

fn read(png: &[u8], languages: &[&Language], thorough: bool) -> Result<String> {
    let (width, height) =
        image::ImageReader::with_format(Cursor::new(png), image::ImageFormat::Png)
            .into_dimensions()
            .map_err(|_| "The clipboard image is not a valid PNG.")?;
    if u64::from(width) * u64::from(height) > history::MAX_IMAGE_BYTES as u64 / 4 {
        return Err("The clipboard image is too large for text recognition.".into());
    }
    let tessdata = active_models(languages)?;
    let mut command = Command::new("timeout");
    command.args([
        "--kill-after=2s",
        "25s",
        "tesseract",
        "stdin",
        "stdout",
        "-l",
    ]);
    command.arg(language_codes(&tessdata.languages));
    if thorough {
        command.args(["--psm", "11"]);
    }
    if let Some(directory) = &tessdata.directory {
        command.arg("--tessdata-dir").arg(directory);
    }
    let mut child = command
        .env("OMP_THREAD_LIMIT", "2")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start Tesseract OCR: {error}"))?;
    let mut stdin = child.stdin.take().ok_or("Missing OCR input stream")?;
    let (output, input) = thread::scope(|scope| {
        let input = scope.spawn(move || stdin.write_all(png));
        (child.wait_with_output(), input.join())
    });
    let output = output?;
    if !output.status.success() {
        if matches!(output.status.code(), Some(124 | 137)) {
            return Err("Text recognition timed out.".into());
        }
        let error = String::from_utf8_lossy(&output.stderr);
        let reason = error.lines().last().unwrap_or("Unknown error");
        return Err(format!("Text recognition failed: {reason}").into());
    }
    input.map_err(|_| "OCR input worker stopped")??;
    if output.stdout.len() > history::MAX_TEXT_BYTES {
        return Err("Recognized text exceeds the clipboard text limit.".into());
    }
    let mut text = String::from_utf8(output.stdout)?;
    text.retain(|character| !character.is_control() || matches!(character, '\n' | '\t'));
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocr_language_order_preserves_priority_and_legacy_selections() -> Result<()> {
        let temporary = tempfile::tempdir()?;
        let store = history::Store::open(&temporary.path().join("history.sqlite3"))?;
        assert_eq!(language_codes(&configured_languages(&store)), "eng");
        store.set_value("ocr-language", "por")?;
        assert_eq!(language_codes(&configured_languages(&store)), "por");
        store.set_value("ocr-languages", "eng+por")?;
        assert_eq!(language_codes(&configured_languages(&store)), "eng+por");
        store.set_value("ocr-languages", "por+eng")?;
        assert_eq!(language_codes(&configured_languages(&store)), "por+eng");
        assert!(parse_order("eng+eng").is_none());
        assert!(parse_order("eng+").is_none());
        Ok(())
    }
}
