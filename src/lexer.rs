//! 将 UTF-8 源码扫描为带位置的词元，同时检查配对定界符及其嵌套深度。

use std::sync::Arc;

use crate::{Error, ErrorKind, Location, MAX_NESTING};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TokenKind {
    Name(Arc<str>),
    Int(u64),
    Float(f64),
    Text(Arc<str>),
    Null,
    True,
    False,
    If,
    Else,
    Fn,
    While,
    For,
    In,
    And,
    Or,
    Coalesce,
    Not,
    Export,
    Import,
    As,
    Return,
    Break,
    Continue,
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    LeftBrace,
    RightBrace,
    Comma,
    Semicolon,
    Colon,
    Question,
    Dot,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Assign,
    Equal,
    FatArrow,
    NotEqual,
    LessThan,
    LessOrEqual,
    GreaterThan,
    GreaterOrEqual,
    AddAssign,
    SubtractAssign,
    MultiplyAssign,
    DivideAssign,
    RemainderAssign,
    CoalesceAssign,
    Range,
    RangeInclusive,
    Pipe,
    Placeholder,
    EndOfFile,
}

#[derive(Clone)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub at: Location,
}

// byte 用于切片，at.column 用于面向脚本作者的诊断，两者遇到多字节字符时增量不同。
struct Line<'a> {
    text: &'a str,
    byte: usize,
    at: Location,
}

impl Line<'_> {
    fn peek(&self) -> Option<char> {
        self.text[self.byte..].chars().next()
    }
    fn next(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.byte += character.len_utf8();
        self.at.column += 1;
        Some(character)
    }
    fn take(&mut self, character: char) -> bool {
        if self.peek() != Some(character) {
            return false;
        }
        self.next();
        true
    }
    fn choose(&mut self, next: char, match_kind: TokenKind, fallback: TokenKind) -> TokenKind {
        if self.take(next) {
            match_kind
        } else {
            fallback
        }
    }
    fn has_prefix(&self, prefix: &str) -> bool {
        self.text[self.byte..].starts_with(prefix)
    }
    fn skip(&mut self, allow: impl Fn(char) -> bool) {
        while self.peek().is_some_and(&allow) {
            self.next();
        }
    }
}

pub(crate) fn lex(source: &str, name: &Arc<str>) -> Result<Vec<Token>, Error> {
    let mut token_list = Vec::new();
    let mut delimiter_stack = Vec::new();
    let mut end_of_file = Location::START;
    for (line_index, raw) in source.split('\n').enumerate() {
        let mut line = Line {
            text: raw.strip_suffix('\r').unwrap_or(raw),
            byte: 0,
            at: Location {
                line: line_index + 1,
                column: 1,
            },
        };
        loop {
            line.skip(|character| matches!(character, ' ' | '\t'));
            if matches!(line.peek(), None | Some('#')) {
                break;
            }
            token_list.push(scan_token(&mut line, &mut delimiter_stack, name)?);
        }
        end_of_file = line.at;
    }
    if let Some((character, at)) = delimiter_stack.pop() {
        return Err(syntax(name, at, format!("unclosed '{character}'")));
    }
    token_list.push(Token {
        kind: TokenKind::EndOfFile,
        at: end_of_file,
    });
    Ok(token_list)
}

fn scan_token(
    line: &mut Line<'_>,
    delimiter_stack: &mut Vec<(char, Location)>,
    name: &Arc<str>,
) -> Result<Token, Error> {
    use TokenKind::*;
    let at = line.at;
    let start = line.byte;
    let character = line.next().expect("caller checked next character");
    let kind = match character {
        '(' | '[' | '{' => {
            if delimiter_stack.len() >= MAX_NESTING {
                return Err(Error::new(
                    ErrorKind::Limit,
                    name,
                    at,
                    "delimiters are nested too deeply",
                ));
            }
            delimiter_stack.push((character, at));
            match character {
                '(' => LeftParen,
                '[' => LeftBracket,
                _ => LeftBrace,
            }
        }
        ')' | ']' | '}' => {
            let (opening, token) = match character {
                ')' => ('(', RightParen),
                ']' => ('[', RightBracket),
                _ => ('{', RightBrace),
            };
            if delimiter_stack.pop().map(|delimiter| delimiter.0) != Some(opening) {
                return Err(syntax(
                    name,
                    at,
                    format!("unexpected closing delimiter '{character}'"),
                ));
            }
            token
        }
        ',' => Comma,
        ';' => Semicolon,
        ':' => Colon,
        '?' if line.take('?') => line.choose('=', CoalesceAssign, Coalesce),
        '?' => Question,
        '$' => Placeholder,
        '&' if line.take('&') => And,
        '|' if line.take('|') => Or,
        '|' if line.take('>') => Pipe,
        '|' => {
            line.skip(|character| matches!(character, ' ' | '\t'));
            let message = if line.peek() == Some('>') {
                "write the pipe operator '|>' without spaces"
            } else {
                "use 'fn name(...)' or '(...) => ...' to define a function"
            };
            return Err(syntax(name, at, message));
        }
        '.' if line.take('.') => line.choose('=', RangeInclusive, Range),
        '.' => Dot,
        '+' => line.choose('=', AddAssign, Plus),
        '-' => line.choose('=', SubtractAssign, Minus),
        '*' => line.choose('=', MultiplyAssign, Star),
        '/' => line.choose('=', DivideAssign, Slash),
        '%' => line.choose('=', RemainderAssign, Percent),
        '<' => line.choose('=', LessOrEqual, LessThan),
        '>' => line.choose('=', GreaterOrEqual, GreaterThan),
        '=' => {
            if line.take('=') {
                Equal
            } else if line.take('>') {
                FatArrow
            } else {
                Assign
            }
        }
        '!' => line.choose('=', NotEqual, Not),
        '\'' | '"' => Text(string(line, character, name, at)?.into()),
        character if character.is_ascii_digit() => number(line, start, name, at)?,
        character if character == '_' || character.is_alphabetic() => {
            line.skip(|character| character == '_' || character.is_alphanumeric());
            keyword(&line.text[start..line.byte])
        }
        _ => {
            return Err(syntax(
                name,
                at,
                format!("unexpected character {character:?}"),
            ));
        }
    };
    Ok(Token { kind, at })
}

fn keyword(word: &str) -> TokenKind {
    use TokenKind::*;
    match word {
        "null" => Null,
        "true" => True,
        "false" => False,
        "if" => If,
        "else" => Else,
        "fn" => Fn,
        "while" => While,
        "for" => For,
        "in" => In,
        "export" => Export,
        "import" => Import,
        "as" => As,
        "return" => Return,
        "break" => Break,
        "continue" => Continue,
        identifier => Name(identifier.into()),
    }
}

fn syntax(name: &Arc<str>, at: Location, message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Syntax, name, at, message)
}

fn number(
    line: &mut Line<'_>,
    start: usize,
    name: &Arc<str>,
    at: Location,
) -> Result<TokenKind, Error> {
    line.skip(|character| character.is_ascii_digit());
    let integer_end = line.byte;
    let mut float = false;
    // 两个点留给范围运算符；单个点属于小数字面量，后面必须紧跟数字。
    if line.peek() == Some('.') && !line.has_prefix("..") {
        if !line.text[line.byte + 1..].starts_with(|character: char| character.is_ascii_digit()) {
            return Err(syntax(
                name,
                line.at,
                "expected digits after '.' in number literal",
            ));
        }
        float = true;
        line.next();
        line.skip(|character| character.is_ascii_digit());
        if line.peek() == Some('.') && !line.has_prefix("..") {
            return Err(syntax(name, line.at, "invalid number literal"));
        }
    }
    if line.peek() == Some('_') {
        return Err(syntax(
            name,
            line.at,
            "underscores are not allowed in number literals",
        ));
    }
    if line.peek().is_some_and(char::is_alphabetic) {
        return Err(syntax(name, line.at, "invalid number literal"));
    }
    let integer_part = &line.text[start..integer_end];
    if integer_part.len() > 1 && integer_part.starts_with('0') {
        return Err(syntax(
            name,
            at,
            "leading zeros are not allowed in number literals",
        ));
    }
    let raw = &line.text[start..line.byte];
    if float {
        let number: f64 = raw
            .parse()
            .map_err(|_| syntax(name, at, "invalid number"))?;
        if !number.is_finite() {
            return Err(syntax(name, at, "float literal is out of range"));
        }
        Ok(TokenKind::Float(number))
    } else {
        let number = raw
            .parse()
            .map_err(|_| syntax(name, at, "integer literal is out of range"))?;
        Ok(TokenKind::Int(number))
    }
}

fn string(
    line: &mut Line<'_>,
    quote: char,
    name: &Arc<str>,
    at: Location,
) -> Result<String, Error> {
    let mut result = String::new();
    while let Some(character) = line.next() {
        if character == quote {
            return Ok(result);
        }
        if character != '\\' {
            result.push(character);
            continue;
        }
        let escape_location = line.at;
        let character = match line.next() {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some('0') => '\0',
            Some(character @ ('\\' | '\'' | '"')) => character,
            Some('u') if line.take('{') => {
                let start = line.byte;
                line.skip(|character| character.is_ascii_hexdigit());
                let hex = &line.text[start..line.byte];
                if hex.is_empty() || hex.len() > 6 || !line.take('}') {
                    return Err(syntax(name, escape_location, "invalid Unicode escape"));
                }
                u32::from_str_radix(hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| syntax(name, escape_location, "invalid Unicode scalar"))?
            }
            _ => return Err(syntax(name, escape_location, "unknown string escape")),
        };
        result.push(character);
    }
    Err(syntax(name, at, "unterminated string"))
}
