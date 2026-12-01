//! OCR language packs (tesseract tessdata_fast), shared by every platform.
use crate::history::{self, Result};
use crate::private_fs::DirBuilderExt;
use sha2::{Digest, Sha256};
use std::{
    fmt::Write as _,
    fs,
    io::Write,
    
    path::{Path, PathBuf},
};

const MODELS_URL: &str = "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/65727574dfcd264acbb0c3e07860e4e9e9b22185";
const MAX_MODEL_BYTES: u64 = 16 * 1024 * 1024;

pub struct Language {
    pub name: &'static str,
    pub code: &'static str,
    pub sha256: &'static str,
}

pub const ENGLISH: Language = Language {
    name: "English",
    code: "eng",
    sha256: "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
};

pub const LANGUAGES: [Language; 6] = [
    Language {
        name: "Chinese (Simplified)",
        code: "chi_sim",
        sha256: "a5fcb6f0db1e1d6d8522f39db4e848f05984669172e584e8d76b6b3141e1f730",
    },
    Language {
        name: "Portuguese",
        code: "por",
        sha256: "c4932b937207a9514b7514d518b931a99938c02a28a5a5a553f8599ed58b7deb",
    },
    Language {
        name: "Spanish",
        code: "spa",
        sha256: "6f2e04d02774a18f01bed44b1111f2cd7f3ba7ac9dc4373cd3f898a40ea6b464",
    },
    ENGLISH,
    Language {
        name: "Russian",
        code: "rus",
        sha256: "e16e5e036cce1d9ec2b00063cf8b54472625b9e14d893a169e2b0dedeb4df225",
    },
    Language {
        name: "French",
        code: "fra",
        sha256: "ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca",
    },
];

pub fn language(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| language.code == code)
}

pub fn parse_order(value: &str) -> Option<Vec<&'static Language>> {
    let mut ordered = Vec::<&Language>::new();
    for code in value.split('+') {
        let model = language(code)?;
        if ordered.iter().any(|current| current.code == code) {
            return None;
        }
        ordered.push(model);
    }
    Some(ordered)
}

pub fn configured_languages(store: &history::Store) -> Vec<&'static Language> {
    store
        .value("ocr-languages")
        .as_deref()
        .and_then(parse_order)
        .or_else(|| {
            store
                .value("ocr-language")
                .as_deref()
                .and_then(language)
                .map(|model| vec![model])
        })
        .unwrap_or_else(|| vec![&ENGLISH])
}

pub fn language_codes(languages: &[&Language]) -> String {
    languages
        .iter()
        .map(|language| language.code)
        .collect::<Vec<_>>()
        .join("+")
}

impl Language {
    pub fn is_downloaded(&self) -> bool {
        model_directory().is_ok_and(|directory| self.model_file(&directory).is_file())
    }

    pub fn is_available(&self) -> bool {
        // The Debian package also installs the system English model.
        self.is_downloaded() || (cfg!(not(target_os = "android")) && self.code == "eng")
    }

    pub fn model_file(&self, directory: &Path) -> PathBuf {
        directory.join(format!("{}.traineddata", self.code))
    }
}

pub fn model_directory() -> Result<PathBuf> {
    history::explicit_data_directory()
        .or_else(history::default_data_directory)
        // Tesseract on Android expects models in a folder named tessdata.
        .map(|path| path.join(if cfg!(target_os = "android") { "tessdata" } else { "ocr-models" }))
        .ok_or_else(|| "Could not locate the OCR models directory".into())
}

pub fn download(language: &Language) -> Result<()> {
    let directory = model_directory()?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)?;
    let url = url::Url::parse(&format!("{MODELS_URL}/{}.traineddata", language.code))?;
    let Some((_, body)) = crate::http::get(
        url,
        MAX_MODEL_BYTES as usize,
        std::time::Duration::from_secs(60),
        &|url| url.scheme() == "https",
    ) else {
        return Err(format!(
            "Could not download the {} language pack. Try again.",
            language.name
        )
        .into());
    };
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(&body) {
        write!(&mut digest, "{byte:02x}")?;
    }
    if digest != language.sha256 {
        return Err(format!("The {} language pack failed verification.", language.name).into());
    }
    let mut download = tempfile::NamedTempFile::new_in(&directory)?;
    download.write_all(&body)?;
    download.as_file_mut().sync_all()?;
    download.persist(language.model_file(&directory))?;
    Ok(())
}

