use image::{ImageFormat, ImageReader, RgbaImage};
use scraper::{Html, Selector};
use std::{collections::HashMap, io::Cursor, sync::LazyLock, time::Duration};
use url::Url;

const MAX_PAGE: usize = 2 * 1024 * 1024;
const MAX_IMAGE: usize = 5 * 1024 * 1024;
const PAGE_TIME: Duration = Duration::from_secs(4);

fn allowed(url: &Url) -> bool {
    !is_sensitive(url)
}

pub struct Preview {
    pub title: String,
    pub description: String,
    pub image: Option<RgbaImage>,
}

pub fn fetch(link: &str) -> Option<Preview> {
    let link = Url::parse(link.trim()).ok()?;
    let (url, page) = crate::http::get(link, MAX_PAGE, PAGE_TIME, &allowed)?;
    if let Some(image) = thumbnail(&page) {
        return Some(Preview {
            title: String::new(),
            description: String::new(),
            image: Some(image),
        });
    }
    let (title, description, image) = page_metadata(&String::from_utf8_lossy(&page));
    let image = image
        .and_then(|src| url.join(&src).ok())
        .and_then(|url| crate::http::get(url, MAX_IMAGE, PAGE_TIME, &allowed))
        .and_then(|(_, bytes)| thumbnail(&bytes));
    (!title.is_empty() || !description.is_empty() || image.is_some()).then_some(Preview {
        title,
        description,
        image,
    })
}

/// Links that carry credentials or trigger an action when they are opened.
fn is_sensitive(url: &Url) -> bool {
    const PARAMETERS: &[&str] = &[
        "token",
        "code",
        "key",
        "secret",
        "password",
        "passwd",
        "pwd",
        "auth",
        "session",
        "sid",
        "sig",
        "signature",
        "otp",
        "nonce",
        "ticket",
        "magic",
        "jwt",
        "credential",
        "state",
        "hash",
        "verify",
        "confirm",
        "invite",
        "reset",
    ];
    const PATHS: &[&str] = &[
        "reset",
        "verify",
        "confirm",
        "activate",
        "unsub",
        "logout",
        "signout",
        "sign-out",
        "revoke",
        "approve",
        "decline",
        "delete",
        "magic",
        "invite",
        "login",
        "signin",
        "sign-in",
        "oauth",
        "callback",
        "auth",
        "token",
        "password",
    ];
    let lower = |value: &str| value.to_ascii_lowercase();
    let parameter_is_secret = |name: &str| PARAMETERS.iter().any(|word| lower(name).contains(word));
    // Long opaque values are usually embedded tokens (JWTs have dots; some are
    // percent-encoded).
    let opaque = |value: &str| {
        value.len() >= 32
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'%' | b'~' | b'='))
    };
    if url
        .query_pairs()
        .any(|(name, value)| parameter_is_secret(&name) || opaque(&value))
    {
        return true;
    }
    if url.fragment().is_some_and(|fragment| {
        fragment
            .split('&')
            .filter_map(|pair| pair.split('=').next())
            .any(parameter_is_secret)
            && fragment.contains('=')
    }) {
        return true;
    }
    url.path_segments().is_some_and(|mut segments| {
        segments.any(|segment| {
            let segment = lower(segment);
            PATHS.iter().any(|word| segment.contains(word))
                // Long opaque segments are usually embedded tokens.
                || opaque(&segment)
        })
    })
}

static META_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("meta[content]").expect("valid static selector"));
static TITLE_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("title").expect("valid static selector"));
static H1_SELECTOR: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("h1").expect("valid static selector"));
static LINK_ICON_SELECTOR: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("link[rel=image_src], link[rel=apple-touch-icon]")
        .expect("valid static selector")
});

fn page_metadata(page: &str) -> (String, String, Option<String>) {
    // Titles, descriptions and images live in <head>: parse only that when the page has
    // one with a title (pages can be 2 MiB; their head is a few KiB).
    if let Some(end) = head_end(page) {
        let head = page_metadata_of(&page[..end]);
        if !head.0.is_empty() {
            return head;
        }
    }
    page_metadata_of(page)
}

/// Where `</head>` ends, if it does.
fn head_end(page: &str) -> Option<usize> {
    let bytes = &page.as_bytes()[..page.len().min(512 * 1024)];
    bytes
        .windows(7)
        .position(|window| window.eq_ignore_ascii_case(b"</head>"))
        .map(|index| index + 7)
}

fn page_metadata_of(page: &str) -> (String, String, Option<String>) {
    let document = Html::parse_document(page);
    let mut meta = HashMap::new();
    for entry in document.select(&META_SELECTOR) {
        let element = entry.value();
        let key = element
            .attr("property")
            .or_else(|| element.attr("name"))
            .or_else(|| element.attr("itemprop"));
        if let Some(key) = key
            && let Some(content) = element
                .attr("content")
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            meta.entry(key.to_ascii_lowercase()).or_insert(content);
        }
    }
    let first = |keys: &[&str]| keys.iter().find_map(|key| meta.get(*key).copied());
    let element_text = |selector: &Selector| {
        document
            .select(selector)
            .next()
            .map(|el| el.text().collect::<String>())
    };
    let title = first(&["og:title", "twitter:title"])
        .map(str::to_owned)
        .or_else(|| element_text(&TITLE_SELECTOR))
        .or_else(|| element_text(&H1_SELECTOR))
        .unwrap_or_default();
    let description =
        first(&["og:description", "twitter:description", "description"]).unwrap_or_default();
    let image = first(&[
        "og:image",
        "og:image:url",
        "og:image:secure_url",
        "twitter:image",
        "twitter:image:src",
        "thumbnailurl",
        "image",
    ])
    .or_else(|| {
        document
            .select(&LINK_ICON_SELECTOR)
            .find_map(|el| el.value().attr("href"))
    })
    .map(str::to_owned);
    (compact(&title, 160), compact(description, 320), image)
}

fn compact(value: &str, limit: usize) -> String {
    let mut out = String::new();
    let mut count = 0;
    for word in value.split_whitespace() {
        if count > 0 {
            if count >= limit {
                break;
            }
            out.push(' ');
            count += 1;
        }
        for character in word.chars() {
            if count >= limit {
                return out;
            }
            out.push(character);
            count += 1;
        }
    }
    out
}

fn thumbnail(bytes: &[u8]) -> Option<RgbaImage> {
    let format = image::guess_format(bytes).ok()?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP
    ) {
        return None;
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(24 * 1024 * 1024);
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    reader.limits(limits);
    Some(reader.decode().ok()?.thumbnail(540, 310).into_rgba8())
}

#[cfg(test)]
mod tests {
    use crate::http::public_ip;
    use super::*;

    #[test]
    fn prefers_social_metadata_and_decodes_html_entities() {
        let page = r#"<title>Fallback &amp; more</title>
            <meta property='og:title' content='Test &amp; Page'>
            <meta name='description' content='Description'>
            <meta name='twitter:image' content='/cover.webp'>"#;
        assert_eq!(
            page_metadata(page),
            (
                "Test & Page".into(),
                "Description".into(),
                Some("/cover.webp".into())
            )
        );
        assert_eq!(
            page_metadata("<title>Fallback &amp; more</title>").0,
            "Fallback & more"
        );
    }

    #[test]
    fn reads_the_head_and_falls_back_to_the_body() {
        let body = "<p>filler</p>".repeat(10_000);
        let page = format!("<html><HEAD><title>From head</title></HEAD><body><h1>Body</h1>{body}</body></html>");
        assert_eq!(page_metadata(&page).0, "From head");
        let page = format!("<html><head><meta charset=utf-8></head><body><h1>Body title</h1>{body}</body></html>");
        assert_eq!(page_metadata(&page).0, "Body title");
        assert_eq!(compact("  a  b\n c ", 3), "a b");
        assert_eq!(compact("ab cd", 3), "ab ");
        assert_eq!(compact("héllo wörld", 20), "héllo wörld");
    }

    #[test]
    fn skips_links_that_carry_secrets_or_actions() {
        for link in [
            "https://example.com/reset?token=abc",
            "https://example.com/auth/callback?code=1&state=2",
            "https://example.com/account/password-reset/xyz",
            "https://example.com/u/unsubscribe",
            "https://example.com/#access_token=abc",
            "https://example.com/d/0123456789abcdef0123456789abcdef01",
            "https://example.com/account/logout",
            "https://example.com/sessions/42/revoke",
            "https://example.com/l?t=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.c2lnbmF0dXJl",
            "https://example.com/e/eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.c2lnbmF0dXJl",
        ] {
            assert!(is_sensitive(&Url::parse(link).unwrap()), "{link}");
        }
        for link in [
            "https://example.com/articles/rust-2024",
            "https://example.com/search?q=clipboard",
            "https://example.com/watch?v=dQw4w9WgXcQ&t=42",
            "https://example.com/page#section-2",
        ] {
            assert!(!is_sensitive(&Url::parse(link).unwrap()), "{link}");
        }
    }

    #[test]
    fn excludes_private_destinations_for_previews() {
        for address in [
            "0.0.0.0",
            "127.0.0.1",
            "192.168.1.1",
            "100.64.0.1",
            "169.254.169.254",
            "224.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "fe80::1",
            "fc00::1",
        ] {
            assert!(!public_ip(address.parse().unwrap()), "{address}");
        }
        assert!(public_ip("93.184.215.14".parse().unwrap()));
    }
}
