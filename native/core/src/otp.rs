//! One-time codes in text messages ("123456 is your verification code"), so the phone can
//! copy them as private text that disappears after a few minutes.

/// How long a copied one-time code stays, in seconds.
pub const KEEP_SECONDS: i64 = 10 * 60;

/// Words that show a message carries a code (English, Portuguese, Spanish). A word counts
/// only as a whole word ("pin", not "shipping"), or, for stems, at the start of a word.
const KEYWORDS: &[&str] = &[
    "code", "codes", "otp", "pin", "token", "2fa", "mfa", "passcode", "password", "login",
    "código", "codigo", "senha", "acesso", "clave", "contraseña",
];
const KEYWORD_STEMS: &[&str] = &["verif", "authenticat", "autentica", "security", "seguran"];
const KEYWORD_PHRASES: &[&str] = &["one-time", "one time", "log in", "sign in", "sign-in"];

/// "promo code", "zip code" and the like are not one-time codes.
const NOT_CODE_BEFORE_KEYWORD: &[&str] = &[
    "promo", "promotional", "coupon", "discount", "voucher", "gift", "referral", "invite",
    "reward", "zip", "postal", "area", "country", "tracking", "bar", "qr", "dress", "source",
    "cupom", "desconto", "promocional", "rastreio", "cep",
];

/// A number right after one of these is a reference, not a code ("order 123456",
/// "card ending in 4821").
const NOT_CODE_AFTER: &[&str] = &[
    "order", "ref", "reference", "invoice", "ticket", "tracking", "booking", "account", "acct",
    "card", "ending", "conta", "cartão", "cartao", "final", "pedido", "protocolo", "fatura",
    "customer", "id", "phone", "tel", "call", "ligue", "llame", "usd", "brl", "eur", "gbp",
    "inr", "rs", "r", "us",
];

const CURRENCY: &[char] = &['$', '€', '£', '¥', '₹', '₩', '₽', '₺', '₱'];

/// The one-time code in a text message, if it has one: 4 to 8 digits ("482913",
/// "482-913", "482 913", "G-482913"), or 4 to 8 letters and digits mixed ("A7K2Q9").
///
/// A message often holds other numbers too: the sender's short code at the start of a
/// notification, an amount, a date, a phone number, a card ending, an order number. Those
/// are skipped by their shape and the words around them, and when several candidates are
/// left, the one closest to a word like "code" wins. A web-OTP line ("@example.com
/// #123456") is trusted first.
pub fn one_time_code(message: &str) -> Option<String> {
    if let Some(code) = web_otp(message) {
        return Some(code);
    }
    let words = split_words(message);
    let keywords = keyword_positions(message, &words);
    if keywords.is_empty() {
        return None;
    }
    let digits = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_digit());
    let numeric = |index: usize| words.get(index).is_some_and(|w| digits(w.text) && w.text.len() <= 4);
    // (word index, code, penalty)
    let mut candidates: Vec<(usize, String, usize)> = Vec::new();
    let mut mixed: Vec<(usize, String)> = Vec::new();
    let mut index = 0;
    while index < words.len() {
        let word = &words[index];
        if !looks_like_code_position(message, &words, index) {
            index += 1;
            continue;
        }
        // "G-482913": the part after a one-letter prefix.
        let text = match word.text.split_once('-') {
            Some((prefix, rest)) if prefix.len() == 1 && prefix.chars().all(|c| c.is_ascii_alphabetic()) => rest,
            _ => word.text,
        };
        let phone_run = |at: usize| index.checked_sub(1).is_some_and(numeric) || numeric(at + 1);
        // "482-913" / "4829-1234": two equal halves, not a phone number ("555-1234").
        if let Some((first, second)) = text.split_once('-') {
            if digits(first) && digits(second) && first.len() == second.len() && (3..=4).contains(&first.len()) && !phone_run(index) {
                candidates.push((index, format!("{first}{second}"), 0));
            }
            index += 1;
            continue;
        }
        if digits(text) {
            // "482 913": exactly two groups of three, nothing numeric around them.
            if text.len() == 3 {
                if let Some(next) = words.get(index + 1)
                    && digits(next.text)
                    && next.text.len() == 3
                    && !index.checked_sub(1).is_some_and(numeric)
                    && !numeric(index + 2)
                    && looks_like_code_position(message, &words, index + 1)
                {
                    candidates.push((index, format!("{}{}", text, next.text), 0));
                    index += 2;
                    continue;
                }
            } else if (4..=8).contains(&text.len()) && !phone_run(index) {
                // Years are codes only when nothing else fits.
                let year = text.len() == 4 && (text.starts_with("19") || text.starts_with("20"));
                candidates.push((index, text.to_owned(), if year { 1000 } else { 0 }));
            }
            index += 1;
            continue;
        }
        let letters_and_digits = text.chars().all(|c| c.is_ascii_alphanumeric())
            && text.chars().any(|c| c.is_ascii_digit())
            && text.chars().any(|c| c.is_ascii_uppercase())
            && !text.chars().any(|c| c.is_ascii_lowercase());
        if letters_and_digits && (4..=8).contains(&text.len()) {
            mixed.push((index, text.to_owned()));
        }
        index += 1;
    }
    let distance = |at: usize| keywords.iter().map(|k| k.abs_diff(at)).min().unwrap_or(usize::MAX);
    if let Some(best) = candidates.iter().min_by_key(|(at, _, penalty)| (penalty + distance(*at), *at)) {
        return Some(best.1.clone());
    }
    mixed.into_iter().min_by_key(|(at, _)| (distance(*at), *at)).map(|(_, code)| code)
}

struct Word<'a> {
    text: &'a str,
    start: usize,
    end: usize,
}

/// Words split at spaces and punctuation, keeping '-' inside a word ("G-482913").
fn split_words(message: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut start = None;
    for (at, c) in message.char_indices().chain(std::iter::once((message.len(), ' '))) {
        let separator = c.is_whitespace() || (c.is_ascii_punctuation() && c != '-') || CURRENCY.contains(&c);
        match (separator, start) {
            (true, Some(from)) => {
                let raw = &message[from..at];
                let trimmed = raw.trim_matches('-');
                if !trimmed.is_empty() {
                    let offset = raw.find(trimmed).unwrap_or(0);
                    words.push(Word { text: trimmed, start: from + offset, end: from + offset + trimmed.len() });
                }
                start = None;
            }
            (false, None) => start = Some(at),
            _ => {}
        }
    }
    words
}

/// Indexes of the words that make the message about a code.
fn keyword_positions(message: &str, words: &[Word<'_>]) -> Vec<usize> {
    let mut positions = Vec::new();
    for (index, word) in words.iter().enumerate() {
        let lower = word.text.to_lowercase();
        let keyword = KEYWORDS.contains(&lower.as_str()) || KEYWORD_STEMS.iter().any(|stem| lower.starts_with(stem));
        if !keyword {
            continue;
        }
        let code_word = matches!(lower.as_str(), "code" | "codes" | "código" | "codigo");
        let before = index.checked_sub(1).map(|i| words[i].text.to_lowercase());
        if code_word && before.as_deref().is_some_and(|b| NOT_CODE_BEFORE_KEYWORD.contains(&b)) {
            continue;
        }
        positions.push(index);
    }
    // ASCII lowercase keeps every byte offset, so positions match the words' (the phrases
    // are ASCII; full lowercase can change lengths, e.g. "İ").
    let lower = message.to_ascii_lowercase();
    for phrase in KEYWORD_PHRASES {
        for (at, _) in lower.match_indices(phrase) {
            let boundary = lower[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
            if boundary && let Some(index) = words.iter().position(|w| w.end > at) {
                positions.push(index);
            }
        }
    }
    positions
}

/// False when the word's surroundings show it is an amount, a date, a time, a phone number,
/// a masked card number or a reference number.
fn looks_like_code_position(message: &str, words: &[Word<'_>], index: usize) -> bool {
    let Some(word) = words.get(index) else { return false };
    let before = message[..word.start].chars().next_back();
    let before_two = message[..word.start].chars().rev().nth(1);
    let after = message[word.end..].chars().next();
    let after_two = message[word.end..].chars().nth(1);
    let before_solid = message[..word.start].trim_end().chars().next_back();
    let joiner = |c: Option<char>| matches!(c, Some('/' | '.' | ',' | ':'));
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    // 12/03/2026, 10:30, 1.250, 3,500
    if (joiner(before) && digit(before_two)) || (joiner(after) && digit(after_two)) {
        return false;
    }
    // $1250, R$ 1250, 15%, +1 555..., ****4821, x4821
    if before_solid.is_some_and(|c| CURRENCY.contains(&c)) || after == Some('%') || before == Some('+') || before == Some('*') {
        return false;
    }
    // -1234: a negative number (a "G-" prefix has a letter before the dash).
    if before == Some('-') && !before_two.is_some_and(char::is_alphanumeric) {
        return false;
    }
    if let Some(previous) = index.checked_sub(1).map(|i| words[i].text.to_lowercase()) {
        if NOT_CODE_AFTER.contains(&previous.as_str()) {
            return false;
        }
        // "ending in 4821", "final 4821"
        if previous == "in" && index >= 2 && words[index - 2].text.eq_ignore_ascii_case("ending") {
            return false;
        }
    }
    // "1250 USD"
    if let Some(next) = words.get(index + 1)
        && matches!(next.text.to_lowercase().as_str(), "usd" | "brl" | "eur" | "gbp" | "inr" | "reais" | "dollars" | "dólares")
    {
        return false;
    }
    true
}

/// The code on a web-OTP last line: "@example.com #123456", optionally followed by
/// " @embedding-site.com" (WebOTP format: a host, a space, '#', the code).
fn web_otp(message: &str) -> Option<String> {
    let host = |value: &str| {
        let labels: Vec<&str> = value.split('.').collect();
        labels.len() >= 2
            && labels.iter().all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !label.starts_with('-')
                    && !label.ends_with('-')
            })
    };
    let last = message.trim_end().lines().next_back()?.trim();
    let mut parts = last.split(' ');
    let domain = parts.next()?.strip_prefix('@')?;
    let code = parts.next()?.strip_prefix('#')?;
    if !host(domain) || parts.clone().count() > 1 || !parts.all(|part| part.strip_prefix('@').is_some_and(host)) {
        return None;
    }
    let ok = (4..=10).contains(&code.len())
        && code.chars().all(|c| c.is_ascii_alphanumeric())
        && code.chars().any(|c| c.is_ascii_digit());
    ok.then(|| code.to_owned())
}

#[cfg(test)]
mod tests {
    use super::one_time_code;

    #[test]
    fn finds_codes_in_common_messages() {
        let cases = [
            ("482913 is your verification code.", Some("482913")),
            ("Your Google verification code is G-482913", Some("482913")),
            ("Use 4829 to sign in. Don't share it.", Some("4829")),
            ("Seu código de acesso é 482-913", Some("482913")),
            ("Your code: 482 913. Valid for 10 minutes", Some("482913")),
            ("Su clave es A7K2Q9", Some("A7K2Q9")),
            ("[Bank] OTP 77120345 for your payment", Some("77120345")),
            ("See you at 7pm, bring 3 chairs", None),
            ("Your parcel 123456 is on its way", None),
            ("Your login code is ready in the app", None),
            // A notification: the sender's short code comes before the message.
            ("735190 284613 is your Acme verification code", Some("284613")),
            ("735190: 284613 is your Acme verification code", Some("284613")),
            ("Your code is 4829. Questions? Call 18005551234", Some("4829")),
            ("Pay $1250 with code 77120345", Some("77120345")),
            // Other numbers in the message: amounts, dates, times, phone numbers, references.
            ("Your verification code for 2025 is 829103. Call 555-0199 for help.", Some("829103")),
            ("Your OTP for the payment of R$ 1500 is 3921", Some("3921")),
            ("Your OTP for INR 5000 at Store is 6612", Some("6612")),
            ("Code 7731 for your 1250 USD transfer", Some("7731")),
            ("Your security code is 4410 for card ending in 1234", Some("4410")),
            ("Your security code for card ending in 1234 is 4410", Some("4410")),
            ("Order 482913: your verification code is 7720", Some("7720")),
            ("On 12/03/2026 at 10:30 your login code is 552190", Some("552190")),
            ("Your code is 1234. Call +1 800 555 1234 with questions", Some("1234")),
            ("Need help? Call (800) 555-1234. Your code: 918273", Some("918273")),
            ("Verification code: 482913. Ref 99812233", Some("482913")),
            ("Your account 55443322 login code is 7788", Some("7788")),
            ("Seu código é 4821. Pedido 99887766", Some("4821")),
            ("Your code is 2026", Some("2026")),
            // Words that look like keywords but aren't.
            ("Your shipping update: order 123456 ships today", None),
            ("Use promo code SAVE20 for 20% off", None),
            ("Your zip code 94107 is not in our delivery area", None),
            ("Follow us on Pinterest, ref 123456", None),
            // Web OTP format (Chrome, Safari).
            ("Your OTP is: 123456.\n\n@www.example.com #123456", Some("123456")),
            ("Use 4410 to sign in.\n\n@example.com #A7K2Q9", Some("A7K2Q9")),
            ("Your code is 5521\n\n@login.example.com #5521 @shop.example.org", Some("5521")),
            // Not WebOTP lines: no host, or other text in between.
            ("@bob #2026", None),
            ("@user check #pr1234", None),
            ("Your balance is -1234 after the payment code fee", None),
            ("İstanbul: your sign in code 4417", Some("4417")),
        ];
        for (message, expected) in cases {
            assert_eq!(one_time_code(message).as_deref(), expected, "{message}");
        }
    }
}
