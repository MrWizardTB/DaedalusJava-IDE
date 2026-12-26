//! The languages of the JVM, the files their builds are written in, and their icons.

use std::sync::Arc;

use daedalus_ui::icons;
use daedalus_ui::platform::ext::{FileIcon, FileType, Language, Registry};

macro_rules! icon {
    ($name:literal) => {
        FileIcon {
            key: $name,
            light: include_bytes!(concat!("../assets/icons/", $name, ".svg")),
            dark: include_bytes!(concat!("../assets/icons/", $name, "_dark.svg")),
        }
    };
}

const BRACES: &[(char, char)] = &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"'), ('\'', '\'')];

const JAVA_OUTLINE: &str = r"
(class_declaration name: (identifier) @name) @class
(record_declaration name: (identifier) @name) @class
(interface_declaration name: (identifier) @name) @interface
(annotation_type_declaration name: (identifier) @name) @interface
(enum_declaration name: (identifier) @name) @enum
(method_declaration name: (identifier) @name) @method
(constructor_declaration name: (identifier) @name) @method
(compact_constructor_declaration name: (identifier) @name) @method
(field_declaration declarator: (variable_declarator name: (identifier) @name)) @field
(enum_constant name: (identifier) @name) @field
";

const JAVA_WORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "finally",
    "float",
    "for",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "new",
    "null",
    "package",
    "permits",
    "private",
    "protected",
    "public",
    "record",
    "return",
    "sealed",
    "short",
    "static",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "true",
    "try",
    "var",
    "void",
    "volatile",
    "while",
    "yield",
];

/// tree-sitter-kotlin-ng brings no query of its own.
const KOTLIN: &str = r#"
[(line_comment) (block_comment) (shebang)] @comment
[(string_literal) (multiline_string_literal)] @string
(character_literal) @character
(escape_sequence) @string.escape
[(number_literal) (float_literal)] @number
((identifier) @boolean (#any-of? @boolean "true" "false"))
((identifier) @constant.builtin (#eq? @constant.builtin "null"))
[(this_expression) (super_expression)] @variable.builtin
(label) @attribute
(annotation) @attribute
(annotation (user_type (identifier) @attribute))
(package_header (qualified_identifier) @namespace)
(import (qualified_identifier) @namespace)
(class_declaration name: (identifier) @type)
(object_declaration name: (identifier) @type)
(companion_object name: (identifier) @type)
(type_alias type: (identifier) @type)
(user_type (identifier) @type)
(enum_entry (identifier) @constant)
(function_declaration name: (identifier) @function)
(call_expression (identifier) @function)
(call_expression (navigation_expression (identifier) @function .))
(parameter (identifier) @variable.parameter)
(class_parameter (identifier) @variable.parameter)
(lambda_parameters (variable_declaration (identifier) @variable.parameter))
(variable_declaration (identifier) @variable)
(navigation_expression (identifier) @property .)
[
  "package" "import" "class" "interface" "object" "fun" "val" "var" "typealias" "constructor" "init"
  "companion" "by" "where" "get" "set" "field" "property" "receiver" "param" "setparam" "delegate" "file"
  "if" "else" "when" "for" "while" "do" "in" "is" "as" "return" "throw" "try" "catch" "finally"
  "enum" "data" "sealed" "annotation" "inner" "value" "abstract" "final" "open" "override" "lateinit"
  "const" "private" "protected" "public" "internal" "suspend" "inline" "noinline" "crossinline"
  "tailrec" "operator" "infix" "external" "vararg" "out" "expect" "actual" "dynamic"
] @keyword
"return@" @keyword
(reification_modifier) @keyword
["?." "?:" "!!" "->" "::" ".." "..<" "=" "==" "!=" "===" "!==" "&&" "||" "+" "-" "*" "/" "%" "<" ">" "<=" ">="] @operator
"#;

const KOTLIN_OUTLINE: &str = r"
(class_declaration name: (identifier) @name) @class
(object_declaration name: (identifier) @name) @class
(companion_object name: (identifier) @name) @class
(type_alias type: (identifier) @name) @type
(function_declaration name: (identifier) @name) @function
(source_file (property_declaration (variable_declaration (identifier) @name)) @variable)
(class_body (property_declaration (variable_declaration (identifier) @name)) @field)
(enum_entry (identifier) @name) @field
";

const KOTLIN_WORDS: &[&str] = &[
    "abstract",
    "annotation",
    "as",
    "break",
    "by",
    "catch",
    "class",
    "companion",
    "const",
    "constructor",
    "continue",
    "data",
    "do",
    "else",
    "enum",
    "false",
    "final",
    "finally",
    "for",
    "fun",
    "if",
    "import",
    "in",
    "init",
    "inline",
    "inner",
    "interface",
    "internal",
    "is",
    "lateinit",
    "null",
    "object",
    "open",
    "operator",
    "override",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "sealed",
    "super",
    "suspend",
    "this",
    "throw",
    "true",
    "try",
    "typealias",
    "val",
    "value",
    "var",
    "when",
    "where",
    "while",
];

const SCALA_OUTLINE: &str = r"
(class_definition name: (identifier) @name) @class
(object_definition name: (identifier) @name) @class
(trait_definition name: (identifier) @name) @interface
(enum_definition name: (identifier) @name) @enum
(function_definition name: (identifier) @name) @function
(function_declaration name: (identifier) @name) @function
(type_definition name: (type_identifier) @name) @type
(compilation_unit (val_definition pattern: (identifier) @name) @variable)
(template_body (val_definition pattern: (identifier) @name) @field)
";

const SCALA_WORDS: &[&str] = &[
    "abstract",
    "case",
    "catch",
    "class",
    "def",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "extension",
    "false",
    "final",
    "finally",
    "for",
    "given",
    "if",
    "implicit",
    "import",
    "lazy",
    "match",
    "new",
    "null",
    "object",
    "override",
    "package",
    "private",
    "protected",
    "return",
    "sealed",
    "super",
    "then",
    "this",
    "throw",
    "trait",
    "true",
    "try",
    "type",
    "using",
    "val",
    "var",
    "while",
    "with",
    "yield",
];

/// Gradle's Groovy files; the grammar brings no query of its own.
const GROOVY: &str = r#"
[(line_comment) (block_comment) (shebang)] @comment
[(string_literal) (character_literal)] @string
(escape_sequence) @string.escape
[(decimal_integer_literal) (hex_integer_literal) (octal_integer_literal) (binary_integer_literal)
 (decimal_floating_point_literal) (hex_floating_point_literal)] @number
[(true) (false)] @boolean
(null_literal) @constant.builtin
[(this) (super)] @variable.builtin
[(annotation) (marker_annotation)] @attribute
(type_identifier) @type
(class_declaration name: (identifier) @type)
(method_declaration name: (identifier) @function)
(function_definition name: (identifier) @function)
(method_invocation name: (identifier) @function)
(juxt_function_call name: (primary_expression (identifier) @function))
(map_item key: (identifier) @property)
(field_access field: (identifier) @property)
[
  "def" "class" "interface" "enum" "extends" "implements" "import" "package" "new" "return" "if" "else" "for"
  "while" "do" "in" "as" "instanceof" "try" "catch" "finally" "throw" "throws" "switch" "case" "default"
  "break" "continue" "static" "final" "abstract" "private" "protected" "public" "synchronized" "assert"
] @keyword
[(void_type) (integral_type) (floating_point_type) (boolean_type)] @type
"#;

const GROOVY_OUTLINE: &str = r"
(class_declaration name: (identifier) @name) @class
(method_declaration name: (identifier) @name) @method
(function_definition name: (identifier) @name) @function
(program (juxt_function_call name: (primary_expression (identifier) @name)) @function)
(program (expression_statement (method_invocation name: (identifier) @name body: (closure))) @function)
";

const XML: &str = r#"
(STag (Name) @tag)
(ETag (Name) @tag)
(EmptyElemTag (Name) @tag)
(Attribute (Name) @attribute)
(AttValue) @string
(Comment) @comment
[(EntityRef) (CharRef)] @string.escape
(CDSect) @string
(PITarget) @keyword
(PseudoAtt (Name) @attribute)
(PseudoAttValue) @string
(doctypedecl (Name) @type)
["xml" "DOCTYPE"] @keyword
["version" "encoding" "standalone"] @attribute
["<" ">" "</" "/>" "<?" "?>"] @punctuation
"#;

/// The JVM's languages first, then the files every JVM project has beside them.
pub fn all() -> Vec<Language> {
    vec![
        Language {
            id: "java",
            name: "Java",
            extensions: &["java", "jav"],
            grammar: Some(tree_sitter_java::LANGUAGE.into()),
            highlights: tree_sitter_java::HIGHLIGHTS_QUERY.into(),
            outline: JAVA_OUTLINE.into(),
            folds: &[
                "class_body",
                "interface_body",
                "enum_body",
                "annotation_type_body",
                "constructor_body",
                "block",
                "switch_block",
                "array_initializer",
                "block_comment",
            ],
            line_comment: Some("//"),
            block_comment: Some(("/*", "*/")),
            pairs: BRACES,
            indent: 4,
            keywords: JAVA_WORDS,
            icon: Some(icon!("java")),
            ..Language::default()
        },
        Language {
            id: "kotlin",
            name: "Kotlin",
            extensions: &["kt", "kts"],
            grammar: Some(tree_sitter_kotlin_ng::LANGUAGE.into()),
            highlights: KOTLIN.into(),
            outline: KOTLIN_OUTLINE.into(),
            folds: &[
                "class_body",
                "enum_class_body",
                "function_body",
                "block",
                "lambda_literal",
                "when_expression",
                "block_comment",
            ],
            line_comment: Some("//"),
            block_comment: Some(("/*", "*/")),
            pairs: BRACES,
            indent: 4,
            keywords: KOTLIN_WORDS,
            icon: Some(icon!("kotlin")),
            ..Language::default()
        },
        Language {
            id: "scala",
            name: "Scala",
            extensions: &["scala", "sc", "sbt", "mill"],
            grammar: Some(tree_sitter_scala::LANGUAGE.into()),
            highlights: tree_sitter_scala::HIGHLIGHTS_QUERY.into(),
            outline: SCALA_OUTLINE.into(),
            folds: &[
                "template_body",
                "block",
                "case_block",
                "indented_block",
                "block_comment",
            ],
            line_comment: Some("//"),
            block_comment: Some(("/*", "*/")),
            pairs: BRACES,
            indent: 2,
            keywords: SCALA_WORDS,
            icon: Some(icon!("scala")),
            ..Language::default()
        },
        Language {
            id: "groovy",
            name: "Groovy",
            extensions: &["groovy", "gradle", "gvy"],
            file_names: &["Jenkinsfile"],
            grammar: Some(tree_sitter_groovy::LANGUAGE.into()),
            highlights: GROOVY.into(),
            outline: GROOVY_OUTLINE.into(),
            folds: &["closure", "class_body", "block", "block_comment"],
            line_comment: Some("//"),
            block_comment: Some(("/*", "*/")),
            pairs: BRACES,
            indent: 4,
            icon: Some(icon!("groovy")),
            ..Language::default()
        },
        Language {
            id: "properties",
            name: "Properties",
            extensions: &["properties"],
            file_names: &[
                "gradle.properties",
                "maven-wrapper.properties",
                "gradle-wrapper.properties",
            ],
            grammar: Some(tree_sitter_properties::LANGUAGE.into()),
            highlights: tree_sitter_properties::HIGHLIGHTS_QUERY.into(),
            outline: "(property (key) @name) @field".into(),
            line_comment: Some("#"),
            icon: Some(icon!("config")),
            ..Language::default()
        },
        Language {
            id: "xml",
            name: "XML",
            extensions: &["xml", "xsd", "xsl", "xslt", "wsdl", "fxml"],
            grammar: Some(tree_sitter_xml::LANGUAGE_XML.into()),
            highlights: XML.into(),
            outline: "(element (STag (Name) @name)) @element (element (EmptyElemTag (Name) @name)) @element".into(),
            folds: &["element", "Comment"],
            block_comment: Some(("<!--", "-->")),
            pairs: &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"')],
            indent: 4,
            icon: Some(icon!("xml")),
            ..Language::default()
        },
        Language {
            id: "json",
            name: "JSON",
            extensions: &["json", "jsonc"],
            grammar: Some(tree_sitter_json::LANGUAGE.into()),
            highlights: r"(string) @string (number) @number (escape_sequence) @string.escape (comment) @comment
[(true) (false) (null)] @keyword (pair key: (string) @property)"
                .into(),
            outline: "(pair key: (string (string_content) @name)) @field".into(),
            folds: &["object", "array"],
            line_comment: Some("//"),
            pairs: &[('[', ']'), ('{', '}'), ('"', '"')],
            indent: 2,
            icon: Some(icon!("json")),
            ..Language::default()
        },
        Language {
            id: "markdown",
            name: "Markdown",
            extensions: &["md", "markdown"],
            grammar: Some(tree_sitter_md::LANGUAGE.into()),
            highlights: tree_sitter_md::HIGHLIGHT_QUERY_BLOCK.into(),
            injections: tree_sitter_md::INJECTION_QUERY_BLOCK.into(),
            outline: "(section (atx_heading (inline) @name)) @heading".into(),
            folds: &["section", "fenced_code_block"],
            block_comment: Some(("<!--", "-->")),
            pairs: &[('(', ')'), ('[', ']'), ('`', '`')],
            indent: 2,
            icon: Some(icon!("markdown")),
            ..Language::default()
        },
        Language {
            id: "markdown_inline",
            name: "Markdown text",
            grammar: Some(tree_sitter_md::INLINE_LANGUAGE.into()),
            highlights: tree_sitter_md::HIGHLIGHT_QUERY_INLINE.into(),
            embedded: true,
            ..Language::default()
        },
        Language {
            id: "yaml",
            name: "YAML",
            extensions: &["yml", "yaml"],
            grammar: Some(tree_sitter_yaml::LANGUAGE.into()),
            highlights: tree_sitter_yaml::HIGHLIGHTS_QUERY.into(),
            outline: "(block_mapping_pair key: (_) @name) @field".into(),
            folds: &["block_mapping_pair", "block_sequence_item"],
            line_comment: Some("#"),
            indent: 2,
            icon: Some(icon!("yaml")),
            ..Language::default()
        },
        Language {
            id: "toml",
            name: "TOML",
            extensions: &["toml"],
            grammar: Some(tree_sitter_toml_ng::LANGUAGE.into()),
            highlights: tree_sitter_toml_ng::HIGHLIGHTS_QUERY.into(),
            outline: "(table [(bare_key) (dotted_key)] @name) @class".into(),
            folds: &["table", "array", "table_array_element"],
            line_comment: Some("#"),
            indent: 2,
            icon: Some(icon!("toml")),
            ..Language::default()
        },
        Language {
            id: "shellscript",
            name: "Shell",
            extensions: &["sh", "bash", "zsh"],
            file_names: &["mvnw", "gradlew"],
            grammar: Some(tree_sitter_bash::LANGUAGE.into()),
            highlights: tree_sitter_bash::HIGHLIGHT_QUERY.into(),
            outline: "(function_definition name: (word) @name) @function".into(),
            folds: &["compound_statement", "do_group", "if_statement", "case_statement"],
            line_comment: Some("#"),
            indent: 2,
            icon: Some(icon!("shell")),
            ..Language::default()
        },
        Language {
            id: "dockerfile",
            name: "Dockerfile",
            extensions: &["dockerfile", "containerfile"],
            file_names: &["Dockerfile", "Containerfile"],
            grammar: Some(tree_sitter_containerfile::LANGUAGE.into()),
            highlights: tree_sitter_containerfile::HIGHLIGHTS_QUERY.into(),
            outline: "(from_instruction (image_spec) @name) @class".into(),
            line_comment: Some("#"),
            indent: 4,
            icon: Some(icon!("docker")),
            ..Language::default()
        },
    ]
}

/// Files known by their name rather than their language.
pub fn file_types() -> Vec<FileType> {
    vec![
        FileType {
            extensions: &[],
            file_names: &["pom.xml"],
            patterns: &[],
            icon: icon!("maven"),
        },
        FileType {
            extensions: &[],
            file_names: &[
                "build.gradle",
                "build.gradle.kts",
                "settings.gradle",
                "settings.gradle.kts",
                "gradle.properties",
                "gradlew",
                "gradlew.bat",
            ],
            patterns: &[],
            icon: icon!("gradle"),
        },
        FileType {
            extensions: &[],
            file_names: &["mvnw", "mvnw.cmd"],
            patterns: &[],
            icon: icon!("maven"),
        },
        FileType {
            extensions: &["jar", "war", "ear", "zip", "tar", "gz"],
            file_names: &[],
            patterns: &[],
            icon: icon!("archive"),
        },
        FileType {
            extensions: &["log"],
            file_names: &[],
            patterns: &[],
            icon: icon!("log"),
        },
        FileType {
            extensions: &[],
            file_names: &["LICENSE", "LICENSE.md", "LICENSE.txt", "NOTICE"],
            patterns: &[],
            icon: icon!("license"),
        },
        FileType {
            extensions: &["lock"],
            file_names: &["gradle.lockfile"],
            patterns: &[],
            icon: icon!("lock"),
        },
        FileType {
            extensions: &[],
            file_names: &[".gitignore", ".gitattributes", ".gitmodules"],
            patterns: &[],
            icon: icon!("git"),
        },
    ]
}

pub fn register(r: &mut Registry) {
    for l in all() {
        if let Some(i) = l.icon {
            icons::add(i.key, i.light, i.dark);
        }
        r.languages.push(Arc::new(l));
    }
    for t in file_types() {
        icons::add(t.icon.key, t.icon.light, t.icon.dark);
        r.file_types.push(t);
    }
    // The kinds of new files, for New › Java Class and its kin.
    for i in [
        icon!("class"),
        icon!("interface"),
        icon!("enum"),
        icon!("record"),
        icon!("annotation"),
        icon!("object"),
        icon!("test"),
        // New Project's Spring Boot (Simple Icons, CC0).
        icon!("spring"),
    ] {
        icons::add(i.key, i.light, i.dark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daedalus_ui::platform::syntax::Syntaxes;
    use daedalus_ui::platform::text::Buffer;

    fn registry() -> Registry {
        let mut r = Registry::default();
        for l in all() {
            r.languages.push(Arc::new(l));
        }
        r
    }

    #[test]
    fn every_query_fits_its_grammar() {
        let s = Syntaxes::new(&registry());
        assert!(s.problems.is_empty(), "{:#?}", s.problems);
    }

    fn outline(language: &str, text: &str) -> Vec<String> {
        let s = Syntaxes::new(&registry());
        let b = Buffer::new(text);
        let tree = s.parse(language, &b).expect("parsed");
        tree.outline(b.rope()).into_iter().map(|i| i.name).collect()
    }

    #[test]
    fn the_outline_names_classes_and_their_members() {
        let java = "package a;\npublic class Shop {\n  private int count;\n  Shop() {}\n  void buy(String x) {}\n}\nrecord Item(String name) {}\nenum Size { S, M }\n";
        assert_eq!(
            outline("java", java),
            ["Shop", "count", "Shop", "buy", "Item", "Size", "S", "M"]
        );
        let kotlin = "package a\nclass Shop(val n: Int) {\n  val total = 0\n  fun buy(x: String) {}\n}\nobject Cache\nfun main() {}\nval top = 1\n";
        assert_eq!(
            outline("kotlin", kotlin),
            ["Shop", "total", "buy", "Cache", "main", "top"]
        );
        let scala = "package a\nclass Shop {\n  val total = 0\n  def buy(x: String): Unit = ()\n}\nobject Main {\n  def main(args: Array[String]): Unit = ()\n}\ntrait Pay\n";
        assert_eq!(outline("scala", scala), ["Shop", "total", "buy", "Main", "main", "Pay"]);
    }
}
