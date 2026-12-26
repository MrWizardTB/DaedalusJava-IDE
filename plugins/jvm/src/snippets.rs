//! Live templates for Java, Kotlin, Scala and Groovy: short words that Tab makes
//! into code (Settings › Editor › Live Templates), with the abbreviations Java
//! developers know: `psvm`, `sout`, `fori`, `iter`. `$NAME$` is a place to fill in,
//! `$NAME:text$` one that shows `text`, `$END$` where the caret goes last. A `$`
//! of the language itself is written `${` (Kotlin's and Scala's `${x}`), which the
//! templates leave as it is.

use daedalus_ui::platform::ext::LiveTemplate;

type Group = (
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str, &'static str)],
);

const JAVA: &[(&str, &str, &str)] = &[
    (
        "psvm",
        "main() method",
        "public static void main(String[] args) {\n\t$END$\n}",
    ),
    (
        "main",
        "main() method",
        "public static void main(String[] args) {\n\t$END$\n}",
    ),
    ("sout", "Prints a line", "System.out.println($END$);"),
    (
        "soutv",
        "Prints a value with its name",
        "System.out.println(\"$EXPR:value$ = \" + $EXPR$);$END$",
    ),
    ("souf", "Prints formatted", "System.out.printf(\"$FORMAT$%n\"$END$);"),
    ("serr", "Prints a line to System.err", "System.err.println($END$);"),
    (
        "fori",
        "for with an index",
        "for (int $I:i$ = 0; $I$ < $LIMIT:n$; $I$++) {\n\t$END$\n}",
    ),
    (
        "iter",
        "for each item",
        "for (var $ITEM:item$ : $LIST:items$) {\n\t$END$\n}",
    ),
    ("ifn", "if null", "if ($VAR:value$ == null) {\n\t$END$\n}"),
    ("inn", "if not null", "if ($VAR:value$ != null) {\n\t$END$\n}"),
    ("thr", "throw new", "throw new $END$"),
    (
        "tryc",
        "try … catch",
        "try {\n\t$END$\n} catch ($EXCEPTION:Exception$ e) {\n\tthrow new RuntimeException(e);\n}",
    ),
    ("psf", "public static final", "public static final $END$"),
    ("psfs", "public static final String", "public static final String $END$"),
    ("psfi", "public static final int", "public static final int $END$"),
    ("prsf", "private static final", "private static final $END$"),
    ("rec", "record", "public record $NAME:Name$($FIELDS$) {\n\t$END$\n}"),
    (
        "sw",
        "switch with arrows",
        "switch ($VALUE:value$) {\n\tcase $CASE$ -> $END$;\n\tdefault -> {\n\t}\n}",
    ),
    ("test", "JUnit test", "@Test\nvoid $NAME:works$() {\n\t$END$\n}"),
];

const KOTLIN: &[(&str, &str, &str)] = &[
    ("main", "main() function", "fun main() {\n\t$END$\n}"),
    (
        "maina",
        "main() function with arguments",
        "fun main(args: Array<String>) {\n\t$END$\n}",
    ),
    ("sout", "Prints a line", "println($END$)"),
    (
        "soutv",
        "Prints a value with its name",
        "println(\"$EXPR:value$ = ${$EXPR$}\")$END$",
    ),
    ("serr", "Prints a line to System.err", "System.err.println($END$)"),
    ("fun", "function", "fun $NAME$($PARAMETERS$) {\n\t$END$\n}"),
    (
        "fori",
        "for with an index",
        "for ($I:i$ in 0 until $LIMIT:n$) {\n\t$END$\n}",
    ),
    (
        "iter",
        "for each item",
        "for ($ITEM:item$ in $LIST:items$) {\n\t$END$\n}",
    ),
    ("ifn", "if null", "if ($VAR:value$ == null) {\n\t$END$\n}"),
    ("inn", "if not null", "if ($VAR:value$ != null) {\n\t$END$\n}"),
    (
        "whe",
        "when",
        "when ($VALUE:value$) {\n\t$CASE$ -> $END$\n\telse -> {}\n}",
    ),
    ("data", "data class", "data class $NAME:Name$($FIELDS$)$END$"),
    ("test", "Test", "@Test\nfun $NAME:works$() {\n\t$END$\n}"),
];

const SCALA: &[(&str, &str, &str)] = &[
    ("main", "@main method", "@main def $NAME:run$(): Unit =\n\t$END$"),
    ("sout", "Prints a line", "println($END$)"),
    (
        "soutv",
        "Prints a value with its name",
        "println(s\"$EXPR:value$ = ${$EXPR$}\")$END$",
    ),
    ("def", "method", "def $NAME$($PARAMETERS$): $TYPE:Unit$ =\n\t$END$"),
    ("iter", "for each item", "for $ITEM:item$ <- $LIST:items$ do\n\t$END$"),
    (
        "match",
        "match, after the value",
        "match\n\tcase $CASE$ => $END$\n\tcase _ =>",
    ),
    ("cc", "case class", "case class $NAME:Name$($FIELDS$)$END$"),
    ("test", "JUnit test", "@Test def $NAME:works$(): Unit =\n\t$END$"),
];

const GROOVY: &[(&str, &str, &str)] = &[
    ("psvm", "main() method", "static void main(String[] args) {\n\t$END$\n}"),
    ("sout", "Prints a line", "println $END$"),
    (
        "iter",
        "for each item",
        "for ($ITEM:item$ in $LIST:items$) {\n\t$END$\n}",
    ),
];

const GROUPS: &[Group] = &[
    ("Java", &["java"], JAVA),
    ("Kotlin", &["kotlin"], KOTLIN),
    ("Scala", &["scala"], SCALA),
    ("Groovy", &["groovy"], GROOVY),
];

pub fn templates() -> Vec<LiveTemplate> {
    GROUPS
        .iter()
        .flat_map(|(group, languages, all)| {
            all.iter().map(move |(abbr, description, text)| LiveTemplate {
                group: (*group).into(),
                abbr: (*abbr).into(),
                description: (*description).into(),
                text: (*text).into(),
                languages: languages.iter().map(|l| (*l).into()).collect(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_expands_and_each_word_is_one_template_a_language() {
        let mut seen = std::collections::BTreeSet::new();
        for t in templates() {
            assert!(seen.insert((t.languages.clone(), t.abbr.clone())), "twice: {}", t.key());
            let (text, places, _) = t.expand();
            // No place left half made: every `$` is a language's own `${`.
            for (i, _) in text.match_indices('$') {
                assert!(text[i..].starts_with("${"), "{}: {text}", t.key());
            }
            for p in &places {
                assert!(!p.is_empty());
            }
        }
    }

    #[test]
    fn a_name_filled_in_shows_everywhere() {
        let t = templates()
            .into_iter()
            .find(|t| t.group == "Kotlin" && t.abbr == "soutv")
            .unwrap();
        let (text, places, end) = t.expand();
        assert_eq!(text, "println(\"value = ${value}\")");
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].len(), 2);
        assert_eq!(end, Some(text.chars().count()));
        let java = templates().into_iter().find(|t| t.abbr == "fori").unwrap();
        assert_eq!(java.expand().0, "for (int i = 0; i < n; i++) {\n\t\n}");
    }
}
