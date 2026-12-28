//! The languages of the window. Each is a file in `lang/`, in the format of Project Fluent. English is the one the others
//! follow: what a file leaves out, or has wrong, is shown in English.
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};

pub struct Language {
    pub code: &'static str,
    /// As its own people write it.
    pub name: &'static str,
    source: &'static str,
}

pub const ALL: &[Language] =
    &[Language { code: "en", name: "English", source: include_str!("../lang/en.ftl") }];

struct Loaded {
    bundle: FluentBundle<FluentResource>,
    /// Texts without anything to fill in, by the name they have in `words`.
    plain: HashMap<String, &'static str>,
}

/// The place of the language in `ALL`.
static CHOSEN: AtomicUsize = AtomicUsize::new(0);

fn load(language: &Language) -> Loaded {
    // A line with a mistake is left out, and the rest is used.
    let resource = FluentResource::try_new(language.source.into()).unwrap_or_else(|(good, _)| good);
    let ids: Vec<String> = resource
        .entries()
        .filter_map(|e| match e {
            fluent_syntax::ast::Entry::Message(m) => Some(m.id.name.to_string()),
            _ => None,
        })
        .collect();
    let mut bundle = FluentBundle::new_concurrent(vec![language.code.parse().unwrap_or_default()]);
    // Marks that keep a name from turning the sentence around are only needed from right to left.
    bundle.set_use_isolating(is_rtl(language.code));
    let _ = bundle.add_resource(resource);
    let mut plain = HashMap::new();
    for id in ids {
        let Some(pattern) = bundle.get_message(&id).and_then(|m| m.value()) else { continue };
        let mut wrong = Vec::new();
        let text = bundle.format_pattern(pattern, None, &mut wrong);
        if wrong.is_empty() {
            // Kept for as long as ZDM runs, once for each language that was chosen.
            plain
                .insert(id.to_uppercase().replace('-', "_"), &*Box::leak(text.into_owned().into_boxed_str()));
        }
    }
    Loaded { bundle, plain }
}

fn loaded(n: usize) -> &'static Loaded {
    static LOADED: [OnceLock<Loaded>; ALL.len()] = [const { OnceLock::new() }; ALL.len()];
    LOADED[n].get_or_init(|| load(&ALL[n]))
}

/// The place in `ALL` of what the computer wants most: `de` also serves somebody who asked for `de-AT`.
fn fits(wanted: impl IntoIterator<Item = String>) -> usize {
    let same = |wanted: &str| ALL.iter().position(|l| l.code.eq_ignore_ascii_case(wanted));
    let base = |wanted: &str| {
        let first = |code: &str| code.split(['-', '_']).next().unwrap_or_default().to_ascii_lowercase();
        ALL.iter().position(|l| first(l.code) == first(wanted))
    };
    wanted.into_iter().find_map(|w| same(&w).or_else(|| base(&w))).unwrap_or(0)
}

/// By its code. Without one, or with one ZDM doesn't have, that of the computer.
pub fn choose(code: Option<&str>) {
    let place = code.and_then(|code| ALL.iter().position(|l| l.code == code));
    CHOSEN.store(place.unwrap_or_else(|| fits(sys_locale::get_locales())), Ordering::Relaxed);
}

fn is_rtl(code: &str) -> bool {
    matches!(code.split('-').next(), Some("ar" | "fa" | "he" | "ur"))
}

/// A text without anything to fill in, by its name in `words`.
pub fn text(name: &'static str) -> &'static str {
    let from = |n| loaded(n).plain.get(name).copied();
    from(CHOSEN.load(Ordering::Relaxed)).or_else(|| from(0)).unwrap_or(name)
}

/// A text with something to fill in, by its name in the file.
pub fn filled(id: &str, args: &FluentArgs<'_>) -> String {
    let from = |n: usize| {
        let bundle = &loaded(n).bundle;
        let mut wrong = Vec::new();
        let text = bundle.format_pattern(bundle.get_message(id)?.value()?, Some(args), &mut wrong);
        wrong.is_empty().then(|| text.into_owned())
    };
    from(CHOSEN.load(Ordering::Relaxed)).or_else(|| from(0)).unwrap_or_else(|| id.into())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};

    use super::*;

    /// What a text has to fill in, wherever it stands in it.
    fn fills(pattern: &Pattern<&str>, into: &mut BTreeSet<String>) {
        for element in &pattern.elements {
            let PatternElement::Placeable { expression } = element else { continue };
            let name = |e: &InlineExpression<&str>, into: &mut BTreeSet<String>| {
                if let InlineExpression::VariableReference { id } = e {
                    into.insert(id.name.to_string());
                }
            };
            match expression {
                Expression::Inline(e) => name(e, into),
                Expression::Select { selector, variants } => {
                    name(selector, into);
                    variants.iter().for_each(|v| fills(&v.value, into));
                }
            }
        }
    }

    /// Every text of a file with what it has to fill in. A mistake in the file, or a text that is there twice, ends the test.
    fn texts(language: &Language) -> BTreeMap<String, BTreeSet<String>> {
        let file = fluent_syntax::parser::parse(language.source);
        let file = file.unwrap_or_else(|(_, wrong)| panic!("{}: {wrong:?}", language.code));
        let mut all = BTreeMap::new();
        for entry in &file.body {
            let Entry::Message(m) = entry else { continue };
            let mut into = BTreeSet::new();
            fills(m.value.as_ref().expect("a text"), &mut into);
            assert!(
                all.insert(m.id.name.to_string(), into).is_none(),
                "{} has {} twice",
                language.code,
                m.id.name
            );
        }
        all
    }

    /// Between quotes behind `say!(`, or in a list of `words!`.
    fn used() -> BTreeSet<String> {
        let source = include_str!("words.rs");
        let (mut used, mut inside) = (BTreeSet::new(), false);
        for line in source.lines().map(str::trim) {
            inside = (inside || line == "words! {") && line != "}";
            if let Some(name) = line.strip_suffix(',').filter(|n| inside && !n.contains(' ')) {
                used.insert(name.to_lowercase().replace('_', "-"));
            }
        }
        // Some are chosen first and said afterwards.
        used.extend(source.split('"').skip(1).step_by(2).map(String::from));
        used.extend((1..=12).map(|n| format!("month-{n}")).chain((1..=7).map(|n| format!("weekday-{n}"))));
        used
    }

    #[test]
    fn z51_every_text_is_there_and_none_is_left_over() {
        let (english, used) = (texts(&ALL[0]), used());
        let missing =
            |id: &&String| !english.contains_key(*id) && !id.contains([' ', '{', '/']) && id.contains('-');
        assert_eq!(used.iter().filter(missing).collect::<Vec<_>>(), Vec::<&String>::new(), "missing");
        let left: Vec<_> = english.keys().filter(|id| !used.contains(*id)).collect();
        assert!(left.is_empty(), "nobody says {left:?}");
    }

    #[test]
    fn z51_the_language_of_the_computer() {
        let fits = |wanted: &[&str]| ALL[fits(wanted.iter().map(|w| w.to_string()))].code;
        assert_eq!(fits(&["en-GB"]), "en");
        assert_eq!(fits(&["tlh", "en_US"]), "en");
        assert_eq!(fits(&["tlh"]), "en", "nothing fits");
        assert_eq!(fits(&[]), "en");
    }

    #[test]
    fn z51_other_languages_fill_in_the_same() {
        let english = texts(&ALL[0]);
        for language in &ALL[1..] {
            for (id, fills) in texts(language) {
                let same =
                    english.get(&id).unwrap_or_else(|| panic!("{} has {id}, English hasn't", language.code));
                assert!(fills.is_subset(same), "{} fills {fills:?} into {id}, not {same:?}", language.code);
            }
        }
    }
}
