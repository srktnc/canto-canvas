use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;
/// Run rules in order, returning the first failing diagnostic. Empty optional
/// fields bypass constraints unless Required is present.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    Required,
    Length { min: usize, max: usize },
    Range { min: f64, max: f64 },
    Email,
}
pub fn validate(value: &str, rules: &[Rule]) -> Result<(), String> {
    let s = value.trim();
    if s.is_empty() {
        return if rules.contains(&Rule::Required) {
            Err("Enter a value.".into())
        } else {
            Ok(())
        };
    }
    for rule in rules {
        match *rule {
            Rule::Required => (),
            Rule::Length { min, max } => {
                if !(min..=max).contains(&s.graphemes(true).count()) {
                    return Err(format!("Use {min} to {max} characters."));
                }
            }
            Rule::Range { min, max } => {
                if !s
                    .parse::<f64>()
                    .is_ok_and(|n| n.is_finite() && (min..=max).contains(&n))
                {
                    return Err(format!("Enter a number from {min} to {max}."));
                }
            }
            Rule::Email => {
                let valid = s.split_once('@').is_some_and(|(user, domain)| {
                    !user.is_empty()
                        && !domain.contains('@')
                        && domain.contains('.')
                        && domain.split('.').all(|p| !p.is_empty())
                });
                if !valid || s.chars().any(char::is_whitespace) {
                    return Err("Enter an email address.".into());
                }
            }
        }
    }
    Ok(())
}

/// Return every invalid field, keyed by its control ID.
pub fn validate_form<'a>(
    fields: impl IntoIterator<Item = (&'a str, &'a str, &'a [Rule])>,
) -> BTreeMap<&'a str, String> {
    fields
        .into_iter()
        .filter_map(|(id, value, rules)| validate(value, rules).err().map(|error| (id, error)))
        .collect()
}
#[test]
fn lengths_use_graphemes() {
    assert!(validate("e\u{301}", &[Rule::Length { min: 1, max: 1 }]).is_ok());
}
