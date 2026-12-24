//! Whether a mod says it runs on a Minecraft version. A mod that says nothing,
//! or says it in a way we can't read, is never called wrong.

use std::cmp::Ordering;

/// `1.21.11` or `1.21-pre2`: the numbers, then what follows the first `-`.
/// `None` for snapshots such as `25w14a`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    numbers: Vec<u32>,
    pre: Option<String>,
}

fn parse(text: &str) -> Option<Version> {
    let text = text.split('+').next()?.trim();
    let (main, pre) = match text.split_once('-') {
        Some((main, pre)) => (main, Some(pre.to_string())),
        None => (text, None),
    };
    let numbers = main
        .split('.')
        .map(|n| n.parse().ok())
        .collect::<Option<Vec<u32>>>()?;
    Some(Version { numbers, pre })
}

fn compare(a: &Version, b: &Version) -> Ordering {
    let len = a.numbers.len().max(b.numbers.len());
    let at = |v: &Version, i: usize| v.numbers.get(i).copied().unwrap_or(0);
    (0..len)
        .map(|i| at(a, i).cmp(&at(b, i)))
        .find(|o| o.is_ne())
        .unwrap_or_else(|| match (&a.pre, &b.pre) {
            (None, None) => Ordering::Equal,
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some(a), Some(b)) => a.cmp(b),
        })
}

/// One Fabric or Quilt term such as `>=1.21`, `~1.20.1`, `1.20.x` or `*`.
fn term_accepts(term: &str, game: &Version) -> Option<bool> {
    if term == "*" {
        return Some(true);
    }
    let split = term
        .find(|c: char| !matches!(c, '<' | '>' | '=' | '~' | '^'))
        .unwrap_or(term.len());
    let (op, rest) = term.split_at(split);
    if let Some(prefix) = rest
        .strip_suffix(".x")
        .or_else(|| rest.strip_suffix(".X"))
        .or_else(|| rest.strip_suffix(".*"))
    {
        let want = parse(prefix)?;
        let same = want
            .numbers
            .iter()
            .enumerate()
            .all(|(i, n)| game.numbers.get(i).copied().unwrap_or(0) == *n);
        return matches!(op, "" | "=" | "~").then_some(same);
    }
    let want = parse(rest)?;
    let order = compare(game, &want);
    let part = |v: &Version, i: usize| v.numbers.get(i).copied().unwrap_or(0);
    Some(match op {
        "" | "=" => order.is_eq(),
        ">=" => order.is_ge(),
        ">" => order.is_gt(),
        "<=" => order.is_le(),
        "<" => order.is_lt(),
        "~" => order.is_ge() && part(game, 0) == part(&want, 0) && part(game, 1) == part(&want, 1),
        "^" => order.is_ge() && part(game, 0) == part(&want, 0),
        _ => return None,
    })
}

/// A Forge range such as `[1.20.1,1.21)`. A bare version is only a
/// recommendation there, so it says nothing.
fn ranges_accept(text: &str, game: &Version) -> Option<bool> {
    let mut rest = text.trim();
    let mut read_any = false;
    while !rest.is_empty() {
        let open = rest.chars().next().filter(|c| matches!(c, '[' | '('))?;
        let end = rest.find([']', ')'])?;
        let close = rest[end..].chars().next()?;
        let inner = &rest[1..end];
        let inside = match inner.split_once(',') {
            None => compare(game, &parse(inner)?).is_eq(),
            Some((low, high)) => {
                let low_ok = match low.trim() {
                    "" => true,
                    low => match compare(game, &parse(low)?) {
                        Ordering::Greater => true,
                        Ordering::Equal => open == '[',
                        Ordering::Less => false,
                    },
                };
                let high_ok = match high.trim() {
                    "" => true,
                    high => match compare(game, &parse(high)?) {
                        Ordering::Less => true,
                        Ordering::Equal => close == ']',
                        Ordering::Greater => false,
                    },
                };
                low_ok && high_ok
            }
        };
        if inside {
            return Some(true);
        }
        read_any = true;
        rest = rest[end + 1..].trim_start_matches([',', ' ']);
    }
    read_any.then_some(false)
}

/// `wanted` holds alternatives; one that matches is enough. `None` when the
/// mod doesn't say, or when any part can't be read.
pub fn fits(wanted: &[String], game: &str) -> Option<bool> {
    let game = parse(game)?;
    if wanted.is_empty() {
        return None;
    }
    let mut unsure = false;
    for option in wanted {
        let option = option.trim();
        let answer = if option.starts_with(['[', '(']) {
            ranges_accept(option, &game)
        } else {
            option
                .split_whitespace()
                .map(|term| term_accepts(term, &game))
                .try_fold(true, |all, one| one.map(|one| all && one))
                .filter(|_| !option.is_empty())
        };
        match answer {
            Some(true) => return Some(true),
            Some(false) => {}
            None => unsure = true,
        }
    }
    (!unsure).then_some(false)
}

/// The wanted versions in words: `>=1.21 <1.21.2` becomes "1.21 to before 1.21.2".
pub fn describe(wanted: &[String]) -> String {
    let one = |text: &str| -> String {
        let text = text.trim();
        if let Some(inner) = text.strip_prefix(['[', '(']) {
            let closed = inner.ends_with(']');
            let inner = inner.trim_end_matches([']', ')']);
            return match inner.split_once(',').map(|(a, b)| (a.trim(), b.trim())) {
                None => inner.to_string(),
                Some((a, "")) => format!("{a} or newer"),
                Some((a, b)) if closed => format!("{a} to {b}"),
                Some((a, b)) => format!("{a} to before {b}"),
            };
        }
        let clean = |v: &str| v.trim_end_matches('-').to_string();
        let words: Vec<String> = text
            .split_whitespace()
            .map(|term| {
                for (op, before, after) in [
                    (">=", "", " or newer"),
                    ("<=", "up to ", ""),
                    (">", "after ", ""),
                    ("<", "before ", ""),
                    ("~", "", ""),
                    ("^", "", " or newer"),
                    ("=", "", ""),
                ] {
                    if let Some(v) = term.strip_prefix(op) {
                        return format!("{before}{}{after}", clean(v));
                    }
                }
                clean(term)
            })
            .collect();
        words.join(", ")
    };
    wanted
        .iter()
        .map(|w| one(w))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" or ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(wanted: &str, game: &str) -> Option<bool> {
        fits(&[wanted.to_string()], game)
    }

    #[test]
    fn fabric_terms() {
        for (wanted, game, answer) in [
            ("26.4", "1.21.11", Some(false)),
            (">=1.21 <1.21.2", "1.21.1", Some(true)),
            (">=1.21 <1.21.2", "1.21.11", Some(false)),
            ("~1.20.1", "1.20.6", Some(true)),
            ("~1.20.1", "1.21", Some(false)),
            ("~1.20", "1.19.4", Some(false)),
            ("^1.19", "1.21.11", Some(true)),
            ("1.20.x", "1.20.4", Some(true)),
            ("1.20.x", "1.21", Some(false)),
            ("*", "1.8.9", Some(true)),
            ("1.21", "1.21.0", Some(true)),
            (">=1.21-", "1.21", Some(true)),
            (">=1.21-alpha.24.14.a", "1.20.6", Some(false)),
            // Nothing we can judge.
            (">=1.21", "25w14a", None),
            ("${minecraft_version}", "1.21", None),
            ("", "1.21", None),
        ] {
            assert_eq!(check(wanted, game), answer, "{wanted} on {game}");
        }
    }

    #[test]
    fn forge_ranges() {
        for (wanted, game, answer) in [
            ("[1.20.1,1.21)", "1.20.4", Some(true)),
            ("[1.20.1,1.21)", "1.21", Some(false)),
            ("[1.20.1]", "1.20.1", Some(true)),
            ("[1.20.1]", "1.20.2", Some(false)),
            ("[1.20,)", "1.21.11", Some(true)),
            ("[1.18,1.19),[1.20,1.21)", "1.20.1", Some(true)),
            ("(,1.16.5]", "1.20.1", Some(false)),
        ] {
            assert_eq!(check(wanted, game), answer, "{wanted} on {game}");
        }
    }

    #[test]
    fn one_matching_alternative_is_enough_and_an_unreadable_one_is_never_a_no() {
        let two = |a: &str, b: &str| fits(&[a.into(), b.into()], "1.21");
        assert_eq!(two("1.20.1", "1.21"), Some(true));
        assert_eq!(two("1.20.1", "1.19"), Some(false));
        assert_eq!(two("1.20.1", "24w33a"), None);
        assert_eq!(fits(&[], "1.21"), None);
    }

    #[test]
    fn wanted_versions_read_like_words() {
        let say = |w: &str| describe(&[w.to_string()]);
        assert_eq!(say("26.4"), "26.4");
        assert_eq!(say(">=1.21 <1.21.2"), "1.21 or newer, before 1.21.2");
        assert_eq!(say("[1.20.1,1.21)"), "1.20.1 to before 1.21");
        assert_eq!(say("[1.20,)"), "1.20 or newer");
    }
}
