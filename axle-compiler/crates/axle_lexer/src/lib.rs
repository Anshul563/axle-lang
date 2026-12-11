#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Fn,
    Async,
    Await,
    Struct,
    Import,
    Mod,
    Pub,
    As,
    Let,
    If,
    Else,
    While,
    Return,
    Print,
    Int,
    Bool,
    String,
    True,
    False,
    Identifier,
    IntLiteral,
    StringLiteral,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    Equal,
    EqualEqual,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    AndAnd,
    OrOr,
    Arrow,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Comma,
    Dot,
    Colon,
    DoubleColon,
    Semicolon,
    UnknownCharacter,
    UnterminatedString,
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub offset: usize,
    pub length: usize,
    pub line: usize,
    pub column: usize,
}

impl Token {
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.offset..self.offset + self.length]
    }
}

struct Lexer<'a> {
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    fn lex(mut self) -> Vec<Token> {
        let mut tokens = Vec::new();

        loop {
            self.skip_whitespace_and_comments();
            if self.is_at_end() {
                tokens.push(self.token(TokenKind::Eof, self.offset, self.line, self.column));
                return tokens;
            }

            let start = self.offset;
            let line = self.line;
            let column = self.column;
            let Some(ch) = self.advance() else {
                tokens.push(self.token(TokenKind::Eof, self.offset, self.line, self.column));
                return tokens;
            };

            let kind = match ch {
                'a'..='z' | 'A'..='Z' | '_' => self.identifier_or_keyword(start),
                '0'..='9' => {
                    while self.peek().is_some_and(|next| next.is_ascii_digit()) {
                        self.advance();
                    }
                    TokenKind::IntLiteral
                }
                '"' => self.string_literal(),
                '+' => TokenKind::Plus,
                '-' if self.take_if('>') => TokenKind::Arrow,
                '-' => TokenKind::Minus,
                '*' => TokenKind::Star,
                '/' => TokenKind::Slash,
                '%' => TokenKind::Percent,
                '!' if self.take_if('=') => TokenKind::BangEqual,
                '!' => TokenKind::Bang,
                '=' if self.take_if('=') => TokenKind::EqualEqual,
                '=' => TokenKind::Equal,
                '<' if self.take_if('=') => TokenKind::LessEqual,
                '<' => TokenKind::Less,
                '>' if self.take_if('=') => TokenKind::GreaterEqual,
                '>' => TokenKind::Greater,
                '&' if self.take_if('&') => TokenKind::AndAnd,
                '|' if self.take_if('|') => TokenKind::OrOr,
                '(' => TokenKind::LeftParen,
                ')' => TokenKind::RightParen,
                '{' => TokenKind::LeftBrace,
                '}' => TokenKind::RightBrace,
                '[' => TokenKind::LeftBracket,
                ']' => TokenKind::RightBracket,
                ',' => TokenKind::Comma,
                '.' => TokenKind::Dot,
                ':' if self.take_if(':') => TokenKind::DoubleColon,
                ':' => TokenKind::Colon,
                ';' => TokenKind::Semicolon,
                _ => TokenKind::UnknownCharacter,
            };

            tokens.push(self.token(kind, start, line, column));
        }
    }

    fn identifier_or_keyword(&mut self, start: usize) -> TokenKind {
        while self.peek().is_some_and(is_identifier_continue) {
            self.advance();
        }

        match &self.source[start..self.offset] {
            "fn" => TokenKind::Fn,
            "async" => TokenKind::Async,
            "await" => TokenKind::Await,
            "struct" => TokenKind::Struct,
            "import" => TokenKind::Import,
            "mod" => TokenKind::Mod,
            "pub" => TokenKind::Pub,
            "as" => TokenKind::As,
            "let" => TokenKind::Let,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "return" => TokenKind::Return,
            "print" => TokenKind::Print,
            "int" => TokenKind::Int,
            "bool" => TokenKind::Bool,
            "string" => TokenKind::String,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            _ => TokenKind::Identifier,
        }
    }

    fn string_literal(&mut self) -> TokenKind {
        while let Some(ch) = self.peek() {
            if ch == '"' {
                self.advance();
                return TokenKind::StringLiteral;
            }
            if ch == '\n' || ch == '\r' {
                break;
            }
            self.advance();
        }
        TokenKind::UnterminatedString
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            while self.peek().is_some_and(char::is_whitespace) {
                self.advance();
            }

            if self.peek() == Some('/') && self.peek_next() == Some('/') {
                while let Some(ch) = self.advance() {
                    if ch == '\n' {
                        break;
                    }
                }
            } else {
                return;
            }
        }
    }

    fn token(&self, kind: TokenKind, start: usize, line: usize, column: usize) -> Token {
        Token {
            kind,
            offset: start,
            length: self.offset - start,
            line,
            column,
        }
    }

    fn is_at_end(&self) -> bool {
        self.offset >= self.source.len()
    }

    fn peek(&self) -> Option<char> {
        self.source[self.offset..].chars().next()
    }

    fn peek_next(&self) -> Option<char> {
        let mut chars = self.source[self.offset..].chars();
        chars.next()?;
        chars.next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.offset += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }

    fn take_if(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }
}

fn is_identifier_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub fn lex(source: &str) -> Vec<Token> {
    Lexer::new(source).lex()
}

#[cfg(test)]
mod tests {
    use super::{lex, TokenKind};

    #[test]
    fn recognizes_every_keyword_and_identifier() {
        let source =
            "fn async await struct import mod pub as let if else while return print int bool string true false name _x x9";
        let kinds: Vec<_> = lex(source).into_iter().map(|token| token.kind).collect();
        assert_eq!(
            kinds,
            [
                TokenKind::Fn,
                TokenKind::Async,
                TokenKind::Await,
                TokenKind::Struct,
                TokenKind::Import,
                TokenKind::Mod,
                TokenKind::Pub,
                TokenKind::As,
                TokenKind::Let,
                TokenKind::If,
                TokenKind::Else,
                TokenKind::While,
                TokenKind::Return,
                TokenKind::Print,
                TokenKind::Int,
                TokenKind::Bool,
                TokenKind::String,
                TokenKind::True,
                TokenKind::False,
                TokenKind::Identifier,
                TokenKind::Identifier,
                TokenKind::Identifier,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn recognizes_literals_operators_and_punctuation() {
        let source = "42 \"hi\" + - * / % ! = == != < <= > >= && || -> ( ) { } , : :: ;";
        let kinds: Vec<_> = lex(source).into_iter().map(|token| token.kind).collect();
        assert_eq!(
            kinds,
            [
                TokenKind::IntLiteral,
                TokenKind::StringLiteral,
                TokenKind::Plus,
                TokenKind::Minus,
                TokenKind::Star,
                TokenKind::Slash,
                TokenKind::Percent,
                TokenKind::Bang,
                TokenKind::Equal,
                TokenKind::EqualEqual,
                TokenKind::BangEqual,
                TokenKind::Less,
                TokenKind::LessEqual,
                TokenKind::Greater,
                TokenKind::GreaterEqual,
                TokenKind::AndAnd,
                TokenKind::OrOr,
                TokenKind::Arrow,
                TokenKind::LeftParen,
                TokenKind::RightParen,
                TokenKind::LeftBrace,
                TokenKind::RightBrace,
                TokenKind::Comma,
                TokenKind::Colon,
                TokenKind::DoubleColon,
                TokenKind::Semicolon,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn skips_whitespace_and_line_comments_and_tracks_positions() {
        let source = "let value = 3; // ignored\nprint(value);";
        let tokens = lex(source);
        let print = tokens
            .iter()
            .find(|token| token.kind == TokenKind::Print)
            .unwrap();
        assert_eq!((print.line, print.column), (2, 1));
        assert_eq!(print.text(source), "print");
    }

    #[test]
    fn token_spans_are_byte_offsets_and_unknown_characters_are_reported() {
        let source = "é";
        let tokens = lex(source);
        assert_eq!(tokens[0].kind, TokenKind::UnknownCharacter);
        assert_eq!((tokens[0].offset, tokens[0].length), (0, 2));
        assert_eq!(tokens[0].text(source), "é");
        assert_eq!(tokens[1].kind, TokenKind::Eof);
    }

    #[test]
    fn reports_unterminated_strings_without_panicking() {
        let source = "\"unfinished";
        let tokens = lex(source);
        assert_eq!(tokens[0].kind, TokenKind::UnterminatedString);
        assert_eq!(tokens[0].text(source), source);
        assert_eq!(tokens[1].kind, TokenKind::Eof);
    }
}
