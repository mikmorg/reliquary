//! What a file's name gives away. Never more than a hint.

const PERSONAL: &[&str] = &[
    "tax", "bank", "payslip", "passport", "medical", "insurance", "password", "salary", "pension", "mortgage", "divorce", "diary",
    "statement", "loan", "invoice", "social security", "ssn", "will and testament", "test results", "prescription",
];

/// What its owner most likely wants nobody to see, the organiser included.
const PRIVATE: &[&str] = &["private", "privat", "password", "passwort", "confidential", "diary", "nude", "naked", "intimate", "sexy", "xxx"];

/// A name that suggests something personal. Used to point, and to ask before
/// the whole family gets it.
pub fn personal(rel: &str) -> bool {
    has_word(rel, PERSONAL) || private(rel)
}
/// A name that suggests something for nobody else at all.
pub fn private(rel: &str) -> bool {
    has_word(rel, PRIVATE)
}
fn has_word(rel: &str, words: &[&str]) -> bool {
    let l = rel.to_lowercase();
    words.iter().any(|w| {
        l.match_indices(w).any(|(i, _)| {
            let letter = |c: Option<char>| c.is_some_and(char::is_alphabetic);
            let after = &l[i + w.len()..];
            let end = after.strip_prefix("es").or_else(|| after.strip_prefix('s')).unwrap_or(after);
            // "tax" but not "syntax" or "taxi"; "banks" and "taxes" do count
            !letter(l[..i].chars().next_back()) && (!letter(after.chars().next()) || !letter(end.chars().next()))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn personal_words() {
        for y in ["Tax return 2019.pdf", "bank/statement.pdf", "taxes.xlsx", "my_passport.jpg", "Passwords.docx"] {
            assert!(personal(y), "{y}");
        }
        for n in ["Taxi ride.jpg", "syntax.txt", "Beach.jpg", "embankment.jpg", "bankside.jpg"] {
            assert!(!personal(n), "{n}");
        }
        assert!(private("Private/DSC_1.jpg") && private("My passwords.txt") && personal("Private/DSC_1.jpg"));
        assert!(!private("Bank/January.pdf") && !private("Privateer.jpg"));
    }
}
