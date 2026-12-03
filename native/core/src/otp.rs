//! One-time codes in text messages ("123456 is your verification code"), so the phone can
//! copy them as private text that disappears after a few minutes.

/// How long a copied one-time code stays, in seconds.
pub const KEEP_SECONDS: i64 = 10 * 60;

/// Words that show a message carries a code (English, Portuguese, Spanish).
const KEYWORDS: &[&str] = &[
    "code", "otp", "verif", "passcode", "password", "pin", "token", "2fa", "one-time", "one time",
    "login", "log in", "sign in", "sign-in", "authenticat", "security", "código", "codigo",
    "senha", "verificação", "verificacao", "acesso", "clave", "contraseña",
];

/// The one-time code in a text message, if it has one: 4 to 8 digits ("482913",
/// "482-913", "482 913", "G-482913"), or 4 to 8 letters and digits mixed ("A7K2Q9").
/// When the message holds several numbers (a notification's sender short code before the
/// text, an amount, a phone number), the one closest to a word like "code" wins.
pub fn one_time_code(message: &str) -> Option<String> {
    let lower = message.to_lowercase();
    if !KEYWORDS.iter().any(|keyword| lower.contains(keyword)) {
        return None;
    }
    let words: Vec<&str> = message
        .split(|c: char| c.is_whitespace() || (c.is_ascii_punctuation() && c != '-'))
        .map(|word| word.trim_matches('-'))
        .filter(|word| !word.is_empty())
        .collect();
    let digits = |word: &str| !word.is_empty() && word.chars().all(|c| c.is_ascii_digit());
    let mut candidates: Vec<(usize, String)> = Vec::new();
    let mut mixed = None;
    for (index, word) in words.iter().enumerate() {
        // "G-482913": the part after a one-letter prefix.
        let word = match word.split_once('-') {
            Some((prefix, rest)) if prefix.len() == 1 && prefix.chars().all(|c| c.is_ascii_alphabetic()) => rest,
            _ => word,
        };
        // "482-913"
        if let Some((first, second)) = word.split_once('-')
            && digits(first)
            && digits(second)
            && (6..=8).contains(&(first.len() + second.len()))
        {
            candidates.push((index, format!("{first}{second}")));
            continue;
        }
        if digits(word) && (4..=8).contains(&word.len()) {
            candidates.push((index, word.to_owned()));
            continue;
        }
        // "482 913"
        if digits(word)
            && word.len() == 3
            && let Some(next) = words.get(index + 1)
            && digits(next)
            && next.len() == 3
        {
            candidates.push((index, format!("{word}{next}")));
            continue;
        }
        let letters_and_digits = word.chars().all(|c| c.is_ascii_alphanumeric())
            && word.chars().any(|c| c.is_ascii_digit())
            && word.chars().any(|c| c.is_ascii_uppercase())
            && !word.chars().any(|c| c.is_ascii_lowercase());
        if mixed.is_none() && letters_and_digits && (4..=8).contains(&word.len()) {
            mixed = Some(word.to_owned());
        }
    }
    if candidates.len() <= 1 {
        return candidates.pop().map(|(_, code)| code).or(mixed);
    }
    // Several numbers: the one nearest a keyword word; the first one on a tie.
    let keyword_at: Vec<usize> = words
        .iter()
        .enumerate()
        .filter(|(_, word)| {
            let word = word.to_lowercase();
            KEYWORDS.iter().any(|keyword| !keyword.contains(' ') && word.contains(keyword))
        })
        .map(|(index, _)| index)
        .collect();
    if keyword_at.is_empty() {
        return candidates.into_iter().next().map(|(_, code)| code);
    }
    candidates
        .into_iter()
        .min_by_key(|(index, _)| keyword_at.iter().map(|at| at.abs_diff(*index)).min().unwrap_or(usize::MAX))
        .map(|(_, code)| code)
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
            ("743632 279524 is your QGenda verification code", Some("279524")),
            ("743632: 279524 is your QGenda verification code", Some("279524")),
            ("Your code is 4829. Questions? Call 18005551234", Some("4829")),
            ("Pay $1250 with code 77120345", Some("77120345")),
        ];
        for (message, expected) in cases {
            assert_eq!(one_time_code(message).as_deref(), expected, "{message}");
        }
    }
}
