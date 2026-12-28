//! No workflow `run:` script contains a `${{ … }}` expression (issue #289).
//!
//! GitHub pastes the value of an expression into the script text before the shell parses it,
//! so quoting does not protect against a value that holds shell syntax. A value from the
//! workflow context must reach the shell as an environment variable instead (`env:`).
//!
//! Which text is a script depends on the structure around it, so the tests read the workflow
//! with a small YAML reader (`xtask` has no YAML dependency). It covers mappings, lists and
//! every scalar style, in block and flow form. Anything else is an error, never a silent pass:
//! anchors, aliases, tags, `? ` keys, `---`, and tabs between tokens.

#![forbid(unsafe_code)]

use std::path::Path;

/// A piece of the workflow, or why it cannot be read (`line: reason`).
type Read<T> = Result<T, String>;

enum Node {
    Scalar(Scalar),
    List(Vec<Node>),
    Map(Vec<(String, Node)>),
}

impl Node {
    /// The values a mapping holds under `key`; none if this is no mapping.
    fn values(&self, key: &'static str) -> impl Iterator<Item = &Node> {
        let entries: &[(String, Node)] = match self {
            Node::Map(entries) => entries,
            _ => &[],
        };
        let matching = entries.iter().filter(move |(name, _)| name == key);
        matching.map(|(_, value)| value)
    }
}

/// Decoded text (empty for a missing value), and the source lines on which it opens an
/// expression.
#[derive(Default)]
struct Scalar {
    text: String,
    expressions: Vec<usize>,
}

impl Scalar {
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
            return Ok(Node::Scalar(Scalar::default()));
        }
        let may_nest = !(same_line && is_key);
        if is_list && may_nest {
            return self.block_list();
        }
        let node = match self.peek() {
            Some('|' | '>') => return self.block_scalar(indent),
            Some('[' | '{') => self.flow_value()?,
            _ => {
                let (line, col) = (self.line, self.col);
                let scalar = self.scalar(Some(indent))?;
                if may_nest && self.ends_key(line) {
                    return self.block_map(col, scalar.text);
                }
                Node::Scalar(scalar)
            }
        };
        self.end_line()?;
        Ok(node)
    }

    /// Whether the scalar just read, which began on `line`, is the key of a block mapping.
    fn ends_key(&mut self, line: usize) -> bool {
        while self.peek() == Some(' ') {
            self.bump();
        }
        self.line == line && self.peek() == Some(':') && is_blank(self.peek_at(1))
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
    fn block_map(&mut self, indent: usize, mut key: String) -> Read<Node> {
        let mut entries = Vec::new();
        loop {
            self.bump();
            entries.push((key, self.block_value(indent, true)?));
            self.skip_space();
            if self.peek().is_none() || self.col < indent {
                return Ok(Node::Map(entries));
            }
            let (line, aligned) = (self.line, self.col == indent);
            key = self.scalar(Some(indent))?.text;
            if !(aligned && self.ends_key(line)) {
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
        let mut scalar = Scalar::default();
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
        self.skip_space();
        match self.peek() {
            Some('[') => {
                let mut items = Vec::new();
                while self.flow_next(']', items.is_empty())? {
                    let mut item = self.flow_value()?;
                    self.skip_space();
                    // `[key: value]` holds a mapping with one entry.
                    if let (Some(':'), Node::Scalar(key)) = (self.peek(), &item) {
                        let key = key.text.clone();
                        item = Node::Map(vec![(key, self.flow_map_value()?)]);
                    }
                    items.push(item);
                }
                Ok(Node::List(items))
            }
            Some('{') => {
                let mut entries = Vec::new();
                while self.flow_next('}', entries.is_empty())? {
                    let key = self.scalar(None)?.text;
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
            return Ok(Node::Scalar(Scalar::default()));
        }
        self.bump();
        self.skip_space();
        match self.peek() {
            Some(',' | ']' | '}') => Ok(Node::Scalar(Scalar::default())),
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
            Some(_) => self.plain(indent),
        }
    }

    /// Ends at the closing quote, wherever the lines in between are indented.
    fn quoted(&mut self, quote: char) -> Read<Scalar> {
        let start = self.line;
        let mut scalar = Scalar::default();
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
        Err(format!("{start}: a quote that is not closed"))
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

    fn plain(&mut self, indent: Option<usize>) -> Read<Scalar> {
        let mut scalar = Scalar::default();
        while let Some(c) = self.peek() {
            let next = self.peek_at(1);
            let ends = match c {
                '#' => is_blank(scalar.text.chars().last()),
                ':' if is_blank(next) => true,
                ':' => indent.is_none() && matches!(next, Some(',' | '[' | ']' | '{' | '}')),
                ',' | '[' | ']' | '{' | '}' => indent.is_none(),
                '\n' => indent.is_some_and(|indent| !self.continues(indent)),
                _ => false,
            };
            if ends {
                break;
            }
            scalar.push(c, self.line);
            self.bump();
        }
        scalar.text.truncate(scalar.text.trim_end().len());
        Ok(scalar)
    }

    /// Whether the next line that is not empty is deeper than `indent`.
    fn continues(&self, indent: usize) -> bool {
        let mut col = 0;
        for &c in &self.chars[self.pos..] {
            match c {
                '\n' => col = 1,
                ' ' => col += 1,
                _ => return col > indent,
            }
        }
        false
    }
}

fn read_workflow(yaml: &str) -> Read<Node> {
    // Some YAML versions end a line at these, so text could hide behind a comment.
    let breaks = ['\r', '\u{85}', '\u{2028}', '\u{2029}'];
    if let Some(index) = yaml.lines().position(|line| line.contains(breaks)) {
        return Err(format!("{}: an unusual line break", index + 1));
    }
    let mut reader = Reader {
        chars: yaml.replace("\r\n", "\n").chars().collect(),
        pos: 0,
        line: 1,
        col: 1,
    };
    let root = reader.block_value(0, false)?;
    reader.skip_space();
    match reader.peek() {
        None => Ok(root),
        Some(_) => reader.error("unexpected text"),
    }
}

/// The lines of the workflow on which a script holds an expression, in order.
fn expressions_in_run_scripts(yaml: &str) -> Read<Vec<usize>> {
    let workflow = read_workflow(yaml)?;
    if workflow.values("jobs").next().is_none() {
        return Err("1: no `jobs`".to_owned());
    }
    let mut lines = Vec::new();
    for jobs in workflow.values("jobs") {
        let Node::Map(jobs) = jobs else { continue };
        for (_, job) in jobs {
            for steps in job.values("steps") {
                collect_scripts(steps, &mut lines);
            }
        }
    }
    lines.dedup();
    Ok(lines)
}

/// Every `run:` at or below a step is a script, except a variable or an action input of that
/// name.
fn collect_scripts(node: &Node, lines: &mut Vec<usize>) {
    match node {
        Node::Scalar(_) => {}
        Node::List(items) => items.iter().for_each(|item| collect_scripts(item, lines)),
        Node::Map(entries) => {
            for (key, value) in entries {
                match (key.as_str(), value) {
                    ("env" | "with", _) => {}
                    ("run", Node::Scalar(script)) => lines.extend(&script.expressions),
                    _ => collect_scripts(value, lines),
                }
            }
        }
    }
}

#[test]
fn no_workflow_run_script_contains_an_expression() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows");
    let mut scanned = 0;
    let mut problems = Vec::new();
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
        match expressions_in_run_scripts(&yaml) {
            Ok(lines) => problems.extend(lines.into_iter().map(|line| {
                let text = yaml.lines().nth(line - 1).unwrap_or_default().trim();
                format!(".github/workflows/{name}:{line}: {text}")
            })),
            Err(e) => problems.push(format!(
                ".github/workflows/{name}:{e} (this test cannot read that; use plainer YAML)"
            )),
        }
    }
    problems.sort();

    assert!(scanned > 0, "no workflow file found in {}", dir.display());
    assert!(
        problems.is_empty(),
        "GitHub expands an expression in a `run:` script before the shell parses it. Pass the \
         value through `env:` and read the variable instead:\n{}",
        problems.join("\n")
    );
}

/// What the scanner reports for these steps of a job, as line numbers within `steps`.
fn scan_steps(steps: &str) -> Read<Vec<usize>> {
    let indented: String = steps.lines().map(|line| format!("    {line}\n")).collect();
    let lines = expressions_in_run_scripts(&format!("jobs:\n  a:\n    steps:\n{indented}"))?;
    Ok(lines.into_iter().map(|line| line - 3).collect())
}

#[test]
fn an_expression_in_a_block_script_is_caught() {
    for header in [
        "|", ">", "|-", ">-", "|+", ">+", "|2", "|2-", ">-2", "| # note",
    ] {
        let steps = format!(
            "- name: a\n  run: {header}\n    echo one\n\n    echo ${{{{ x }}}}\n  env:\n    \
             A: ${{{{ x }}}}\n- run: {header}\n    echo ${{{{ x }}}}\n"
        );
        assert_eq!(scan_steps(&steps), Ok(vec![5, 9]), "header {header:?}");
    }
    // The digit sets the indent, not the first line.
    let steps = "- run: |2-\n      echo one\n    ${{ x }}\n";
    assert_eq!(scan_steps(steps), Ok(vec![3]));
}

#[test]
fn an_expression_in_a_comment_inside_a_script_is_caught() {
    let steps = "- run: |\n    # ${{ x }}\n    echo one\n      # ${{ x }}\n";
    assert_eq!(scan_steps(steps), Ok(vec![2, 4]));
}

#[test]
fn an_expression_in_a_one_line_script_is_caught() {
    for step in [
        "- run: echo ${{ x }}",
        "-   run: echo ${{ x }}",
        "- run: echo ${{ x }} ${{ x }} # note",
        "- run: echo a#${{ x }}",
        "- run : echo ${{ x }}",
        "- 'run': echo ${{ x }}",
        r#"- run: "echo ${{ x }}""#,
        r#"- run: "echo \" # ${{ x }}""#,
        r#"- run: "echo\r\n\t\\${{ x }}""#,
        "- run: 'echo it''s # ${{ x }}'",
        // The same `$`, written as a YAML escape.
        r#"- run: "echo \x24{{ x }}""#,
        r#"- run: "echo \u0024{{ x }}""#,
        r#"- run: "echo \U00000024{{ x }}""#,
        // Below a step under a key this scanner does not know: assume a script.
        r#"- parallel: [{ run: "echo ${{ x }}" }]"#,
    ] {
        assert_eq!(scan_steps(step), Ok(vec![1]), "{step}");
    }
}

#[test]
fn an_expression_on_a_later_line_of_a_script_without_a_block_is_caught() {
    for step in [
        "- run: echo one\n    ${{ x }}",
        "- run:\n    echo ${{ x }}",
        "- run:\n    'echo ${{ x }}'",
        "- run: \"echo one\n    # ${{ x }}\"",
        // A quoted value ends at its quote, not at an indent.
        "- run: \"echo one\n  # ${{ x }}\"",
        "- run: 'echo one\nenv: ${{ x }}'",
        "- run: \"echo $\\\n    {{ x }}\"",
    ] {
        assert_eq!(scan_steps(step), Ok(vec![2]), "{step}");
    }
}

#[test]
fn an_expression_in_a_flow_form_script_is_caught() {
    for (step, line) in [
        (r#"- { name: a, run: "echo ${{ x }}" }"#, 1),
        (r#"- {"run":"echo ${{ x }}"}"#, 1),
        (r#"- { name: a, run: "echo a # ${{ x }}" }"#, 1),
        (r#"- { name: "a # b", run: "echo ${{ x }}" }"#, 1),
        ("- { name: 'a, b}', run: 'echo ${{ x }}' }", 1),
        ("- { name: , run: 'echo ${{ x }}' }", 1),
        ("- { name: a, run: \"echo one\n    ${{ x }}\" }", 2),
        ("- { name: a, # note }\n    run: 'echo ${{ x }}' }", 2),
    ] {
        assert_eq!(scan_steps(step), Ok(vec![line]), "{step}");
    }
    for yaml in [
        r#"jobs: { a: { steps: [{ run: "echo ${{ x }}" }] } }"#,
        r#"jobs: { a: { steps: [run: "echo ${{ x }}"] } }"#,
        r#"jobs: {a: {steps:[{run: "echo ${{ x }}"}]}}"#,
    ] {
        assert_eq!(expressions_in_run_scripts(yaml), Ok(vec![1]), "{yaml}");
    }
}

#[test]
fn an_expression_in_another_field_of_a_step_is_not_caught() {
    for step in [
        "- name: run ${{ x }}\n  if: ${{ x }}\n  run: echo one",
        "- run: echo one\n  env:\n    A: ${{ x }}",
        "- run: |\n    echo one\n  if: >-\n    ${{ x }}",
        "- run: \"echo one\"\n  name: ${{ x }}",
        "- run: |\n  name: ${{ x }}",
        // A variable or an input named `run`.
        "- run: echo ok\n  env:\n    run: ${{ x }}",
        "- uses: a/b@c\n  with:\n    run: ${{ x }}\n    run-id: ${{ x }}",
        "- uses: a/b@c\n  with: { run: '${{ x }}' }",
        // Text that only looks like a `run:` key.
        "- name: \"one\n    run: ${{ x }}\"\n  run: echo ok",
        "- uses: a/b@c\n  with:\n    text: 'one\n      run: ${{ x }}'",
        "- uses: a/b@c\n  with:\n    text: |\n      run: ${{ x }}",
        "- { name: '${{ x }}', run: 'echo ok' }",
        "- { name: 'a, run: ${{ x }}', run: 'echo ok' }",
        "- { run: 'echo \"$A\"', if: '${{ x }}', env: { A: '${{ x }}' } }",
    ] {
        assert_eq!(scan_steps(step), Ok(vec![]), "{step}");
    }
}

#[test]
fn an_expression_in_a_yaml_comment_is_not_caught() {
    for step in [
        "# run: ${{ x }}\n- run: echo one",
        "- run: echo one # ${{ x }}",
        "- run: 'echo one' # ${{ x }}",
        "- run: 'echo \\' # ${{ x }}'",
        "- run: | # ${{ x }}\n    echo one",
        "- run: echo one\n    # ${{ x }}\n  name: a",
        "- run: |\n      echo one\n    # ${{ x }}\n  # ${{ x }}\n  name: a",
        "- run: |2\n    echo one\n   # ${{ x }}",
        "- { run: 'echo one', # ${{ x }}\n    name: a }",
    ] {
        assert_eq!(scan_steps(step), Ok(vec![]), "{step}");
    }
}

#[test]
fn a_run_key_outside_the_steps_is_not_a_script() {
    let yaml = "
name: ${{ x }}
defaults:
  run:
    working-directory: ${{ x }}
env: { run: '${{ x }}' }
jobs:
  run:
    if: ${{ x }}
    outputs:
      run: ${{ x }}
    steps:
      - run: echo one
";
    assert_eq!(expressions_in_run_scripts(yaml), Ok(vec![]));
}

#[test]
fn yaml_that_the_scanner_cannot_read_is_an_error() {
    for steps in [
        "- run: *script",
        "- run: &script echo one",
        "- run: !!str echo one",
        "- ? run\n  : echo one",
        "- run:\techo one",
        "- run: 'echo one",
        "- run: 'echo one' two",
        "- run: 'echo one\n' name: a",
        "- run: echo one: two",
        "- run: - echo one",
        "- run\n    name: a",
        r#"- "run":"echo one""#,
        r#"- run: "\d""#,
        r#"- run: "\x+1""#,
        "- { run: echo ${{ x }} }",
        "- { name: 'a' run: 'echo one' }",
        "- run: 'echo one'\n   name: a",
        "- run: 'echo one'\n name: a",
        "- run: 'echo one'\n  name",
        "- run: echo one # note\r- run: echo two",
        "- run: echo one # note\u{85}- run: echo two",
        "- run: echo one # note\u{2028}- run: echo two",
        "- run: echo one # note\u{2029}- run: echo two",
    ] {
        assert!(scan_steps(steps).is_err(), "{steps}");
    }
    for yaml in [
        "",
        "name: a\n",
        "---\njobs: {}\n",
        "{ jobs: {} }\nname: a\n",
    ] {
        assert!(expressions_in_run_scripts(yaml).is_err(), "{yaml}");
    }
}

#[test]
fn a_workflow_with_windows_line_ends_is_read() {
    let yaml = "jobs:\r\n  a:\r\n    steps:\r\n    - run: |\r\n        echo ${{ x }}\r\n";
    assert_eq!(expressions_in_run_scripts(yaml), Ok(vec![5]));
}
