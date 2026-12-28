//! No workflow `run:` script contains a `${{ … }}` expression (issue #289).
//!
//! GitHub pastes the value of an expression into the script text before the shell parses it,
//! so quoting does not protect against a value that holds shell syntax. A value from the
//! workflow context must reach the shell as an environment variable instead (`env:`).
//!
//! `xtask` has no YAML parser, so the scanner below reads by indentation, like the other
//! `xtask/tests` files. Unlike their `run_script_lines` it keeps the `#` lines of a script:
//! GitHub expands an expression there too, and a value with a line break leaves the comment.
//! It does not follow a YAML alias (`run: *name`) to its anchor.

#![forbid(unsafe_code)]

use std::path::Path;

/// How the value of a key continues on the lines below it.
enum Scalar {
    /// Nothing after the key yet: the next line decides.
    Pending,
    /// An unquoted value; ` #` starts a YAML comment.
    Plain,
    /// A quoted value, up to this closing quote.
    Quoted(char),
    /// A `|` or `>` block, with its content indent once known.
    Block(Option<usize>),
}

/// A value being read: the column of its key, and whether the key is `run`.
struct Open {
    key_indent: usize,
    is_run: bool,
    scalar: Scalar,
}

/// `text` without a trailing YAML comment (a `#` at the start or after whitespace).
fn strip_comment(text: &str) -> &str {
    let mut after_space = true;
    for (i, c) in text.char_indices() {
        if c == '#' && after_space {
            return text[..i].trim_end();
        }
        after_space = c.is_whitespace();
    }
    text.trim_end()
}

/// The part of `text` before the closing `quote`, or `None` if it does not close here.
fn before_closing_quote(text: &str, quote: char) -> Option<&str> {
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\\' && quote == '"' {
            chars.next();
        } else if c == quote {
            if quote == '\'' && chars.peek().is_some_and(|&(_, next)| next == '\'') {
                chars.next();
            } else {
                return Some(&text[..i]);
            }
        }
    }
    None
}

/// The first line of a value: its script text, and how it continues.
fn start_value(value: &str, key_indent: usize) -> (&str, Option<Scalar>) {
    let mut value = value.trim_start();
    // An anchor or a tag may precede the value.
    while value.starts_with(['&', '!']) {
        value = value
            .split_once(char::is_whitespace)
            .map_or("", |(_, rest)| rest.trim_start());
    }
    if value.starts_with(['|', '>']) {
        // The header holds only indicators and a YAML comment, never script text. A digit
        // sets the content indent; otherwise the first line of the block does.
        let digit = strip_comment(value).chars().find_map(|c| c.to_digit(10));
        let indent = digit.map(|d| key_indent + d as usize);
        return ("", Some(Scalar::Block(indent)));
    }
    if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let rest = &value[1..];
        return match before_closing_quote(rest, quote) {
            Some(text) => (text, None),
            None => (rest, Some(Scalar::Quoted(quote))),
        };
    }
    match strip_comment(value) {
        "" => ("", Some(Scalar::Pending)),
        text => (text, Some(Scalar::Plain)),
    }
}

/// `key: value` split into the unquoted key and the rest, if the line has that form.
fn split_key(line: &str) -> Option<(&str, &str)> {
    let colon = line
        .match_indices(':')
        .map(|(i, _)| i)
        .find(|&i| line[i + 1..].is_empty() || line[i + 1..].starts_with([' ', '\t']))?;
    let key = line[..colon].trim().trim_matches(['"', '\'']);
    Some((key, &line[colon + 1..]))
}

/// Every line of every `run:` script in `yaml` that holds an expression, as
/// `(line number, trimmed line)`.
fn expressions_in_run_scripts(yaml: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut open: Option<Open> = None;

    for (index, raw) in yaml.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let mut check = |script: &str| {
            if script.contains("${{") {
                found.push((index + 1, trimmed));
            }
        };

        // A line of the value being read. Whatever ends that value falls through and is
        // read as a new line of the workflow.
        if let Some(mut value) = open.take().filter(|v| indent > v.key_indent) {
            match value.scalar {
                Scalar::Block(content) => {
                    let content = content.unwrap_or(indent);
                    if indent >= content {
                        if value.is_run {
                            check(trimmed);
                        }
                        value.scalar = Scalar::Block(Some(content));
                        open = Some(value);
                        continue;
                    }
                }
                Scalar::Quoted(quote) => {
                    match before_closing_quote(trimmed, quote) {
                        Some(text) => check(text),
                        None => {
                            check(trimmed);
                            open = Some(value);
                        }
                    }
                    continue;
                }
                Scalar::Plain => {
                    if !trimmed.starts_with('#') {
                        check(strip_comment(trimmed));
                        open = Some(value);
                    }
                    continue;
                }
                Scalar::Pending => {
                    if trimmed.starts_with('#') {
                        open = Some(value);
                        continue;
                    }
                    // `run:` may also hold a mapping (`defaults.run`, a job named `run`);
                    // that is no script, and its keys are read as usual.
                    let quoted = trimmed.starts_with(['"', '\'']);
                    if quoted || (split_key(trimmed).is_none() && !trimmed.starts_with("- ")) {
                        let (text, scalar) = start_value(trimmed, value.key_indent);
                        check(text);
                        open = scalar.map(|scalar| Open { scalar, ..value });
                        continue;
                    }
                }
            }
        }

        if trimmed.starts_with('#') {
            continue;
        }
        // `- key: …` puts the key on the list item's own line, right of the dash.
        let line = match trimmed.strip_prefix('-') {
            Some(rest) if rest.starts_with([' ', '\t']) => rest.trim_start(),
            _ => trimmed,
        };
        // `{ name: …, run: … }` on one line: not taken apart, so any expression counts.
        let mut flow_keys = line.split(['{', ',']).filter_map(split_key);
        if line.starts_with('{') && flow_keys.any(|(key, _)| key == "run") {
            check(strip_comment(line));
            continue;
        }
        let Some((key, value)) = split_key(line) else {
            continue;
        };
        let key_indent = indent + (trimmed.len() - line.len());
        let is_run = key == "run";
        let (text, scalar) = start_value(value, key_indent);
        if is_run {
            check(text);
        }
        // Of the other keys only a block matters: its text can look like a `run:` key.
        open = scalar
            .filter(|scalar| is_run || matches!(scalar, Scalar::Block(_)))
            .map(|scalar| Open {
                key_indent,
                is_run,
                scalar,
            });
    }
    found
}

/// The line numbers the scanner reports.
fn lines(yaml: &str) -> Vec<usize> {
    expressions_in_run_scripts(yaml)
        .into_iter()
        .map(|(line, _)| line)
        .collect()
}

#[test]
fn no_workflow_run_script_contains_an_expression() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows");
    let mut scanned = 0;
    let mut offending = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("read .github/workflows") {
        let path = entry.expect("read a .github/workflows entry").path();
        if !path
            .extension()
            .is_some_and(|ext| ext == "yml" || ext == "yaml")
        {
            continue;
        }
        let yaml = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        scanned += 1;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        for (line, text) in expressions_in_run_scripts(&yaml) {
            offending.push(format!(".github/workflows/{name}:{line}: {text}"));
        }
    }
    offending.sort();

    assert!(scanned > 0, "no workflow file found in {}", dir.display());
    assert!(
        offending.is_empty(),
        "GitHub expands an expression in a `run:` script before the shell parses it. Pass the \
         value through `env:` and read the variable instead:\n{}",
        offending.join("\n")
    );
}

#[test]
fn an_expression_in_a_block_script_is_caught() {
    for header in ["|", ">", "|-", ">-", "|+", ">+", "|2-", "| # note", "&x |"] {
        let yaml = format!(
            "steps:\n  - name: a\n    run: {header}\n      echo one\n\n      echo ${{{{ x }}}}\n    \
             env:\n      A: ${{{{ x }}}}\n  - run: {header}\n      echo ${{{{ x }}}}\n"
        );
        assert_eq!(lines(&yaml), [6, 10], "header {header:?}");
    }
}

#[test]
fn an_expression_in_a_one_line_script_is_caught() {
    for step in [
        "    run: echo ${{ x }}",
        "    run: echo ${{ x }} # note",
        "    run: \"echo ${{ x }}\"",
        "    run: 'echo it''s # ${{ x }}'",
        "    run: \"echo \\\" # ${{ x }}\"",
        "    \"run\": echo ${{ x }}",
        "  - run: echo ${{ x }}",
        "  -   run: echo ${{ x }}",
        "  - { name: a, run: \"echo ${{ x }}\" }",
    ] {
        assert_eq!(lines(step), [1], "{step}");
    }
}

#[test]
fn an_expression_on_a_later_line_of_a_script_without_a_block_is_caught() {
    for step in [
        "- run: echo one\n    ${{ x }}\n",
        "- run: \"echo one\n    # ${{ x }}\"\n",
        "- run:\n    echo ${{ x }}\n",
        "- run:\n    'echo ${{ x }}'\n",
    ] {
        assert_eq!(lines(step), [2], "{step}");
    }
}

#[test]
fn an_expression_in_a_comment_inside_a_script_is_caught() {
    let yaml = "steps:\n  - run: |\n      # ${{ x }}\n      echo one\n        # ${{ x }}\n";
    assert_eq!(lines(yaml), [3, 5]);
}

#[test]
fn an_expression_outside_a_script_is_not_caught() {
    let yaml = r#"
name: ${{ x }}
defaults:
  run:
    working-directory: ${{ x }}
jobs:
  run:
    if: ${{ x }}
    steps:
      # run: ${{ x }}
      - name: run ${{ x }}
        if: >-
          ${{ x }}
        env:
          A: ${{ x }}
        run: | # ${{ x }}
          echo "$A"
        # ${{ x }}
      - run: echo "$A" # ${{ x }}
          # ${{ x }}
        env:
          A: ${{ x }}
      - run: "echo $A" # ${{ x }}
      - run: |
            echo "$A"
          # ${{ x }}
      - uses: a/b@c
        with:
          text: |
            run: echo ${{ x }}
          run-id: ${{ x }}
      - { uses: a/b@c, name: "run ${{ x }}" }
"#;
    assert_eq!(lines(yaml), [0; 0]);
}
