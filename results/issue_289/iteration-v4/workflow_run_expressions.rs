//! No workflow `run:` script contains a `${{ … }}` expression (issue #289).
//!
//! GitHub pastes the value of an expression into the script text before the shell parses it,
//! so quoting does not protect against a value that holds shell syntax. A value from the
//! workflow context must reach the shell as an environment variable instead (`env:`).
//!
//! Which text is a script depends on the structure around it, so the tests read the workflow
//! with a small YAML reader (`xtask` has no YAML dependency). It covers mappings, lists and
//! every scalar style, in block and flow form. Anything else is an error, never a silent pass:
//! anchors, aliases, tags, `? ` keys, `---`, tabs between tokens, and an expression or `<<` as
//! a key where the key decides what is a script.

#![forbid(unsafe_code)]

use std::path::Path;

/// A piece of the workflow, or why it cannot be read (`line: reason`).
type Read<T> = Result<T, String>;

enum Node {
    Scalar(Scalar),
    List(Vec<Node>),
    Map(Vec<(Scalar, Node)>),
}

/// Decoded text (empty for a missing value), the source line it starts on, and the source
/// lines on which it opens an expression.
struct Scalar {
    text: String,
    line: usize,
    expressions: Vec<usize>,
}

impl Scalar {
    fn new(line: usize) -> Self {
        Scalar {
            text: String::new(),
            line,
            expressions: Vec::new(),
        }
    }

    fn push(&mut self, c: char, line: usize) {
        self.text.push(c);
        if self.text.ends_with("${{") {
            self.expressions.push(line);
        }
    }
}

fn is_blank(c: Option<char>) -> bool {
    matches!(c, None | Some(' ' | '\t' | '\n'))
}

/// A cursor over the workflow. Lines and columns count from 1, so an indent of 0 is "outside
/// the document's top-level mapping".
struct Reader {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
}

impl Reader {
    fn error<T>(&self, reason: &str) -> Read<T> {
        Err(format!("{}: {reason}", self.line))
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn peek(&self) -> Option<char> {
        self.peek_at(0)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        self.col += 1;
        if c == '\n' {
            self.line += 1;
            self.col = 1;
        }
        Some(c)
    }

    /// Skips spaces, line breaks and comments, up to the next token.
    fn skip_space(&mut self) {
        while let Some(c) = self.peek() {
            match c {
                '#' => self.skip_line(),
                ' ' | '\n' => {
                    self.bump();
                }
                _ => return,
            }
        }
    }

    fn skip_line(&mut self) {
        while self.peek().is_some_and(|c| c != '\n') {
            self.bump();
        }
    }

    /// Requires that only a comment follows on this line.
    fn end_line(&mut self) -> Read<()> {
        while self.peek() == Some(' ') {
            self.bump();
        }
        match self.peek() {
            None | Some('\n') => Ok(()),
            Some('#') => {
                self.skip_line();
                Ok(())
            }
            Some(_) => self.error("unexpected text after a value"),
        }
    }

    /// The value of a `- ` or, with `is_key`, of a `key:`. `indent` is the column of that dash
    /// or key; a value on a later line must be deeper, except the list of a key.
    fn block_value(&mut self, indent: usize, is_key: bool) -> Read<Node> {
        let line = self.line;
        self.skip_space();
        let is_list = self.peek() == Some('-') && is_blank(self.peek_at(1));
        let same_line = self.line == line;
        let deeper = self.col > indent || (self.col == indent && is_key && is_list);
        if self.peek().is_none() || !(same_line || deeper) {
            return Ok(self.missing());
        }
        let may_nest = !(same_line && is_key);
        if is_list && may_nest {
            return self.block_list();
        }
        let node = match self.peek() {
            Some('|' | '>') => return self.block_scalar(indent),
            Some('[' | '{') => self.flow_value()?,
            _ => {
                let col = self.col;
                let scalar = self.scalar(Some(indent))?;
                if may_nest && self.ends_key(&scalar) {
                    return self.block_map(col, scalar);
                }
                Node::Scalar(scalar)
            }
        };
        self.end_line()?;
        Ok(node)
    }

    /// The value of a key or dash that has none.
    fn missing(&self) -> Node {
        Node::Scalar(Scalar::new(self.line))
    }

    /// Whether `scalar`, which was just read, is the key of a block mapping.
    fn ends_key(&mut self, scalar: &Scalar) -> bool {
        while self.peek() == Some(' ') {
            self.bump();
        }
        self.line == scalar.line && self.peek() == Some(':') && is_blank(self.peek_at(1))
    }

    fn block_list(&mut self) -> Read<Node> {
        let indent = self.col;
        let mut items = Vec::new();
        while self.col == indent && self.peek() == Some('-') && is_blank(self.peek_at(1)) {
            self.bump();
            items.push(self.block_value(indent, false)?);
            self.skip_space();
        }
        Ok(Node::List(items))
    }

    /// Reads on from the colon after the first key, which is at column `indent`.
    fn block_map(&mut self, indent: usize, mut key: Scalar) -> Read<Node> {
        let mut entries = Vec::new();
        loop {
            self.bump();
            entries.push((key, self.block_value(indent, true)?));
            self.skip_space();
            if self.peek().is_none() || self.col < indent {
                return Ok(Node::Map(entries));
            }
            let aligned = self.col == indent;
            key = self.scalar(Some(indent))?;
            if !(aligned && self.ends_key(&key)) {
                return self.error("expected a `key:` in line with the one before");
            }
        }
    }

    /// A `|` or `>` block. Every line of it is text, a `#` line included.
    fn block_scalar(&mut self, indent: usize) -> Read<Node> {
        self.bump();
        let mut content_col = None;
        while let Some(c @ ('+' | '-' | '1'..='9')) = self.peek() {
            content_col = c.to_digit(10).map(|d| indent + d as usize).or(content_col);
            self.bump();
        }
        self.end_line()?;
        let mut scalar = Scalar::new(self.line);
        while self.bump().is_some() {
            let spaces = (0..).take_while(|&i| self.peek_at(i) == Some(' ')).count();
            if !matches!(self.peek_at(spaces), None | Some('\n')) {
                let col = spaces + 1;
                if col <= indent || col < *content_col.get_or_insert(col) {
                    break;
                }
            }
            while let Some(c) = self.peek().filter(|&c| c != '\n') {
                scalar.push(c, self.line);
                self.bump();
            }
            scalar.push('\n', self.line);
        }
        Ok(Node::Scalar(scalar))
    }

    /// A value in flow form: `[a, b]`, `{a: b}`, or a scalar inside one of these.
    fn flow_value(&mut self) -> Read<Node> {
        match self.peek() {
            Some('[') => {
                let mut items = Vec::new();
                while self.flow_next(']', items.is_empty())? {
                    let item = self.flow_value()?;
                    self.skip_space();
                    items.push(match item {
                        // `[key: value]` holds a mapping with one entry.
                        Node::Scalar(key) if self.peek() == Some(':') => {
                            Node::Map(vec![(key, self.flow_map_value()?)])
                        }
                        item => item,
                    });
                }
                Ok(Node::List(items))
            }
            Some('{') => {
                let mut entries = Vec::new();
                while self.flow_next('}', entries.is_empty())? {
                    let key = self.scalar(None)?;
                    entries.push((key, self.flow_map_value()?));
                }
                Ok(Node::Map(entries))
            }
            _ => Ok(Node::Scalar(self.scalar(None)?)),
        }
    }

    /// Steps over the opening bracket or a comma. False once `close` ends the collection.
    fn flow_next(&mut self, close: char, is_first: bool) -> Read<bool> {
        self.skip_space();
        if is_first || self.peek() == Some(',') {
            self.bump();
            self.skip_space();
        } else if self.peek() != Some(close) {
            return self.error("expected `,` or the closing bracket");
        }
        let ended = self.peek() == Some(close);
        if ended {
            self.bump();
        }
        Ok(!ended)
    }

    fn flow_map_value(&mut self) -> Read<Node> {
        self.skip_space();
        if self.peek() != Some(':') {
            return Ok(self.missing());
        }
        self.bump();
        self.skip_space();
        match self.peek() {
            Some(',' | ']' | '}') => Ok(self.missing()),
            _ => self.flow_value(),
        }
    }

    /// A quoted or plain scalar; `indent` is that of the enclosing key or dash in block form,
    /// `None` in flow form.
    fn scalar(&mut self, indent: Option<usize>) -> Read<Scalar> {
        match self.peek() {
            Some(quote @ ('"' | '\'')) => self.quoted(quote),
            Some('-' | '?' | ':') if is_blank(self.peek_at(1)) => {
                self.error("unexpected indicator")
            }
            Some('&' | '*' | '!') => self.error("an anchor, alias or tag"),
            None | Some(',' | '[' | ']' | '{' | '}' | '|' | '>' | '%' | '@' | '`' | '\t') => {
                self.error("expected a value")
            }
            Some(_) => Ok(self.plain(indent)),
        }
    }

    /// Ends at the closing quote, wherever the lines in between are indented.
    fn quoted(&mut self, quote: char) -> Read<Scalar> {
        let mut scalar = Scalar::new(self.line);
        self.bump();
        while let Some(c) = self.bump() {
            match c {
                '\'' if quote == '\'' && self.peek() == Some('\'') => {
                    self.bump();
                    scalar.push('\'', self.line);
                }
                '\\' if quote == '"' => {
                    if let Some(c) = self.escape()? {
                        scalar.push(c, self.line);
                    }
                }
                _ if c == quote => return Ok(scalar),
                _ => scalar.push(c, self.line),
            }
        }
        Err(format!("{}: a quote that is not closed", scalar.line))
    }

    /// What follows a backslash in double quotes. An escaped line break stands for nothing.
    fn escape(&mut self) -> Read<Option<char>> {
        let digits = match self.bump() {
            Some('x') => 2,
            Some('u') => 4,
            Some('U') => 8,
            Some('\n') => {
                while matches!(self.peek(), Some(' ' | '\t')) {
                    self.bump();
                }
                return Ok(None);
            }
            Some(c @ ('"' | '\\' | '/')) => return Ok(Some(c)),
            // A control character or some kind of space.
            Some(c) if "0abtnvfre N_LP\t".contains(c) => return Ok(Some(' ')),
            _ => return self.error("an unknown escape"),
        };
        let code = (0..digits).try_fold(0, |n, _| Some(n * 16 + self.bump()?.to_digit(16)?));
        match code.and_then(char::from_u32) {
            Some(c) => Ok(Some(c)),
            None => self.error("an escape that is no character"),
        }
    }

    /// An unquoted scalar. In block form it goes on over later lines deeper than `indent`.
    fn plain(&mut self, indent: Option<usize>) -> Scalar {
        let mut scalar = Scalar::new(self.line);
        while let Some(c) = self.peek() {
            let ends = match c {
                '#' => is_blank(scalar.text.chars().last()),
                ':' => match self.peek_at(1) {
                    Some(',' | '[' | ']' | '{' | '}') => indent.is_none(),
                    next => is_blank(next),
                },
                ',' | '[' | ']' | '{' | '}' => indent.is_none(),
                '\n' => indent.is_some_and(|indent| self.next_col() <= indent),
                _ => false,
            };
            if ends {
                break;
            }
            scalar.push(c, self.line);
            self.bump();
        }
        let len = scalar.text.trim_end_matches([' ', '\t', '\n']).len();
        scalar.text.truncate(len);
        scalar
    }

    /// The column of the first text after this line break; 0 if there is none.
    fn next_col(&self) -> usize {
        let mut col = 0;
        for c in &self.chars[self.pos..] {
            match c {
                '\n' => col = 1,
                ' ' => col += 1,
                _ => return col,
            }
        }
        0
    }
}

fn read_yaml(text: &str) -> Read<Node> {
    let text = text.replace("\r\n", "\n");
    // YAML parsers disagree on these. Where one ends a line, it also ends a comment.
    let odd = |c: char| match c {
        '\n' | '\t' => false,
        '\u{feff}' | '\u{2028}' | '\u{2029}' => true,
        c => c.is_control(),
    };
    if let Some(at) = text.find(odd) {
        let line = text[..at].matches('\n').count() + 1;
        return Err(format!("{line}: a control character or byte order mark"));
    }
    let mut reader = Reader {
        chars: text.chars().collect(),
        pos: 0,
        line: 1,
        col: 1,
    };
    let root = reader.block_value(0, false)?;
    reader.skip_space();
    match reader.peek() {
        None => Ok(root),
        Some(_) => reader.error("unexpected text after the last value"),
    }
}

/// The entries of a mapping whose keys decide what is a script; `line` is where it belongs.
///
/// GitHub evaluates an expression in a key: `${{ 'run' }}:` is `run:`. The reader does not, so
/// it cannot tell what such an entry is, and refuses it.
fn entries(node: &Node, line: usize) -> Read<&[(Scalar, Node)]> {
    let Node::Map(entries) = node else {
        return Err(format!("{line}: expected a mapping"));
    };
    for (key, _) in entries {
        if !key.expressions.is_empty() {
            return Err(format!("{}: an expression in a key", key.line));
        }
        if key.text == "<<" {
            return Err(format!("{}: a merge key", key.line));
        }
    }
    Ok(entries)
}

/// The lines on which a `run:` script opens an expression.
fn script_expressions(workflow: &str) -> Read<Vec<usize>> {
    let mut lines = Vec::new();
    for (key, jobs) in entries(&read_yaml(workflow)?, 1)? {
        if key.text != "jobs" {
            continue;
        }
        for (id, job) in entries(jobs, key.line)? {
            for (key, steps) in entries(job, id.line)? {
                if key.text == "steps" {
                    collect(steps, key.line, &mut lines)?;
                }
            }
        }
    }
    lines.dedup();
    Ok(lines)
}

/// Adds the lines for every script in or below `node`. What `env:` and `with:` hold is data,
/// even under the name `run`.
fn collect(node: &Node, line: usize, lines: &mut Vec<usize>) -> Read<()> {
    match node {
        Node::Scalar(_) => {}
        Node::List(items) => {
            for item in items {
                collect(item, line, lines)?;
            }
        }
        Node::Map(_) => {
            for (key, value) in entries(node, line)? {
                match (key.text.as_str(), value) {
                    ("env" | "with", _) => {}
                    ("run", Node::Scalar(script)) => lines.extend(&script.expressions),
                    _ => collect(value, key.line, lines)?,
                }
            }
        }
    }
    Ok(())
}

#[test]
fn no_workflow_script_contains_an_expression() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut paths: Vec<_> = std::fs::read_dir(root.join(".github/workflows"))
        .expect("list .github/workflows")
        .map(|entry| entry.expect("list .github/workflows").path())
        // GitHub runs no other files.
        .filter(|path| path.extension().is_some_and(|e| e == "yml" || e == "yaml"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no workflow found");

    let mut found = String::new();
    for path in paths {
        let name = path.strip_prefix(root).unwrap().display();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {name}: {e}"));
        match script_expressions(&text) {
            Ok(lines) => {
                for line in lines {
                    let source = text.lines().nth(line - 1).unwrap_or_default().trim();
                    found += &format!("{name}:{line}: {source}\n");
                }
            }
            Err(error) => found += &format!("{name}:{error}: this test cannot read it\n"),
        }
    }
    assert!(
        found.is_empty(),
        "a `run:` script must not contain `${{{{ … }}}}`: pass the value through `env:` and \
         read \"$NAME\" (AGENTS.md, Workflows)\n{found}"
    );
}

/// A workflow with one job, whose steps begin on line 6.
fn with_steps(steps: &str) -> String {
    format!("on: push\njobs:\n  build:\n    timeout-minutes: 5\n    steps:{steps}")
}

/// Requires a report for exactly the lines with a `{{ bad }}`. The fixtures write `{{ ok }}`
/// for an expression outside a script.
#[track_caller]
fn check(workflow: &str) {
    let numbered = workflow.lines().zip(1..);
    let bad = numbered.filter(|(text, _)| text.contains("{{ bad }}"));
    let expected: Vec<usize> = bad.map(|(_, line)| line).collect();
    assert_eq!(script_expressions(workflow), Ok(expected), "{workflow}");
}

#[test]
fn an_expression_in_a_block_script_is_found() {
    let steps = with_steps(
        r#"
      - run: HEADER
          echo "${{ bad }}" "${{ bad }}"
          # a shell comment is script text: ${{ bad }}

            echo deeper
          echo '${{ bad }}'
      - name: ${{ ok }}
        run: HEADER
          ${{ bad }}
        env:
          A: ${{ ok }}
"#,
    );
    let headers = [
        "|",
        ">",
        "|-",
        ">-",
        "|+",
        ">+",
        "|2",
        ">2",
        "|2-",
        ">-2",
        "| # ${{ ok }}",
    ];
    for header in headers {
        let workflow = steps.replace("HEADER", header);
        check(&workflow);
        check(&workflow.replace('\n', "\r\n"));
    }
    // A digit gives the indent, so the first line may be deeper than the rest.
    check(&with_steps(
        r#"
      - run: |4
              # ${{ bad }}
            ${{ bad }}
          # ${{ ok }}
      - run:
          |
          ${{ bad }}"#,
    ));
}

#[test]
fn an_expression_in_a_one_line_script_is_found() {
    check(&with_steps(
        r##"
      - run: echo ${{ bad }}
      - name: a
        run: ${{ bad }}
      -
        run: echo ${{ bad }}
      - run: echo a#b c:d [e], {f} g:,:[:]:{:} ${{ bad }}
      - env:
        run: echo ${{ bad }}
      - run: echo ok
        with:
      - group:
        - run: echo ${{ bad }}
        run: echo ${{ bad }}
      - run: "echo \"# ${{ bad }}"
      - run: 'it''s # ${{ bad }}' # ${{ ok }}
      - run: "\x24{{ bad }}"
      - run: "\u0024{{ bad }}"
      - run: "\"\\\/ ${{ bad }}"
      - run: "\U00000024\x7b{ bad }} \t\x5C ${{ bad }}"
      - "run": echo ${{ bad }}
      - 'run' : echo ${{ bad }}
      - run : echo ${{ bad }}
      - "r\x75n": echo ${{ bad }}
"##,
    ));
}

#[test]
fn an_expression_on_a_later_line_of_a_script_is_found() {
    check(&with_steps(
        r#"
      - run: echo one
          two ${{ bad }}

         - three ${{ bad }}
      - run:
          echo ${{ bad }}
      - run: # ${{ ok }}

          "echo ${{ bad }}"
      - run: "echo one
        # in line with the key: ${{ bad }}

  run: ${{ bad }}"
      - run: 'echo one
        # ${{ bad }}'
      - run: "$\
          {{ bad }}"
"#,
    ));
}

#[test]
fn an_expression_in_a_flow_form_script_is_found() {
    check(&with_steps(
        r#"
      - {name: '${{ ok }}', run: 'echo ok', if: "${{ ok }}"}
      - { name: 'a' , "run" : 'echo # ${{ bad }}' }
      - {"run":"echo }, ${{ bad }}", env: {run: '${{ ok }}'}}
      - { # ${{ ok }}
          name: [a
            b, 'c', {d: e}, f: '${{ ok }}', 'g' : h, i: ],
          empty: , bare,
          run : "echo one
        ${{ bad }}", }
      - {with:{run: '${{ ok }}'}, env:[run: '${{ ok }}'], run:
          '${{ bad }}'}
      - [run: '${{ bad }}']
"#,
    ));
    check(&with_steps(
        " [{run: '${{ bad }}'}, {name: '${{ ok }}', run: ok}]",
    ));
    check("{jobs: {a: {steps: [{run: '${{ bad }}'}], name: '${{ ok }}'}}}\n");
}

#[test]
fn an_expression_in_another_field_is_not_reported() {
    check(&with_steps(
        r#"
      - name: ${{ ok }}
        if: ${{ ok }}
        env:
          run: ${{ ok }}
          ${{ ok }}: a
        run: echo ok
      - uses: a/b@c
        with:
          run: |
            ${{ ok }}
          steps:
            - run: ${{ ok }}
      - name: "a name with
          run: ${{ ok }}"
        run: echo ok
      - name: >
          run: ${{ ok }}
        run: echo ok
      - name: a name with
          ${{ ok }}
        run: echo "$ {{ ok }} $"
      - run: |
          echo $
          {{ ok }}
      - run: 'echo $''{{ ok }}'
      - run: "echo \\x24{{ ok }}"
      - run: |
        name: ${{ ok }}
      - name: ${{ ok }}
        run:"#,
    ));
    check(
        r#"
name: a
run-name: ${{ ok }}
on:
  workflow_dispatch:
    inputs:
      run: {default: "${{ ok }}"}
env:
  run: ${{ ok }}
defaults:
  run:
    shell: ${{ ok }}
steps:
  - run: ${{ ok }}
jobs:
  run:
    name: ${{ ok }}
    outputs:
      run: ${{ ok }}
    strategy:
      matrix:
        ${{ ok }}: [a]
        run: ["${{ ok }}",
              b]
    steps:
    - run: echo ok
  call:
    uses: ./a.yml
    with:
      run: ${{ ok }}
"#,
    );
}

#[test]
fn an_expression_in_a_yaml_comment_is_not_reported() {
    check(&with_steps(
        r#" # ${{ ok }}
      # run: ${{ ok }}
      - run: |
          echo ok
         # less indented than the script: ${{ ok }}
        # ${{ ok }}
# ${{ ok }}
      - run: echo ok # ${{ ok }}
        # run: ${{ ok }}
      - run: "echo ok" # ${{ ok }}"#,
    ));
}

/// Requires that the reader refuses the workflow, at the first line that holds `here`.
#[track_caller]
fn check_refused(workflow: &str, here: &str, reason: &str) {
    let mut numbered = workflow.split('\n').zip(1..);
    let (_, line) = numbered.find(|(text, _)| text.contains(here)).unwrap();
    let expected = Err(format!("{line}: {reason}"));
    assert_eq!(script_expressions(workflow), expected, "{workflow}");
}

#[test]
fn a_key_written_as_an_expression_is_refused() {
    let reason = "an expression in a key";
    for key in [
        "${{ 'run' }}",
        "\"${{ 'run' }}\"",
        "'${{ ''run'' }}'",
        "\"\\x24{{ 'run' }}\"",
        "r${{ 'un' }}",
    ] {
        let steps = with_steps("\n      - name: a\n        KEY: echo ${{ bad }}\n");
        check_refused(&steps.replace("KEY", key), "bad", reason);
    }
    let flow = with_steps("\n      - {name: a, \"${{ 'run' }}\": 'echo ${{ bad }}'}\n");
    check_refused(&flow, "bad", reason);
    let nested = with_steps("\n      - group:\n        - ${{ 'run' }}: ${{ bad }}\n");
    check_refused(&nested, "bad", reason);

    let steps = with_steps("\n      - run: echo ${{ bad }}\n");
    for key in ["steps", "build", "jobs"] {
        let expression = format!("${{{{ '{key}' }}}}:");
        let workflow = steps.replace(&format!("{key}:"), &expression);
        check_refused(&workflow, &expression, reason);
    }
}

#[test]
fn yaml_that_the_reader_does_not_cover_is_refused() {
    let property = "an anchor, alias or tag";
    let value = "expected a value";
    let unaligned = "expected a `key:` in line with the one before";
    let bracket = "expected `,` or the closing bracket";
    for (step, here, reason) in [
        ("- run: *script", "run", property),
        ("- run: &script echo ${{ bad }}", "run", property),
        ("- run: !!str echo ${{ bad }}", "run", property),
        ("- *step", "*", property),
        ("- <<: {run: ok}", "<<", "a merge key"),
        ("- ? run\n        : ${{ bad }}", "?", "unexpected indicator"),
        ("- run: - ${{ bad }}", "run", "unexpected indicator"),
        ("- run:\t${{ bad }}", "run", value),
        ("- run: \"\\q\"", "run", "an unknown escape"),
        ("- run: \"\\xZZ\"", "run", "an escape that is no character"),
        ("- run: 'echo", "run", "a quote that is not closed"),
        ("- run: 'echo' ok", "run", "unexpected text after a value"),
        ("- name: a: b", "name", "unexpected text after a value"),
        ("- {run: ${{ bad }}}", "run", bracket),
        ("- {run: a[b}", "run", bracket),
        ("- {name: 'a' run: b}", "run", bracket),
        ("- name: a\n       run: ${{ bad }}", "run", unaligned),
    ] {
        check_refused(&with_steps(&format!("\n      {step}\n")), here, reason);
    }
    for c in ",[]{}|>%@`".chars() {
        let steps = format!("\n      - name: a\n        {c}run: ${{{{ bad }}}}\n");
        check_refused(&with_steps(&steps), "run", value);
    }

    let steps = with_steps("\n      - run: ${{ bad }}\n");
    let odd = "a control character or byte order mark";
    for c in ['\r', '\u{b}', '\u{85}', '\u{2028}', '\u{2029}', '\u{feff}'] {
        let workflow = steps.replace("push\n", &format!("push # a{c}b\n"));
        check_refused(&workflow, "push", odd);
    }
    check_refused(&format!("\u{feff}{steps}"), "push", odd);

    let map = "expected a mapping";
    check_refused("- run: ${{ bad }}", "run", map);
    check_refused("on: push\njobs: ${{ bad }}", "jobs", map);
    check_refused("jobs:\n  a: ${{ bad }}", "a:", map);
    let after = "unexpected text after the last value";
    check_refused("{jobs: {}}\non: push", "push", after);
    check_refused(&format!("{steps}---\n{steps}"), "---", unaligned);
}
